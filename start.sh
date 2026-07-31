#!/bin/bash
set -e

PROJECT_DIR="$(cd "$(dirname "$0")" && pwd)"
BACKEND_DIR="$PROJECT_DIR/backend-rust"
FRONTEND_DIR="$PROJECT_DIR/frontend"
SIDECAR_DIR="$BACKEND_DIR/sidecar"

BACKEND_PORT=8000
FRONTEND_PORT=3000
SIDECAR_PORT=8765

PID_DIR="$PROJECT_DIR/.pids"

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
BOLD='\033[1m'
NC='\033[0m'

log_info()  { echo -e "${CYAN}[INFO]${NC} $1"; }
log_ok()    { echo -e "${GREEN}[OK]${NC} $1"; }
log_warn()  { echo -e "${YELLOW}[WARN]${NC} $1"; }
log_error() { echo -e "${RED}[ERROR]${NC} $1"; }
log_step()  { echo -e "${BOLD}${CYAN}[$1]${NC} $2"; }

mkdir -p "$PID_DIR"

save_pid() {
    echo "$2" > "$PID_DIR/$1.pid"
}

read_pid() {
    if [ -f "$PID_DIR/$1.pid" ]; then
        cat "$PID_DIR/$1.pid"
    fi
}

cleanup() {
    echo ""
    log_info "正在停止所有服务..."

    for name in sidecar backend frontend; do
        local pid=$(read_pid "$name")
        if [ ! -z "$pid" ] && kill -0 "$pid" 2>/dev/null; then
            kill "$pid" 2>/dev/null || true
            log_ok "$name (PID: $pid) 已停止"
        fi
    done

    rm -rf "$PID_DIR"
    log_ok "所有服务已停止"
    exit 0
}
trap cleanup SIGINT SIGTERM

check_port() {
    lsof -i ":$1" -t 2>/dev/null || true
}

kill_port() {
    local pid=$(check_port $1)
    if [ ! -z "$pid" ]; then
        log_warn "端口 $1 已被占用 (PID: $pid)，正在释放..."
        kill $pid 2>/dev/null || true
        sleep 1
        pid=$(check_port $1)
        if [ ! -z "$pid" ]; then
            kill -9 $pid 2>/dev/null || true
            sleep 1
        fi
    fi
}

wait_for_port() {
    local port=$1
    local name=$2
    local max_wait=$3
    local waited=0
    while [ $waited -lt $max_wait ]; do
        if [ ! -z "$(check_port $port)" ]; then
            return 0
        fi
        sleep 1
        waited=$((waited + 1))
    done
    return 1
}

echo ""
echo -e "${BOLD}${CYAN}=========================================${NC}"
echo -e "${BOLD}${CYAN}   All Media Manager - 一键启动脚本     ${NC}"
echo -e "${BOLD}${CYAN}=========================================${NC}"
echo ""

# ============================================================
# 1. 检查依赖
# ============================================================
log_step "1/6" "检查系统依赖..."

MISSING=0

if command -v cargo &>/dev/null; then
    CARGO_VERSION=$(cargo --version 2>/dev/null | head -1)
    log_ok "Cargo: $CARGO_VERSION"
else
    log_error "未找到 Cargo (Rust)，请先安装: https://rustup.rs"
    MISSING=1
fi

if command -v node &>/dev/null; then
    NODE_VERSION=$(node -v)
    log_ok "Node.js: $NODE_VERSION"
else
    log_error "未找到 Node.js，请先安装 Node.js 18+"
    MISSING=1
fi

if command -v npm &>/dev/null; then
    NPM_VERSION=$(npm -v 2>/dev/null)
    log_ok "npm: $NPM_VERSION"
else
    log_error "未找到 npm"
    MISSING=1
fi

if command -v python3 &>/dev/null; then
    PYTHON_CMD=python3
elif command -v python &>/dev/null; then
    PYTHON_CMD=python
else
    PYTHON_CMD=""
    log_warn "未找到 Python (Sidecar ASR 功能将不可用)"
fi

if [ ! -z "$PYTHON_CMD" ]; then
    PYTHON_VERSION=$($PYTHON_CMD -c "import sys; print(f'{sys.version_info.major}.{sys.version_info.minor}')" 2>/dev/null || echo "unknown")
    log_ok "Python: $PYTHON_VERSION ($PYTHON_CMD)"
fi

if command -v yt-dlp &>/dev/null; then
    YT_VERSION=$(yt-dlp --version 2>/dev/null || echo "unknown")
    log_ok "yt-dlp: $YT_VERSION"
else
    log_warn "未找到 yt-dlp，视频解析功能将受限。安装: pip install yt-dlp"
fi

if command -v ffmpeg &>/dev/null; then
    FF_VERSION=$(ffmpeg -version 2>/dev/null | head -1 | awk '{print $3}')
    log_ok "ffmpeg: $FF_VERSION"
else
    log_warn "未找到 ffmpeg，视频下载功能将受限。安装: brew install ffmpeg"
fi

if [ $MISSING -eq 1 ]; then
    echo ""
    log_error "缺少必要依赖，请先安装后重试"
    exit 1
fi

echo ""

# ============================================================
# 2. 安装前端依赖
# ============================================================
log_step "2/6" "检查前端依赖..."
cd "$FRONTEND_DIR"
if [ ! -d "node_modules" ]; then
    log_info "安装前端 npm 依赖 (首次运行)..."
    npm install
    log_ok "前端依赖安装完成"
else
    log_ok "前端依赖已就绪"
fi
echo ""

# ============================================================
# 3. 创建数据目录
# ============================================================
log_step "3/6" "初始化数据目录..."
mkdir -p "$BACKEND_DIR/data/downloads"
mkdir -p "$BACKEND_DIR/data/skills"
mkdir -p "$BACKEND_DIR/data/uploads"
log_ok "数据目录已就绪"
echo ""

# ============================================================
# 4. 释放端口
# ============================================================
log_step "4/6" "检查并释放端口..."
kill_port $SIDECAR_PORT
kill_port $BACKEND_PORT
kill_port $FRONTEND_PORT
log_ok "端口已就绪"
echo ""

# ============================================================
# 5. 启动服务
# ============================================================
log_step "5/6" "启动服务..."

# ---- 5a. 启动 Python Sidecar (ASR) ----
SIDECAR_PID=""
if [ ! -z "$PYTHON_CMD" ]; then
    log_info "启动 ASR Sidecar (端口: $SIDECAR_PORT)..."
    cd "$SIDECAR_DIR"
    TRANSCRIBE_SIDECAR_PORT=$SIDECAR_PORT $PYTHON_CMD transcribe_sidecar.py > "$PROJECT_DIR/.sidecar.log" 2>&1 &
    SIDECAR_PID=$!
    save_pid "sidecar" "$SIDECAR_PID"

    if wait_for_port $SIDECAR_PORT "Sidecar" 10; then
        log_ok "ASR Sidecar 已启动 → http://localhost:$SIDECAR_PORT (PID: $SIDECAR_PID)"
    else
        log_warn "ASR Sidecar 启动超时 (可能缺少模型文件)，ASR功能可能不可用"
        log_warn "查看日志: cat $PROJECT_DIR/.sidecar.log"
    fi
else
    log_warn "跳过 ASR Sidecar (未安装 Python)"
fi

# ---- 5b. 启动 Rust 后端 ----
log_info "启动 Rust 后端 (端口: $BACKEND_PORT)..."
cd "$BACKEND_DIR"
export SIDECAR_URL="http://localhost:$SIDECAR_PORT"
cargo run --release > "$PROJECT_DIR/.backend.log" 2>&1 &
BACKEND_PID=$!
save_pid "backend" "$BACKEND_PID"

if wait_for_port $BACKEND_PORT "Backend" 60; then
    log_ok "Rust 后端已启动 → http://localhost:$BACKEND_PORT (PID: $BACKEND_PID)"
else
    log_error "Rust 后端启动超时 (60s)"
    log_error "查看日志: cat $PROJECT_DIR/.backend.log"
    cleanup
    exit 1
fi

# ---- 5c. 启动前端 ----
log_info "启动前端开发服务器 (端口: $FRONTEND_PORT)..."
cd "$FRONTEND_DIR"
npx vite --port $FRONTEND_PORT --host > "$PROJECT_DIR/.frontend.log" 2>&1 &
FRONTEND_PID=$!
save_pid "frontend" "$FRONTEND_PID"

if wait_for_port $FRONTEND_PORT "Frontend" 15; then
    log_ok "前端已启动 → http://localhost:$FRONTEND_PORT (PID: $FRONTEND_PID)"
else
    log_error "前端启动超时"
    log_error "查看日志: cat $PROJECT_DIR/.frontend.log"
    cleanup
    exit 1
fi

echo ""

# ============================================================
# 6. 完成
# ============================================================
log_step "6/6" "启动完成！"
echo ""
echo -e "${BOLD}${GREEN}=========================================${NC}"
echo -e "${BOLD}${GREEN}   所有服务启动成功！                   ${NC}"
echo -e "${BOLD}${GREEN}=========================================${NC}"
echo ""
echo -e "  ${CYAN}前端地址:${NC}    http://localhost:$FRONTEND_PORT"
echo -e "  ${CYAN}后端地址:${NC}    http://localhost:$BACKEND_PORT"
echo -e "  ${CYAN}ASR服务:${NC}     http://localhost:$SIDECAR_PORT"
echo ""
echo -e "  ${YELLOW}日志文件:${NC}"
echo -e "    后端:   $PROJECT_DIR/.backend.log"
echo -e "    前端:   $PROJECT_DIR/.frontend.log"
echo -e "    Sidecar: $PROJECT_DIR/.sidecar.log"
echo ""
echo -e "  ${YELLOW}停止服务:${NC}  按 Ctrl+C"
echo ""

wait
