#!/bin/bash

PROJECT_DIR="$(cd "$(dirname "$0")" && pwd)"
PID_DIR="$PROJECT_DIR/.pids"

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
NC='\033[0m'

log_info()  { echo -e "${CYAN}[INFO]${NC} $1"; }
log_ok()    { echo -e "${GREEN}[OK]${NC} $1"; }
log_warn()  { echo -e "${YELLOW}[WARN]${NC} $1"; }

echo ""
log_info "停止 All Media Manager 所有服务..."

STOPPED=0

for port_name in "8765:sidecar" "8000:backend" "3000:frontend"; do
    port="${port_name%%:*}"
    name="${port_name##*:}"

    pid=$(lsof -i ":$port" -t 2>/dev/null || true)
    if [ ! -z "$pid" ]; then
        log_info "停止 $name (端口: $port, PID: $pid)..."
        kill $pid 2>/dev/null || true
        sleep 1
        pid=$(lsof -i ":$port" -t 2>/dev/null || true)
        if [ ! -z "$pid" ]; then
            kill -9 $pid 2>/dev/null || true
            sleep 1
        fi
        log_ok "$name 已停止"
        STOPPED=$((STOPPED + 1))
    else
        log_info "$name 未在运行 (端口: $port)"
    fi
done

if [ -d "$PID_DIR" ]; then
    rm -rf "$PID_DIR"
fi

echo ""
if [ $STOPPED -gt 0 ]; then
    log_ok "已停止 $STOPPED 个服务"
else
    log_info "没有正在运行的服务"
fi
echo ""
