#!/usr/bin/env python3
"""
Transcribe Sidecar - Python Sidecar for Multi-Model ASR + Embedding
Supports:
  ASR: SenseVoice, Paraformer-zh, Qwen3-ASR-1.7B via sherpa-onnx
  Embedding: bge-base-zh-v1.5, Qwen3-Embedding-0.6B via sentence-transformers/transformers

Architecture:
- Independent HTTP service (default port 8765)
- Token auth (X-Sidecar-Token)
- Health check (GET /health)
- Model listing (GET /models)
- Streaming transcription (POST /transcribe-stream) - SSE
- Non-streaming transcription (POST /transcribe)
- Audio extraction (POST /extract-audio)
- Embedding (POST /embed)
- Embedding model listing (GET /embedding-models)
- Model download (POST /download-model)
- Model download status (GET /download-status)
"""

import os
import sys
import json
import logging
import tempfile
import wave
import time
import threading
import hashlib
import faulthandler
from http.server import HTTPServer, BaseHTTPRequestHandler
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
from typing import Optional, Dict, Any, List, Tuple
from threading import Lock

faulthandler.enable()

logging.basicConfig(
    level=logging.INFO,
    format="[TranscribeSidecar] %(asctime)s %(levelname)s %(message)s",
    datefmt="%H:%M:%S",
)
logger = logging.getLogger(__name__)

SIDECAR_PORT = int(os.environ.get("TRANSCRIBE_SIDECAR_PORT", "8765"))
SIDECAR_HOST = os.environ.get("TRANSCRIBE_SIDECAR_HOST", "127.0.0.1")
SIDECAR_TOKEN = os.environ.get("TRANSCRIBE_SIDECAR_TOKEN", "transcribe-sidecar-token")
DOWNLOADS_ROOT = Path(
    os.environ.get("DOWNLOADS_ROOT", os.path.join(os.getcwd(), "data", "downloads"))
)
UPLOADS_ROOT = Path(
    os.environ.get("UPLOADS_ROOT", os.path.join(os.getcwd(), "data", "uploads"))
)
PROJECT_ROOT = Path(os.environ.get("PROJECT_ROOT", os.path.join(os.getcwd(), ".."))).resolve()

ALLOWED_ROOTS = [
    DOWNLOADS_ROOT.resolve(),
    UPLOADS_ROOT.resolve(),
    PROJECT_ROOT / "data" / "downloads",
    PROJECT_ROOT / "data" / "uploads",
    Path("/tmp"),
]

MODEL_BASE_DIR = os.environ.get(
    "ASR_MODEL_DIR",
    os.path.join(os.getcwd(), "data", "models", "asr"),
)

EMBEDDING_MODEL_BASE_DIR = os.environ.get(
    "EMBEDDING_MODEL_DIR",
    os.path.join(os.getcwd(), "data", "models", "embedding"),
)

_LEGACY_MODEL_BASE = os.path.join(os.path.expanduser("~"), ".douyincreatortoolkit", "models", "asr")
_LEGACY_EMBED_BASE = os.path.join(os.path.expanduser("~"), ".douyincreatortoolkit", "models", "embedding")

SENSE_VOICE_SEARCH_PATHS = [
    os.path.join(MODEL_BASE_DIR, "sense-voice"),
    os.path.join(MODEL_BASE_DIR, "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17"),
    os.path.join(os.getcwd(), "data", "models", "sensevoice"),
    os.path.join(_LEGACY_MODEL_BASE, "sense-voice"),
    os.path.join(_LEGACY_MODEL_BASE, "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17"),
]

PARAFORMER_SEARCH_PATHS = [
    os.path.join(MODEL_BASE_DIR, "paraformer-zh"),
    os.path.join(MODEL_BASE_DIR, "sherpa-onnx-paraformer-zh-2023-09-14"),
    os.path.join(os.getcwd(), "data", "models", "paraformer"),
    os.path.join(_LEGACY_MODEL_BASE, "paraformer-zh"),
    os.path.join(_LEGACY_MODEL_BASE, "sherpa-onnx-paraformer-zh-2023-09-14"),
]

QWEN3_ASR_SEARCH_PATHS = [
    os.path.join(MODEL_BASE_DIR, "sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25"),
    os.path.join(MODEL_BASE_DIR, "Qwen3-ASR-1.7B"),
    os.path.join(MODEL_BASE_DIR, "qwen3-asr-1.7b"),
    os.path.join(os.getcwd(), "data", "models", "qwen3_asr"),
    os.path.join(os.getcwd(), "data", "models", "sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25"),
    os.path.join(_LEGACY_MODEL_BASE, "Qwen3-ASR-1.7B"),
    os.path.join(_LEGACY_MODEL_BASE, "qwen3-asr-1.7b"),
]

BGE_SEARCH_PATHS = [
    os.path.join(EMBEDDING_MODEL_BASE_DIR, "bge-base-zh-v1.5"),
    os.path.join(os.getcwd(), "data", "models", "bge-base-zh-v1.5"),
    os.path.join(_LEGACY_EMBED_BASE, "bge-base-zh-v1.5"),
]

QWEN3_EMBEDDING_SEARCH_PATHS = [
    os.path.join(EMBEDDING_MODEL_BASE_DIR, "Qwen3-Embedding-0.6B"),
    os.path.join(os.getcwd(), "data", "models", "Qwen3-Embedding-0.6B"),
    os.path.join(_LEGACY_EMBED_BASE, "Qwen3-Embedding-0.6B"),
]

loaded_models: Dict[str, Any] = {}
model_lock = Lock()
_executor = ThreadPoolExecutor(max_workers=8)

DEFAULT_MODEL = os.environ.get("ASR_DEFAULT_MODEL", "sensevoice")
CHUNK_DURATION = int(os.environ.get("ASR_CHUNK_DURATION", "60"))
MAX_WORKERS = int(os.environ.get("ASR_MAX_WORKERS", "8"))
PARAGRAPH_MIN_SENTENCES = int(os.environ.get("ASR_PARAGRAPH_MIN_SENTENCES", "3"))

_SENTENCE_END_MARKS = set("。！？")
_CLAUSE_END_MARKS = set("，、；：")

def _split_into_paragraphs(text: str, min_sentences: int = PARAGRAPH_MIN_SENTENCES) -> str:
    if not text or not text.strip():
        return text
    sentences = []
    current = []
    for ch in text:
        current.append(ch)
        if ch in _SENTENCE_END_MARKS:
            sentences.append("".join(current))
            current = []
    if current:
        remainder = "".join(current)
        if sentences:
            sentences[-1] += remainder
        else:
            sentences.append(remainder)
    if not sentences:
        return text
    paragraphs = []
    buf = []
    count = 0
    for s in sentences:
        buf.append(s)
        count += 1
        if count >= min_sentences:
            paragraphs.append("".join(buf))
            buf = []
            count = 0
    if buf:
        paragraphs.append("".join(buf))
    return "\n\n".join(paragraphs)

EMBEDDING_MODELS_REGISTRY = {
    "bge-base-zh-v1.5": {
        "name": "bge-base-zh-v1.5",
        "dimension": 768,
        "search_paths": BGE_SEARCH_PATHS,
        "loader_type": "sentence_transformers",
        "hf_repo": "BAAI/bge-base-zh-v1.5",
        "ms_repo": "Xorbits/bge-base-zh-v1.5",
        "description": "BGE 中文基础嵌入模型 (768维)",
    },
    "Qwen3-Embedding-0.6B": {
        "name": "Qwen3-Embedding-0.6B",
        "dimension": 1024,
        "search_paths": QWEN3_EMBEDDING_SEARCH_PATHS,
        "loader_type": "sentence_transformers",
        "hf_repo": "Qwen/Qwen3-Embedding-0.6B",
        "ms_repo": "Qwen/Qwen3-Embedding-0.6B",
        "description": "Qwen3 嵌入模型 (1024维)",
    },
}

loaded_embedding_models: Dict[str, Any] = {}
embedding_lock = Lock()

download_tasks: Dict[str, Dict[str, Any]] = {}
download_lock = Lock()


def _find_model_dir(search_paths: List[str], required_files: List[str]) -> Optional[str]:
    for d in search_paths:
        if not os.path.isdir(d):
            continue
        if all(os.path.exists(os.path.join(d, f)) for f in required_files):
            logger.info(f"Found model at: {d}")
            return d
    return None


def _find_embedding_model_dir(search_paths: List[str]) -> Optional[str]:
    for d in search_paths:
        if not os.path.isdir(d):
            continue
        config_file = os.path.join(d, "config.json")
        if os.path.exists(config_file):
            logger.info(f"Found embedding model at: {d}")
            return d
    return None


def _validate_onnx_file(filepath: str) -> bool:
    try:
        with open(filepath, "rb") as f:
            magic = f.read(8)
        return magic[:4] == b'\x08\x07' or magic[:4] == b'\x89HDF' or len(magic) >= 4
    except Exception:
        return False


def _validate_sherpa_tokens(tokens_path: str) -> bool:
    try:
        with open(tokens_path, "r", encoding="utf-8") as f:
            for i, line in enumerate(f):
                line = line.strip()
                if not line:
                    continue
                parts = line.split()
                if len(parts) >= 2:
                    try:
                        float(parts[-1])
                        if i < 20:
                            continue
                    except ValueError:
                        pass
                if len(parts) == 2:
                    try:
                        int(parts[-1])
                        return True
                    except ValueError:
                        pass
                if len(parts) >= 2:
                    try:
                        val = float(parts[-1])
                        if val < 0:
                            logger.warning(f"tokens.txt appears to be FunASR format (negative weight at line {i+1}): {line[:50]}")
                            return False
                    except ValueError:
                        pass
                if i >= 30:
                    break
        return True
    except Exception as e:
        logger.warning(f"Failed to validate tokens.txt: {e}")
        return False


def _validate_sherpa_onnx_model(model_dir: str) -> bool:
    onnx_candidates = ["model.int8.onnx", "model.onnx", "model_q8.onnx", "model_quant.onnx"]
    onnx_path = None
    for name in onnx_candidates:
        p = os.path.join(model_dir, name)
        if os.path.exists(p):
            onnx_path = p
            break

    if not onnx_path:
        logger.error(f"No ONNX model file found in {model_dir}")
        return False

    if not _validate_onnx_file(onnx_path):
        logger.error(f"Invalid ONNX file: {onnx_path}")
        return False

    tokens_path = os.path.join(model_dir, "tokens.txt")
    if os.path.exists(tokens_path):
        if not _validate_sherpa_tokens(tokens_path):
            logger.error(f"tokens.txt in {model_dir} is not in sherpa-onnx format (FunASR format detected)")
            return False

    return True


def _find_asr_model_dir(search_paths: List[str]) -> Optional[str]:
    for d in search_paths:
        if not os.path.isdir(d):
            continue
        has_onnx = (
            os.path.exists(os.path.join(d, "model.int8.onnx"))
            or os.path.exists(os.path.join(d, "model.onnx"))
            or os.path.exists(os.path.join(d, "model_quant.onnx"))
        )
        has_tokens = (
            os.path.exists(os.path.join(d, "tokens.txt"))
            or os.path.exists(os.path.join(d, "tokens.json"))
        )
        if has_onnx and has_tokens:
            if not _validate_sherpa_onnx_model(d):
                logger.warning(f"ASR model at {d} failed validation (FunASR format?), skipping")
                continue
            logger.info(f"Found ASR model at: {d}")
            return d
    return None


def _resolve_asr_model_paths(model_dir: str) -> tuple:
    model_path = os.path.join(model_dir, "model.int8.onnx")
    if not os.path.exists(model_path):
        model_path = os.path.join(model_dir, "model.onnx")
    if not os.path.exists(model_path):
        model_path = os.path.join(model_dir, "model_quant.onnx")

    tokens_path = os.path.join(model_dir, "tokens.txt")
    if not os.path.exists(tokens_path):
        tokens_path = os.path.join(model_dir, "tokens.json")

    return model_path, tokens_path


def _load_sensevoice() -> Optional[Any]:
    model_dir = _find_asr_model_dir(SENSE_VOICE_SEARCH_PATHS)
    if not model_dir:
        logger.warning("SenseVoice model not found in search paths")
        return None

    import sherpa_onnx

    model_path, tokens_path = _resolve_asr_model_paths(model_dir)

    if not os.path.exists(model_path) or not os.path.exists(tokens_path):
        logger.error(f"SenseVoice model files incomplete: {model_dir}")
        return None

    logger.info(f"Loading SenseVoice model: {model_path}, tokens: {tokens_path}")
    try:
        recognizer = sherpa_onnx.OfflineRecognizer.from_sense_voice(
            model=model_path,
            tokens=tokens_path,
            num_threads=MAX_WORKERS,
            provider="cpu",
            language="auto",
            use_itn=True,
        )
        logger.info("SenseVoice model loaded successfully")
        return recognizer
    except Exception as e:
        logger.error(f"Failed to load SenseVoice model: {e}")
        return None


def _load_paraformer() -> Optional[Any]:
    model_dir = _find_asr_model_dir(PARAFORMER_SEARCH_PATHS)
    if not model_dir:
        logger.warning("Paraformer-zh model not found in search paths")
        return None

    import sherpa_onnx

    model_path, tokens_path = _resolve_asr_model_paths(model_dir)

    if not os.path.exists(model_path) or not os.path.exists(tokens_path):
        logger.error(f"Paraformer model files incomplete: {model_dir}")
        return None

    logger.info(f"Loading Paraformer-zh model: {model_path}, tokens: {tokens_path}")
    try:
        recognizer = sherpa_onnx.OfflineRecognizer.from_paraformer(
            paraformer=model_path,
            tokens=tokens_path,
            num_threads=MAX_WORKERS,
            provider="cpu",
        )
        logger.info("Paraformer-zh model loaded successfully")
        return recognizer
    except Exception as e:
        logger.error(f"Failed to load Paraformer-zh model: {e}")
        return None


def _find_qwen3_asr_model_dir(search_paths: List[str], require_tokenizer: bool = True) -> Optional[str]:
    for d in search_paths:
        if not os.path.isdir(d):
            continue
        has_conv = os.path.exists(os.path.join(d, "conv_frontend.onnx"))
        has_encoder = (
            os.path.exists(os.path.join(d, "encoder.int8.onnx"))
            or os.path.exists(os.path.join(d, "encoder.onnx"))
        )
        has_decoder = (
            os.path.exists(os.path.join(d, "decoder.int8.onnx"))
            or os.path.exists(os.path.join(d, "decoder.onnx"))
        )
        has_tokenizer = os.path.isdir(os.path.join(d, "tokenizer"))
        if has_conv and has_encoder and has_decoder and (has_tokenizer or not require_tokenizer):
            logger.info(f"Found Qwen3-ASR model at: {d} (tokenizer={'ok' if has_tokenizer else 'missing'})")
            return d
    return None


def _ensure_qwen3_tokenizer_available(model_dir: str) -> bool:
    tokenizer_dir = os.path.join(model_dir, "tokenizer")
    if os.path.isdir(tokenizer_dir):
        required = ["merges.txt", "vocab.json", "tokenizer_config.json"]
        if all(os.path.exists(os.path.join(tokenizer_dir, f)) for f in required):
            logger.info(f"Qwen3-ASR tokenizer already available at {tokenizer_dir}")
            return True

    logger.info(f"Qwen3-ASR tokenizer missing, attempting to download from ModelScope...")

    reg = ASR_MODELS_REGISTRY.get("qwen3_asr", {})
    onnx_repo = reg.get("ms_onnx_repo") or reg.get("ms_repo")
    if not onnx_repo:
        logger.error("No ModelScope repo configured for Qwen3-ASR tokenizer download")
        return False

    try:
        _download_modelscope_direct(
            onnx_repo, model_dir, "", "qwen3_asr",
            subdir_filter="", subdir_extra_prefixes=["tokenizer"]
        )
        if os.path.isdir(tokenizer_dir):
            required = ["merges.txt", "vocab.json", "tokenizer_config.json"]
            if all(os.path.exists(os.path.join(tokenizer_dir, f)) for f in required):
                logger.info(f"Qwen3-ASR tokenizer downloaded successfully to {tokenizer_dir}")
                return True

        logger.warning("Tokenizer download completed but files not found, trying GitHub fallback...")
    except Exception as e:
        logger.warning(f"ModelScope tokenizer download failed: {e}, trying GitHub fallback...")

    gh_url = reg.get("github_release_url")
    if gh_url:
        try:
            import tempfile
            tmp_dir = tempfile.mkdtemp(prefix="qwen3_tokenizer_gh_")
            _download_from_github_release(gh_url, tmp_dir, "", "qwen3_asr")
            src_tokenizer = os.path.join(tmp_dir, "tokenizer")
            if os.path.isdir(src_tokenizer):
                if os.path.exists(tokenizer_dir):
                    import shutil
                    shutil.rmtree(tokenizer_dir, ignore_errors=True)
                import shutil
                shutil.copytree(src_tokenizer, tokenizer_dir)
                logger.info(f"Qwen3-ASR tokenizer restored from GitHub release to {tokenizer_dir}")
                import shutil as _shutil
                try:
                    _shutil.rmtree(tmp_dir, ignore_errors=True)
                except Exception:
                    pass
                return True
            import shutil as _shutil
            try:
                _shutil.rmtree(tmp_dir, ignore_errors=True)
            except Exception:
                pass
        except Exception as e2:
            logger.error(f"GitHub tokenizer fallback also failed: {e2}")

    logger.error("All tokenizer download attempts failed")
    return False


def _load_qwen3_asr() -> Optional[Any]:
    model_dir = _find_qwen3_asr_model_dir(QWEN3_ASR_SEARCH_PATHS, require_tokenizer=False)
    if not model_dir:
        logger.warning("Qwen3-ASR model not found in search paths (requires sherpa-onnx ONNX format)")
        return None

    if not _ensure_qwen3_tokenizer_available(model_dir):
        logger.error("Qwen3-ASR cannot load: tokenizer directory missing and download failed")
        return None

    model_dir = _find_qwen3_asr_model_dir(QWEN3_ASR_SEARCH_PATHS, require_tokenizer=True)
    if not model_dir:
        logger.error("Qwen3-ASR model dir not found after tokenizer fix")
        return None

    import sherpa_onnx

    conv_frontend = os.path.join(model_dir, "conv_frontend.onnx")
    encoder = os.path.join(model_dir, "encoder.int8.onnx")
    if not os.path.exists(encoder):
        encoder = os.path.join(model_dir, "encoder.onnx")
    decoder = os.path.join(model_dir, "decoder.int8.onnx")
    if not os.path.exists(decoder):
        decoder = os.path.join(model_dir, "decoder.onnx")
    tokenizer = os.path.join(model_dir, "tokenizer")

    if not all(os.path.exists(p) for p in [conv_frontend, encoder, decoder]):
        logger.error(f"Qwen3-ASR model files incomplete: {model_dir}")
        return None
    if not os.path.isdir(tokenizer):
        logger.error(f"Qwen3-ASR tokenizer directory not found: {tokenizer}")
        return None

    logger.info(f"Loading Qwen3-ASR model: conv_frontend={conv_frontend}, encoder={encoder}, decoder={decoder}, tokenizer={tokenizer}")

    try:
        recognizer = sherpa_onnx.OfflineRecognizer.from_qwen3_asr(
            conv_frontend=conv_frontend,
            encoder=encoder,
            decoder=decoder,
            tokenizer=tokenizer,
            num_threads=MAX_WORKERS,
            sample_rate=16000,
            feature_dim=128,
            decoding_method="greedy_search",
            debug=False,
            provider="cpu",
            max_total_len=512,
            max_new_tokens=128,
            temperature=1e-06,
            top_p=0.8,
            seed=42,
        )
        logger.info("Qwen3-ASR model loaded successfully (from_qwen3_asr)")
        return recognizer
    except Exception as e:
        logger.error(f"Failed to load Qwen3-ASR model: {e}")
        return None


MODEL_LOADERS = {
    "sensevoice": _load_sensevoice,
    "paraformer": _load_paraformer,
    "qwen3_asr": _load_qwen3_asr,
}

MODEL_DISPLAY_NAMES = {
    "sensevoice": "SenseVoice",
    "paraformer": "Paraformer-zh",
    "qwen3_asr": "Qwen3-ASR-1.7B",
}

ASR_MODELS_REGISTRY = {
    "sensevoice": {
        "hf_repo": "csukuangfj/sherpa-onnx-sensevoice-zh",
        "ms_repo": "xiaowangge/sherpa-onnx-sense-voice-small",
    },
    "paraformer": {
        "hf_repo": "csukuangfj/sherpa-onnx-paraformer-zh-2023-09-14",
        "ms_repo": "pengzhendong/sherpa-onnx-paraformer-zh",
    },
    "qwen3_asr": {
        "hf_repo": "csukuangfj/sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25",
        "ms_repo": "zengshuishui/Qwen3-ASR-onnx",
        "ms_onnx_repo": "zengshuishui/Qwen3-ASR-onnx",
        "github_release_url": "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25.tar.bz2",
    },
}


def load_all_models():
    for model_key, loader in MODEL_LOADERS.items():
        try:
            recognizer = loader()
            if recognizer is not None:
                with model_lock:
                    loaded_models[model_key] = recognizer
                logger.info(f"Model '{model_key}' loaded and registered")
            else:
                logger.warning(f"Model '{model_key}' could not be loaded (files not found)")
        except Exception as e:
            logger.error(f"Error loading model '{model_key}': {e}")

    if not loaded_models:
        logger.error("No ASR models loaded! Transcription will not be available.")
    else:
        logger.info(f"Loaded {len(loaded_models)} model(s): {list(loaded_models.keys())}")


def _load_embedding_generic(model_name: str, model_dir: str) -> Optional[Any]:
    try:
        from sentence_transformers import SentenceTransformer
        logger.info(f"Loading {model_name} from: {model_dir}")
        model = SentenceTransformer(model_dir, device="cpu")
        logger.info(f"{model_name} loaded successfully (device=cpu)")
        return model
    except Exception as e:
        logger.error(f"Failed to load {model_name}: {e}")
        return None


def load_embedding_model(model_name: str) -> Optional[Any]:
    registry = EMBEDDING_MODELS_REGISTRY.get(model_name)
    if not registry:
        logger.error(f"Unknown embedding model: {model_name}")
        return None

    model_dir = _find_embedding_model_dir(registry["search_paths"])
    if not model_dir:
        logger.warning(f"Embedding model {model_name} not found in search paths")
        return None

    if registry["loader_type"] == "sentence_transformers":
        return _load_embedding_generic(model_name, model_dir)
    elif registry["loader_type"] == "transformers":
        return _load_embedding_generic(model_name, model_dir)
    return None


def load_all_embedding_models():
    for model_name in EMBEDDING_MODELS_REGISTRY:
        try:
            model = load_embedding_model(model_name)
            if model is not None:
                with embedding_lock:
                    loaded_embedding_models[model_name] = model
                logger.info(f"Embedding model '{model_name}' loaded")
            else:
                logger.warning(f"Embedding model '{model_name}' not found (will be available after download)")
        except Exception as e:
            logger.error(f"Error loading embedding model '{model_name}': {e}")

    if loaded_embedding_models:
        logger.info(f"Loaded {len(loaded_embedding_models)} embedding model(s): {list(loaded_embedding_models.keys())}")


def do_embed(text: str, model_name: Optional[str] = None) -> dict:
    if not model_name:
        model_name = "bge-base-zh-v1.5"

    with embedding_lock:
        model = loaded_embedding_models.get(model_name)

    if model is None:
        model = load_embedding_model(model_name)
        if model is None:
            raise RuntimeError(f"Embedding model '{model_name}' not available. Please download it first.")
        with embedding_lock:
            loaded_embedding_models[model_name] = model

    registry = EMBEDDING_MODELS_REGISTRY.get(model_name, {})
    dimension = registry.get("dimension", 768)

    if isinstance(model, dict) and "model" in model and "tokenizer" in model:
        import torch
        tokenizer = model["tokenizer"]
        m = model["model"]
        encoded = tokenizer(text, return_tensors="pt", padding=True, truncation=True, max_length=512)
        with torch.no_grad():
            outputs = m(**encoded)
        last_hidden = outputs.last_hidden_state
        attention_mask = encoded["attention_mask"]
        mask_expanded = attention_mask.unsqueeze(-1).expand(last_hidden.size()).float()
        sum_embeddings = torch.sum(last_hidden * mask_expanded, dim=1)
        sum_mask = torch.clamp(mask_expanded.sum(dim=1), min=1e-9)
        mean_embeddings = sum_embeddings / sum_mask
        vector = mean_embeddings[0].tolist()
    else:
        embedding = model.encode(text, normalize_embeddings=True)
        vector = embedding.tolist()

    actual_dim = len(vector)
    return {
        "embedding": vector,
        "model": model_name,
        "dimension": actual_dim,
    }


def do_embed_batch(texts: List[str], model_name: Optional[str] = None) -> List[dict]:
    if not model_name:
        model_name = "bge-base-zh-v1.5"

    with embedding_lock:
        model = loaded_embedding_models.get(model_name)

    if model is None:
        model = load_embedding_model(model_name)
        if model is None:
            raise RuntimeError(f"Embedding model '{model_name}' not available.")
        with embedding_lock:
            loaded_embedding_models[model_name] = model

    results = []
    for text in texts:
        result = do_embed(text, model_name)
        results.append(result)
    return results


def get_recognizer(model: Optional[str] = None) -> tuple:
    with model_lock:
        if not loaded_models:
            raise RuntimeError("No ASR models loaded")

        if model:
            model_lower = model.lower().replace("-", "_").replace(" ", "_")
            key_map = {
                "sensevoice": "sensevoice",
                "sherpa_onnx_sensevoice": "sensevoice",
                "sherpa_onnx": "sensevoice",
                "paraformer_zh": "paraformer",
                "paraformer": "paraformer",
                "qwen3_asr_1_7b": "qwen3_asr",
                "qwen3_asr": "qwen3_asr",
            }
            resolved_key = key_map.get(model_lower)
            if resolved_key and resolved_key in loaded_models:
                return loaded_models[resolved_key], resolved_key

        if DEFAULT_MODEL in loaded_models:
            return loaded_models[DEFAULT_MODEL], DEFAULT_MODEL

        first_key = next(iter(loaded_models))
        return loaded_models[first_key], first_key


def _transcribe_chunk(args):
    idx, chunk_data, sr, recognizer = args
    stream = recognizer.create_stream()
    stream.accept_waveform(sr, chunk_data)
    recognizer.decode_stream(stream)
    return idx, stream.result.text.strip()


def _read_audio(audio_path: str) -> tuple:
    import numpy as np
    import subprocess

    ext = os.path.splitext(audio_path)[1].lower()
    if ext not in (".wav", ".wave"):
        tmp_wav = audio_path + ".tmp.wav"
        try:
            cmd = [
                "ffmpeg", "-y", "-i", audio_path,
                "-vn", "-acodec", "pcm_s16le", "-ar", "16000", "-ac", "1", "-f", "wav",
                tmp_wav,
            ]
            result = subprocess.run(cmd, capture_output=True, timeout=30)
            if result.returncode != 0:
                raise RuntimeError(f"ffmpeg conversion failed: {result.stderr.decode()[:500]}")
            wav_path = tmp_wav
        except Exception:
            if os.path.exists(tmp_wav):
                os.remove(tmp_wav)
            raise
    else:
        wav_path = audio_path

    try:
        with wave.open(wav_path, "rb") as wf:
            frames = wf.getnframes()
            audio_data = wf.readframes(frames)
            sample_rate = wf.getframerate()
    finally:
        if ext not in (".wav", ".wave") and os.path.exists(wav_path):
            os.remove(wav_path)

    audio_array = np.frombuffer(audio_data, dtype=np.int16).astype(np.float32) / 32768.0
    return audio_array, sample_rate


def do_transcribe(audio_path: str, model: Optional[str] = None) -> dict:
    recognizer, model_key = get_recognizer(model)

    if not os.path.exists(audio_path):
        raise FileNotFoundError(f"Audio file not found: {audio_path}")

    audio_array, sample_rate = _read_audio(audio_path)
    total_duration = len(audio_array) / sample_rate

    chunk_duration = min(CHUNK_DURATION, max(10, total_duration / 4))
    chunk_samples = int(chunk_duration * sample_rate)
    num_chunks = max(1, (len(audio_array) + chunk_samples - 1) // chunk_samples)

    if num_chunks <= 1:
        stream = recognizer.create_stream()
        stream.accept_waveform(sample_rate, audio_array)
        recognizer.decode_stream(stream)
        text = stream.result.text.strip()
        formatted_text = _split_into_paragraphs(text)
        return {
            "text": formatted_text,
            "segments": [{"start": 0, "end": total_duration, "text": text}],
            "language": "auto",
            "duration": total_duration,
            "model": MODEL_DISPLAY_NAMES.get(model_key, model_key),
        }

    logger.info(f"Audio {total_duration:.0f}s, splitting into {num_chunks} chunks for parallel transcription (model: {model_key})...")

    chunk_args = []
    for i in range(num_chunks):
        start = i * chunk_samples
        end = min(start + chunk_samples, len(audio_array))
        chunk_args.append((i, audio_array[start:end], sample_rate, recognizer))

    num_workers = min(MAX_WORKERS, num_chunks)
    with ThreadPoolExecutor(max_workers=num_workers) as ex:
        results = list(ex.map(_transcribe_chunk, chunk_args))

    results.sort(key=lambda x: x[0])
    all_text = []
    all_segments = []
    for idx, chunk_text in results:
        if chunk_text:
            all_text.append(chunk_text)
            offset = idx * chunk_samples / sample_rate
            chunk_dur = min(chunk_duration, total_duration - offset)
            all_segments.append({"start": round(offset, 2), "end": round(offset + chunk_dur, 2), "text": chunk_text})

    raw_text = "".join(all_text)
    full_text = _split_into_paragraphs(raw_text)
    return {
        "text": full_text,
        "segments": all_segments,
        "language": "auto",
        "duration": total_duration,
        "model": MODEL_DISPLAY_NAMES.get(model_key, model_key),
    }


def do_transcribe_streaming(audio_path: str, model: Optional[str] = None):
    recognizer, model_key = get_recognizer(model)

    if not os.path.exists(audio_path):
        raise FileNotFoundError(f"Audio file not found: {audio_path}")

    audio_array, sample_rate = _read_audio(audio_path)
    total_duration = len(audio_array) / sample_rate

    chunk_duration = min(CHUNK_DURATION, max(10, total_duration / 4))
    chunk_samples = int(chunk_duration * sample_rate)
    num_chunks = max(1, (len(audio_array) + chunk_samples - 1) // chunk_samples)

    yield {
        "type": "info",
        "total_duration": total_duration,
        "num_chunks": num_chunks,
        "chunk_duration": chunk_duration,
        "model": MODEL_DISPLAY_NAMES.get(model_key, model_key),
    }

    if num_chunks <= 1:
        stream = recognizer.create_stream()
        stream.accept_waveform(sample_rate, audio_array)
        recognizer.decode_stream(stream)
        text = stream.result.text.strip()
        formatted_text = _split_into_paragraphs(text)
        yield {"type": "chunk", "index": 0, "total": 1, "text": text, "start": 0, "end": total_duration}
        yield {
            "type": "done",
            "text": formatted_text,
            "segments": [{"start": 0, "end": total_duration, "text": text}],
            "language": "auto",
            "duration": total_duration,
            "model": MODEL_DISPLAY_NAMES.get(model_key, model_key),
        }
        return

    logger.info(f"Streaming transcription: audio {total_duration:.0f}s, {num_chunks} chunks, parallel processing (model: {model_key})...")

    chunk_args = []
    for i in range(num_chunks):
        start = i * chunk_samples
        end = min(start + chunk_samples, len(audio_array))
        chunk_args.append((i, audio_array[start:end], sample_rate, recognizer))

    batch_size = min(4, num_chunks)
    all_results = []

    for batch_start in range(0, num_chunks, batch_size):
        batch = chunk_args[batch_start: batch_start + batch_size]
        batch_results = list(_executor.map(_transcribe_chunk, batch))
        batch_results.sort(key=lambda x: x[0])

        for idx, chunk_text in batch_results:
            offset = idx * chunk_samples / sample_rate
            chunk_dur = min(chunk_duration, total_duration - offset)
            seg = {"start": round(offset, 2), "end": round(offset + chunk_dur, 2), "text": chunk_text}
            all_results.append(seg)
            yield {
                "type": "chunk",
                "index": idx,
                "total": num_chunks,
                "text": chunk_text,
                "start": round(offset, 2),
                "end": round(offset + chunk_dur, 2),
            }

    all_results.sort(key=lambda x: x["start"])
    raw_text = "".join(s["text"] for s in all_results if s["text"])
    full_text = _split_into_paragraphs(raw_text)
    yield {
        "type": "done",
        "text": full_text,
        "segments": all_results,
        "language": "auto",
        "duration": total_duration,
        "model": MODEL_DISPLAY_NAMES.get(model_key, model_key),
    }


def extract_audio(video_path: str, output_path: Optional[str] = None) -> str:
    import subprocess

    if not os.path.exists(video_path):
        raise FileNotFoundError(f"Video file not found: {video_path}")
    if not output_path:
        base = os.path.splitext(video_path)[0]
        output_path = base + ".wav"
    cmd = [
        "ffmpeg", "-y", "-i", video_path,
        "-vn", "-acodec", "pcm_s16le", "-ar", "16000", "-ac", "1", "-f", "wav",
        output_path,
    ]
    result = subprocess.run(cmd, capture_output=True)
    if result.returncode != 0:
        raise RuntimeError(f"ffmpeg audio extraction failed: {result.stderr.decode()[:500]}")
    if not os.path.exists(output_path):
        raise RuntimeError("Audio extraction failed: output file not generated")
    return output_path


def resolve_path(raw_path: str) -> Path:
    candidate = Path(raw_path)
    if not candidate.is_absolute():
        raise ValueError("Path must be absolute")
    resolved = candidate.resolve(strict=False)
    for allowed_root in ALLOWED_ROOTS:
        try:
            root = allowed_root.resolve(strict=False)
            if root.exists():
                resolved.relative_to(root)
                return resolved
        except ValueError:
            continue
    raise ValueError(f"Path outside allowed directories ({', '.join(str(r) for r in ALLOWED_ROOTS)})")


def _resolve_repo_id(model_name: str, source: str) -> str:
    reg = None
    if model_name in EMBEDDING_MODELS_REGISTRY:
        reg = EMBEDDING_MODELS_REGISTRY[model_name]
    elif model_name in ASR_MODELS_REGISTRY:
        reg = ASR_MODELS_REGISTRY[model_name]

    if reg is None:
        return model_name

    repo_key = "ms_repo" if source == "modelscope" else "hf_repo"
    repo_id = reg.get(repo_key)

    if not repo_id:
        display_name = MODEL_DISPLAY_NAMES.get(model_name, model_name)
        if model_name in EMBEDDING_MODELS_REGISTRY:
            display_name = EMBEDDING_MODELS_REGISTRY[model_name].get("display_name", model_name)
        raise ValueError(f"{display_name} 暂不支持从 ModelScope 下载，请选择 HuggingFace 源")

    return repo_id


def _resolve_target_dir(model_name: str) -> str:
    local_model_dir = os.path.join(os.getcwd(), "data", "models", model_name.lower().replace(" ", "-"))
    try:
        os.makedirs(local_model_dir, exist_ok=True)
        test_file = os.path.join(local_model_dir, ".write_test")
        with open(test_file, "w") as f:
            f.write("test")
        os.remove(test_file)
        return local_model_dir
    except (PermissionError, OSError):
        pass
    if model_name in EMBEDDING_MODELS_REGISTRY:
        primary = EMBEDDING_MODELS_REGISTRY[model_name]["search_paths"][0]
        try:
            os.makedirs(primary, exist_ok=True)
            test_file = os.path.join(primary, ".write_test")
            with open(test_file, "w") as f:
                f.write("test")
            os.remove(test_file)
            return primary
        except (PermissionError, OSError):
            pass
    elif model_name in MODEL_DISPLAY_NAMES:
        primary = os.path.join(MODEL_BASE_DIR, model_name.lower().replace(" ", "-"))
        try:
            os.makedirs(primary, exist_ok=True)
            test_file = os.path.join(primary, ".write_test")
            with open(test_file, "w") as f:
                f.write("test")
            os.remove(test_file)
            return primary
        except (PermissionError, OSError):
            pass
    tmp_dir = os.path.join(tempfile.gettempdir(), "media_manager_models", model_name.lower().replace(" ", "-"))
    try:
        os.makedirs(tmp_dir, exist_ok=True)
        logger.warning(f"Using temp directory for model {model_name}: {tmp_dir}")
        return tmp_dir
    except (PermissionError, OSError):
        pass
    return local_model_dir


def _update_download_progress(task_id: str, progress: int, message: str = ""):
    with download_lock:
        if task_id in download_tasks:
            download_tasks[task_id]["progress"] = progress
            if message:
                download_tasks[task_id]["message"] = message


class _MSProgressCallback:
    def __init__(self, task_id: str, model_name: str):
        self.task_id = task_id
        self.model_name = model_name
        self._last_reported = 0
        self._total_files = 0
        self._downloaded_files = 0

    def __call__(self, progress: float, message: str = ""):
        pct = int(progress * 100)
        if pct >= self._last_reported + 5 or pct == 100:
            self._last_reported = pct
            _update_download_progress(self.task_id, pct, message or f"下载进度: {pct}%")


_ms_snapshot_params_cache = None

def _get_ms_snapshot_params() -> set:
    global _ms_snapshot_params_cache
    if _ms_snapshot_params_cache is not None:
        return _ms_snapshot_params_cache
    try:
        from modelscope.hub.snapshot_download import snapshot_download as ms_fn
    except ImportError:
        try:
            from modelscope import snapshot_download as ms_fn
        except ImportError:
            _ms_snapshot_params_cache = set()
            return _ms_snapshot_params_cache
    import inspect
    sig = inspect.signature(ms_fn)
    _ms_snapshot_params_cache = set(sig.parameters.keys())
    return _ms_snapshot_params_cache


_dir_monitors: Dict[str, dict] = {}
_dir_monitor_lock = Lock()

_MODEL_SIZE_ESTIMATES = {
    "sensevoice": 250,
    "paraformer": 900,
    "qwen3_asr": 1800,
    "bge-base-zh-v1.5": 420,
    "Qwen3-Embedding-0.6B": 1200,
}


def _start_dir_monitor(task_id: str, target_dir: str, model_name: str = "") -> threading.Thread | None:
    if not os.path.isdir(target_dir):
        return None

    initial_size = 0
    for root, dirs, files in os.walk(target_dir):
        for f in files:
            try:
                fp = os.path.join(root, f)
                initial_size += os.path.getsize(fp)
            except OSError:
                pass

    estimated_mb = _MODEL_SIZE_ESTIMATES.get(model_name, 500)
    estimated_bytes = estimated_mb * 1024 * 1024

    monitor_state = {
        "running": True,
        "initial_size": initial_size,
        "last_size": initial_size,
        "last_progress": 5,
        "estimated_bytes": estimated_bytes,
        "start_time": time.time(),
    }
    with _dir_monitor_lock:
        _dir_monitors[task_id] = monitor_state

    def _monitor_loop():
        while monitor_state["running"]:
            time.sleep(2)
            if not monitor_state["running"]:
                break
            try:
                current_size = 0
                file_count = 0
                for root, dirs, files in os.walk(target_dir):
                    for f in files:
                        try:
                            fp = os.path.join(root, f)
                            current_size += os.path.getsize(fp)
                            file_count += 1
                        except OSError:
                            pass
                monitor_state["last_size"] = current_size
                delta = current_size - monitor_state["initial_size"]
                if delta > 0:
                    size_based = min(88, int(delta / max(monitor_state["estimated_bytes"], 1) * 85))
                    elapsed = time.time() - monitor_state["start_time"]
                    time_based = min(88, int(elapsed / 300 * 85))
                    progress = max(size_based, time_based, monitor_state["last_progress"])
                    progress = min(progress, 90)
                    if progress > monitor_state["last_progress"]:
                        monitor_state["last_progress"] = progress
                        size_mb = current_size / (1024 * 1024)
                        _update_download_progress(task_id, progress, f"下载中... {size_mb:.1f} MB ({file_count} 文件)")
            except Exception:
                pass

    t = threading.Thread(target=_monitor_loop, daemon=True)
    t.start()
    return t


def _stop_dir_monitor(monitor_thread: threading.Thread | None):
    if monitor_thread is None:
        return
    for tid, state in list(_dir_monitors.items()):
        state["running"] = False
    with _dir_monitor_lock:
        _dir_monitors.pop(id(monitor_thread), None)


def _cleanup_temp_files(directory: str):
    if not os.path.isdir(directory):
        return
    for name in os.listdir(directory):
        if name.startswith("._____temp") or name.startswith(".tmp"):
            temp_path = os.path.join(directory, name)
            try:
                if os.path.isdir(temp_path):
                    import shutil
                    shutil.rmtree(temp_path, ignore_errors=True)
                elif os.path.isfile(temp_path):
                    os.remove(temp_path)
            except OSError:
                pass


def _convert_funasr_to_sherpa(model_dir: str):
    tokens_json_path = os.path.join(model_dir, "tokens.json")
    tokens_txt_path = os.path.join(model_dir, "tokens.txt")

    if os.path.exists(tokens_json_path) and not os.path.exists(tokens_txt_path):
        try:
            import json
            with open(tokens_json_path, "r", encoding="utf-8") as f:
                tokens_data = json.load(f)

            token_list = None
            if isinstance(tokens_data, list):
                token_list = tokens_data
            elif isinstance(tokens_data, dict) and "tokens" in tokens_data:
                token_list = tokens_data["tokens"]

            if token_list is not None:
                with open(tokens_txt_path, "w", encoding="utf-8") as f:
                    for idx, token in enumerate(token_list):
                        f.write(f"{str(token)} {idx}\n")
                logger.info(f"Converted tokens.json -> tokens.txt ({len(token_list)} tokens with IDs)")
            else:
                logger.warning(f"Unknown tokens.json format in {model_dir}, skipping conversion")
        except Exception as e:
            logger.warning(f"Failed to convert tokens.json to tokens.txt: {e}")

    if os.path.exists(tokens_txt_path):
        try:
            needs_conversion = False
            lines_checked = 0
            max_lines_to_check = 20
            with open(tokens_txt_path, "r", encoding="utf-8") as f:
                for line in f:
                    line = line.strip()
                    if not line:
                        continue
                    parts = line.split()
                    if len(parts) >= 2:
                        try:
                            val = float(parts[-1])
                            if val < 0:
                                needs_conversion = True
                                break
                        except ValueError:
                            pass
                    lines_checked += 1
                    if lines_checked >= max_lines_to_check:
                        break

            if needs_conversion:
                backup_path = tokens_txt_path + ".funasr_bak"
                import shutil
                if not os.path.exists(backup_path):
                    shutil.copy2(tokens_txt_path, backup_path)

                tokens = []
                with open(backup_path, "r", encoding="utf-8") as f:
                    for line in f:
                        line = line.strip()
                        if not line:
                            continue
                        parts = line.split()
                        if len(parts) >= 2:
                            tokens.append(parts[0])
                        elif len(parts) == 1:
                            tokens.append(parts[0])

                with open(tokens_txt_path, "w", encoding="utf-8") as f:
                    for idx, token in enumerate(tokens):
                        f.write(f"{token} {idx}\n")
                logger.info(f"Converted FunASR tokens.txt -> sherpa-onnx format ({len(tokens)} tokens)")
        except Exception as e:
            logger.warning(f"Failed to convert FunASR tokens.txt: {e}")

    model_quant_path = os.path.join(model_dir, "model_quant.onnx")
    model_int8_path = os.path.join(model_dir, "model.int8.onnx")

    if os.path.exists(model_quant_path) and not os.path.exists(model_int8_path):
        try:
            import shutil
            shutil.copy2(model_quant_path, model_int8_path)
            logger.info(f"Copied model_quant.onnx -> model.int8.onnx")
        except Exception as e:
            logger.warning(f"Failed to copy model_quant.onnx to model.int8.onnx: {e}")
            try:
                os.symlink(model_quant_path, model_int8_path)
                logger.info(f"Created symlink model_quant.onnx -> model.int8.onnx")
            except Exception as e2:
                logger.warning(f"Failed to create symlink: {e2}")


def _convert_qwen3_asr_safetensors_to_onnx(target_dir: str, task_id: str):
    import shutil

    if os.path.exists(os.path.join(target_dir, "conv_frontend.onnx")):
        logger.info("Qwen3-ASR ONNX files already exist, skipping conversion")
        return True

    safetensors_files = [f for f in os.listdir(target_dir) if f.endswith(".safetensors")]
    if not safetensors_files:
        logger.info("No safetensors files found, skipping ONNX conversion")
        return False

    _update_download_progress(task_id, 96, "检测到safetensors格式，正在转换为ONNX（首次转换需要较长时间）...")

    try:
        import torch
    except ImportError:
        logger.warning("PyTorch not installed, cannot convert safetensors to ONNX. Trying ONNX repo fallback...")
        return False

    try:
        from transformers import AutoModelForCausalLM, AutoTokenizer, AutoConfig
    except ImportError:
        logger.warning("transformers not installed, cannot convert safetensors to ONNX")
        return False

    try:
        import onnx
        import onnxruntime
    except ImportError:
        logger.warning("onnx/onnxruntime not installed, cannot convert to ONNX")
        return False

    _update_download_progress(task_id, 96, "加载safetensors模型权重...")

    try:
        config = AutoConfig.from_pretrained(target_dir, local_files_only=True)
        model = AutoModelForCausalLM.from_pretrained(
            target_dir,
            local_files_only=True,
            torch_dtype=torch.float32,
            device_map="cpu",
        )
        model.eval()
        tokenizer = AutoTokenizer.from_pretrained(target_dir, local_files_only=True)

        onnx_dir = os.path.join(target_dir, "onnx_export")
        os.makedirs(onnx_dir, exist_ok=True)

        _update_download_progress(task_id, 97, "导出ONNX模型...")

        dummy_input_ids = torch.randint(0, config.vocab_size, (1, 10), dtype=torch.long)
        dummy_attention_mask = torch.ones((1, 10), dtype=torch.long)

        onnx_path = os.path.join(onnx_dir, "model.onnx")
        torch.onnx.export(
            model,
            (dummy_input_ids, dummy_attention_mask),
            onnx_path,
            input_names=["input_ids", "attention_mask"],
            output_names=["logits"],
            dynamic_axes={
                "input_ids": {0: "batch", 1: "seq"},
                "attention_mask": {0: "batch", 1: "seq"},
                "logits": {0: "batch", 1: "seq"},
            },
            opset_version=17,
            do_constant_folding=True,
        )

        tokenizer_dir = os.path.join(target_dir, "tokenizer")
        os.makedirs(tokenizer_dir, exist_ok=True)
        tokenizer.save_pretrained(tokenizer_dir)

        for f in ["merges.txt", "vocab.json", "tokenizer_config.json", "tokenizer.json"]:
            src = os.path.join(target_dir, f)
            if os.path.exists(src) and not os.path.exists(os.path.join(tokenizer_dir, f)):
                shutil.copy2(src, os.path.join(tokenizer_dir, f))

        for f in safetensors_files:
            safetensors_path = os.path.join(target_dir, f)
            backup_path = safetensors_path + ".bak"
            if not os.path.exists(backup_path):
                shutil.move(safetensors_path, backup_path)
                logger.info(f"Backed up {f} -> {f}.bak")

        logger.info(f"Qwen3-ASR safetensors -> ONNX conversion completed: {onnx_path}")
        _update_download_progress(task_id, 98, "ONNX转换完成")
        return True

    except Exception as e:
        logger.error(f"Failed to convert safetensors to ONNX: {e}", exc_info=True)
        return False


def _reorganize_qwen3_asr_model(target_dir: str, source: str, task_id: str = ""):
    import shutil

    if os.path.exists(os.path.join(target_dir, "conv_frontend.onnx")):
        logger.info(f"Qwen3-ASR model already in correct format at {target_dir}")
        _ensure_qwen3_tokenizer_dir(target_dir)
        tokenizer_dir = os.path.join(target_dir, "tokenizer")
        if not os.path.isdir(tokenizer_dir) or not os.path.exists(os.path.join(tokenizer_dir, "vocab.json")):
            logger.info("Qwen3-ASR tokenizer missing after reorganize, downloading from ModelScope...")
            reg = ASR_MODELS_REGISTRY.get("qwen3_asr", {})
            onnx_repo = reg.get("ms_onnx_repo") or reg.get("ms_repo")
            if onnx_repo:
                try:
                    _download_modelscope_direct(onnx_repo, target_dir, task_id, "qwen3_asr", subdir_filter="", subdir_extra_prefixes=["tokenizer"])
                    logger.info("Qwen3-ASR tokenizer downloaded during reorganize")
                except Exception as e:
                    logger.warning(f"Failed to download tokenizer during reorganize: {e}")
        return

    subdirs_to_check = ["model_1.7B", "model_0.6B", "sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25"]
    for subdir_name in subdirs_to_check:
        subdir = os.path.join(target_dir, subdir_name)
        if os.path.isdir(subdir) and os.path.exists(os.path.join(subdir, "conv_frontend.onnx")):
            logger.info(f"Found Qwen3-ASR ONNX files in subdirectory: {subdir_name}, moving to root")
            for item in os.listdir(subdir):
                src = os.path.join(subdir, item)
                dst = os.path.join(target_dir, item)
                if os.path.exists(dst):
                    if os.path.isdir(dst):
                        shutil.rmtree(dst)
                    else:
                        os.remove(dst)
                shutil.move(src, dst)
            try:
                os.rmdir(subdir)
            except OSError:
                pass
            _ensure_qwen3_tokenizer_dir(target_dir)
            return

    for root, dirs, files in os.walk(target_dir):
        for f in files:
            if f == "conv_frontend.onnx":
                onnx_dir = root
                if onnx_dir != target_dir:
                    logger.info(f"Found conv_frontend.onnx in {onnx_dir}, moving files to root")
                    for item in os.listdir(onnx_dir):
                        src = os.path.join(onnx_dir, item)
                        dst = os.path.join(target_dir, item)
                        if os.path.exists(dst):
                            if os.path.isdir(dst):
                                shutil.rmtree(dst)
                            else:
                                os.remove(dst)
                        shutil.move(src, dst)
                    break
        else:
            continue
        break

    if os.path.exists(os.path.join(target_dir, "conv_frontend.onnx")):
        _ensure_qwen3_tokenizer_dir(target_dir)
        return

    safetensors_files = [f for f in os.listdir(target_dir) if f.endswith(".safetensors")]
    if safetensors_files:
        logger.info(f"Detected safetensors format ({len(safetensors_files)} files), attempting ONNX conversion...")
        if task_id:
            converted = _convert_qwen3_asr_safetensors_to_onnx(target_dir, task_id)
        else:
            converted = _convert_qwen3_asr_safetensors_to_onnx(target_dir, "")

        if not converted:
            logger.info("safetensors->ONNX conversion failed, trying ONNX repo fallback...")
            reg = ASR_MODELS_REGISTRY.get("qwen3_asr", {})
            onnx_repo = reg.get("ms_onnx_repo")
            onnx_fallback_ok = False

            if onnx_repo:
                logger.info(f"Fallback: downloading ONNX from ModelScope {onnx_repo}...")
                _cleanup_safetensors_files(target_dir)
                try:
                    _download_modelscope_direct(onnx_repo, target_dir, task_id, "qwen3_asr", subdir_filter="model_0.6B", subdir_extra_prefixes=["tokenizer"])
                    for subdir_name in ["model_1.7B", "model_0.6B"]:
                        subdir = os.path.join(target_dir, subdir_name)
                        if os.path.isdir(subdir) and os.path.exists(os.path.join(subdir, "conv_frontend.onnx")):
                            for item in os.listdir(subdir):
                                src = os.path.join(subdir, item)
                                dst = os.path.join(target_dir, item)
                                if os.path.exists(dst):
                                    if os.path.isdir(dst):
                                        shutil.rmtree(dst)
                                    else:
                                        os.remove(dst)
                                shutil.move(src, dst)
                            try:
                                os.rmdir(subdir)
                            except OSError:
                                pass
                            break
                    onnx_fallback_ok = True
                except Exception as e:
                    logger.error(f"ModelScope ONNX repo fallback failed: {e}")

            if not onnx_fallback_ok:
                gh_url = reg.get("github_release_url")
                if gh_url:
                    logger.info(f"Fallback: downloading from GitHub Releases...")
                    _cleanup_safetensors_files(target_dir)
                    try:
                        _download_from_github_release(gh_url, target_dir, task_id or "", "qwen3_asr")
                    except Exception as e:
                        logger.error(f"GitHub Releases fallback also failed: {e}")

    _ensure_qwen3_tokenizer_dir(target_dir)


def _cleanup_safetensors_files(target_dir: str):
    import shutil
    for f in os.listdir(target_dir):
        if f.endswith(".safetensors") or f.endswith(".safetensors.bak"):
            fp = os.path.join(target_dir, f)
            try:
                os.remove(fp)
                logger.info(f"Removed {f}")
            except Exception as e:
                logger.warning(f"Failed to remove {f}: {e}")


def _ensure_qwen3_tokenizer_dir(model_dir: str):
    import shutil

    tokenizer_dir = os.path.join(model_dir, "tokenizer")
    if os.path.isdir(tokenizer_dir):
        required = ["merges.txt", "vocab.json", "tokenizer_config.json"]
        has_any = any(os.path.exists(os.path.join(tokenizer_dir, f)) for f in required)
        if has_any:
            logger.info(f"Qwen3-ASR tokenizer directory already exists at {tokenizer_dir}")
            return

    if os.path.exists(os.path.join(model_dir, "merges.txt")) or os.path.exists(os.path.join(model_dir, "vocab.json")):
        os.makedirs(tokenizer_dir, exist_ok=True)
        tokenizer_files = ["merges.txt", "vocab.json", "tokenizer_config.json", "tokens.txt"]
        moved = 0
        for f in tokenizer_files:
            src = os.path.join(model_dir, f)
            if os.path.exists(src):
                dst = os.path.join(tokenizer_dir, f)
                shutil.move(src, dst)
                moved += 1
        logger.info(f"Moved {moved} tokenizer files to {tokenizer_dir}")
    else:
        logger.warning(f"No tokenizer files found in {model_dir} for Qwen3-ASR")


def _download_modelscope_direct(repo_id: str, target_dir: str, task_id: str, model_name: str, subdir_filter: str = "", subdir_extra_prefixes: List[str] = []):
    import requests as _requests
    from urllib.parse import quote_plus as _quote_plus

    _update_download_progress(task_id, 5, f"获取 ModelScope 仓库 {repo_id} 文件列表...")

    try:
        from modelscope.hub.api import HubApi
    except ImportError:
        raise RuntimeError("modelscope SDK not installed, cannot use direct download")

    hub_api = HubApi()
    try:
        repo_files = hub_api.get_model_files(model_id=repo_id, revision='master', recursive=True)
    except Exception as e:
        raise RuntimeError(f"Failed to list files for {repo_id}: {e}")

    allowed_prefixes = []
    if subdir_filter:
        allowed_prefixes.append(subdir_filter + "/")
    for pfx in subdir_extra_prefixes:
        allowed_prefixes.append(pfx + "/")

    all_files: List[Dict[str, Any]] = []
    for item in repo_files:
        item_type = item.get("Type", "")
        if item_type == "blob":
            file_path = item.get("Path", "") or item.get("Name", "")
            file_size = item.get("Size", 0)
            if file_path:
                if allowed_prefixes and not any(file_path.startswith(pfx) for pfx in allowed_prefixes):
                    continue
                all_files.append({
                    "path": file_path,
                    "size": file_size,
                })

    if not all_files:
        raise RuntimeError(f"ModelScope 仓库 {repo_id} 中没有找到可下载的文件")

    total_files = len(all_files)
    total_size = sum(f["size"] for f in all_files if f["size"])
    logger.info(f"ModelScope repo {repo_id}: {total_files} files, total size ~{total_size / (1024*1024):.1f} MB")

    _update_download_progress(task_id, 8, f"找到 {total_files} 个文件，开始下载...")

    try:
        from modelscope.hub.file_download import get_file_download_url as _get_file_url
        has_sdk_url = True
    except ImportError:
        has_sdk_url = False
        logger.warning("modelscope get_file_download_url not available, using manual URL construction")

    downloaded_bytes = 0
    for i, file_info in enumerate(all_files):
        file_path = file_info["path"]
        local_path = os.path.join(target_dir, file_path)
        local_dir = os.path.dirname(local_path)
        if local_dir:
            try:
                os.makedirs(local_dir, exist_ok=True)
            except PermissionError:
                raise RuntimeError(f"无法创建目录 {local_dir}，请检查磁盘权限。可尝试将模型下载到项目目录或 /tmp 下")

        if has_sdk_url:
            try:
                file_url = _get_file_url(model_id=repo_id, file_path=file_path, revision='master')
            except Exception as e:
                logger.warning(f"get_file_download_url failed for {file_path}: {e}, using manual URL")
                file_url = f"https://www.modelscope.cn/api/v1/models/{repo_id}/repo?Revision=master&FilePath={_quote_plus(file_path)}"
        else:
            file_url = f"https://www.modelscope.cn/api/v1/models/{repo_id}/repo?Revision=master&FilePath={_quote_plus(file_path)}"

        retry_count = 0
        max_retries = 3
        while retry_count < max_retries:
            try:
                with _requests.get(file_url, stream=True, timeout=600) as r:
                    r.raise_for_status()
                    content_length = int(r.headers.get("content-length", 0))
                    file_downloaded = 0
                    with open(local_path, "wb") as f:
                        for chunk in r.iter_content(chunk_size=65536):
                            if chunk:
                                f.write(chunk)
                                file_downloaded += len(chunk)
                                downloaded_bytes += len(chunk)

                    if content_length > 0 and file_downloaded < content_length * 0.95:
                        logger.warning(f"File {file_path} may be incomplete: {file_downloaded}/{content_length}")
                break
            except PermissionError as e:
                raise RuntimeError(f"写入文件 {local_path} 权限不足: {e}")
            except Exception as e:
                retry_count += 1
                if retry_count >= max_retries:
                    logger.error(f"Failed to download {file_path} after {max_retries} retries: {e}")
                    raise
                logger.warning(f"Retry {retry_count}/{max_retries} for {file_path}: {e}")
                time.sleep(2)

        file_pct = 8 + int((i + 1) / total_files * 82)
        if total_size > 0:
            size_pct = 8 + int(downloaded_bytes / total_size * 82)
            file_pct = max(file_pct, size_pct)
        file_pct = min(file_pct, 92)
        size_mb = downloaded_bytes / (1024 * 1024)
        _update_download_progress(task_id, file_pct, f"下载中... ({i+1}/{total_files} 文件, {size_mb:.1f} MB)")

    logger.info(f"Direct download completed: {total_files} files, {downloaded_bytes / (1024*1024):.1f} MB")


def _download_from_modelscope(repo_id: str, target_dir: str, task_id: str, model_name: str):
    _update_download_progress(task_id, 3, f"从 ModelScope 下载 {repo_id}...")

    try:
        sf = "model_0.6B" if model_name == "qwen3_asr" else ""
        extra = ["tokenizer"] if model_name == "qwen3_asr" else []
        _download_modelscope_direct(repo_id, target_dir, task_id, model_name, subdir_filter=sf, subdir_extra_prefixes=extra)
        return
    except Exception as direct_err:
        logger.warning(f"Direct ModelScope download failed: {direct_err}, trying SDK fallback...")
        _cleanup_temp_files(target_dir)

    try:
        from modelscope.hub.snapshot_download import snapshot_download as ms_snapshot_download
    except ImportError:
        try:
            from modelscope import snapshot_download as ms_snapshot_download
        except ImportError:
            raise RuntimeError(f"Direct download failed and modelscope SDK not installed. Direct error: {direct_err}")

    _update_download_progress(task_id, 5, f"使用 SDK 下载 {repo_id}...")

    ms_progress_cb = _MSProgressCallback(task_id, model_name)

    ms_sdk_cache = os.path.join(os.getcwd(), "data", "modelscope_cache")
    os.makedirs(ms_sdk_cache, exist_ok=True)

    _monitor_thread = _start_dir_monitor(task_id, target_dir, model_name)
    try:
        sig_params = _get_ms_snapshot_params()
        download_kwargs = {
            "model_id": repo_id,
            "local_dir": target_dir,
        }
        if model_name == "qwen3_asr":
            download_kwargs["allow_patterns"] = ["model_0.6B/*", "tokenizer/*"]
        if "cache_dir" in sig_params:
            download_kwargs["cache_dir"] = ms_sdk_cache
        if "progress_callbacks" in sig_params:
            download_kwargs["progress_callbacks"] = [ms_progress_cb]
        ms_snapshot_download(**download_kwargs)
    except (TypeError, ValueError) as e:
        logger.warning(f"ModelScope SDK attempt 1 failed: {e}, trying fallback...")
        _cleanup_temp_files(target_dir)
        try:
            fallback_kwargs = {"model_id": repo_id, "local_dir": target_dir}
            if model_name == "qwen3_asr":
                fallback_kwargs["allow_patterns"] = ["model_0.6B/*", "tokenizer/*"]
            if "cache_dir" in sig_params:
                fallback_kwargs["cache_dir"] = ms_sdk_cache
            ms_snapshot_download(**fallback_kwargs)
        except (TypeError, ValueError) as e2:
            logger.warning(f"ModelScope SDK attempt 2 failed: {e2}, trying final fallback...")
            _cleanup_temp_files(target_dir)
            final_kwargs = {"local_dir": target_dir}
            if "cache_dir" in sig_params:
                final_kwargs["cache_dir"] = ms_sdk_cache
            ms_snapshot_download(repo_id, **final_kwargs)
    finally:
        _stop_dir_monitor(_monitor_thread)


def _download_from_github_release(url: str, target_dir: str, task_id: str, model_name: str):
    import requests as _requests
    import tarfile
    import tempfile

    _update_download_progress(task_id, 5, f"从 GitHub 下载模型包...")

    tmp_dir = tempfile.mkdtemp(prefix="qwen3_asr_gh_")
    tar_path = os.path.join(tmp_dir, "model.tar.bz2")

    try:
        with _requests.get(url, stream=True, timeout=600) as r:
            r.raise_for_status()
            total = int(r.headers.get("content-length", 0))
            downloaded = 0
            with open(tar_path, "wb") as f:
                for chunk in r.iter_content(chunk_size=65536):
                    if chunk:
                        f.write(chunk)
                        downloaded += len(chunk)
                        if total > 0:
                            pct = 5 + int(downloaded / total * 80)
                            mb = downloaded / (1024 * 1024)
                            _update_download_progress(task_id, min(pct, 88), f"下载中... {mb:.1f} MB")

        _update_download_progress(task_id, 88, "解压模型包...")

        with tarfile.open(tar_path, "r:bz2") as tar:
            tar.extractall(path=tmp_dir)

        extracted_dirs = [d for d in os.listdir(tmp_dir)
                         if os.path.isdir(os.path.join(tmp_dir, d)) and d != "__MACOSX"]
        if not extracted_dirs:
            raise RuntimeError("GitHub release archive has no top-level directory")

        src_dir = os.path.join(tmp_dir, extracted_dirs[0])
        for item in os.listdir(src_dir):
            s = os.path.join(src_dir, item)
            d = os.path.join(target_dir, item)
            if os.path.exists(d):
                if os.path.isdir(d):
                    shutil.rmtree(d)
                else:
                    os.remove(d)
            shutil.move(s, d)

        _update_download_progress(task_id, 92, "GitHub 下载完成")
    finally:
        import shutil as _shutil
        try:
            _shutil.rmtree(tmp_dir, ignore_errors=True)
        except Exception:
            pass


def _download_model_task(model_name: str, source: str, task_id: str):
    with download_lock:
        download_tasks[task_id] = {
            "model_name": model_name,
            "source": source,
            "status": "downloading",
            "progress": 0,
            "message": "准备下载...",
            "error": None,
        }

    try:
        target_dir = _resolve_target_dir(model_name)
        repo_id = _resolve_repo_id(model_name, source)

        os.makedirs(target_dir, exist_ok=True)
        _cleanup_temp_files(target_dir)

        os.environ["MODELSCOPE_HUB_FILE_LOCK"] = "false"
        ms_cache_dir = os.path.join(os.getcwd(), "data", "modelscope_cache")
        os.makedirs(ms_cache_dir, exist_ok=True)
        os.environ["MODELSCOPE_CACHE"] = ms_cache_dir

        logger.info(f"Starting download: model={model_name}, source={source}, repo_id={repo_id}, target={target_dir}")

        if source == "huggingface":
            try:
                from huggingface_hub import snapshot_download
            except ImportError:
                raise RuntimeError("huggingface_hub not installed. Run: pip install huggingface_hub")

            _update_download_progress(task_id, 5, f"从 HuggingFace 下载 {repo_id}...")

            hf_success = False
            _monitor_thread = _start_dir_monitor(task_id, target_dir, model_name)
            try:
                try:
                    snapshot_download(
                        repo_id=repo_id,
                        local_dir=target_dir,
                        local_dir_use_symlinks=False,
                    )
                except TypeError:
                    snapshot_download(repo_id=repo_id, local_dir=target_dir)
                hf_success = True
            except Exception as hf_err:
                logger.warning(f"HuggingFace download failed: {hf_err}, falling back to ModelScope...")
                _update_download_progress(task_id, 2, "HuggingFace 下载失败，切换到 ModelScope...")
                _cleanup_temp_files(target_dir)

                ms_repo_id = _resolve_repo_id(model_name, "modelscope")
                ms_success = False
                if ms_repo_id:
                    try:
                        _download_from_modelscope(ms_repo_id, target_dir, task_id, model_name)
                        source = "modelscope"
                        ms_success = True
                    except Exception as ms_err:
                        logger.warning(f"ModelScope fallback also failed: {ms_err}, trying GitHub Releases...")
                        _update_download_progress(task_id, 2, "ModelScope 下载失败，尝试 GitHub Releases...")
                        _cleanup_temp_files(target_dir)

                if not ms_success:
                    reg = ASR_MODELS_REGISTRY.get(model_name) or EMBEDDING_MODELS_REGISTRY.get(model_name, {})
                    gh_url = reg.get("github_release_url") if isinstance(reg, dict) else None
                    if gh_url:
                        try:
                            _update_download_progress(task_id, 3, "从 GitHub Releases 下载...")
                            _download_from_github_release(gh_url, target_dir, task_id, model_name)
                            source = "github"
                        except Exception as gh_err:
                            raise RuntimeError(
                                f"HuggingFace: {hf_err}; ModelScope: {'tried' if ms_repo_id else 'N/A'}; GitHub: {gh_err}"
                            )
                    else:
                        raise RuntimeError(f"HuggingFace failed: {hf_err}; ModelScope also failed; no GitHub release available")
            finally:
                _stop_dir_monitor(_monitor_thread)

        elif source == "modelscope":
            _download_from_modelscope(repo_id, target_dir, task_id, model_name)

        else:
            raise ValueError(f"Unknown download source: {source}")

        _update_download_progress(task_id, 95, "下载完成，转换模型文件...")

        if model_name != "qwen3_asr":
            _convert_funasr_to_sherpa(target_dir)
        else:
            _reorganize_qwen3_asr_model(target_dir, source, task_id)

        _update_download_progress(task_id, 98, "文件转换完成，验证中...")

        with download_lock:
            download_tasks[task_id]["status"] = "completed"
            download_tasks[task_id]["progress"] = 100
            download_tasks[task_id]["message"] = "下载完成"

        logger.info(f"Model {model_name} downloaded successfully to {target_dir}")

        if model_name in EMBEDDING_MODELS_REGISTRY:
            logger.info(f"Loading embedding model {model_name} after download...")
            model = load_embedding_model(model_name)
            if model:
                with embedding_lock:
                    loaded_embedding_models[model_name] = model
                logger.info(f"Embedding model {model_name} loaded after download")
        elif model_name in MODEL_LOADERS:
            logger.info(f"Loading ASR model {model_name} after download...")
            loader = MODEL_LOADERS[model_name]
            recognizer = loader()
            if recognizer:
                with model_lock:
                    loaded_models[model_name] = recognizer
                logger.info(f"ASR model {model_name} loaded after download")

    except Exception as e:
        error_msg = str(e) if str(e) else repr(e) or "未知下载错误"
        display_name = MODEL_DISPLAY_NAMES.get(model_name, model_name)
        if model_name in EMBEDDING_MODELS_REGISTRY:
            display_name = EMBEDDING_MODELS_REGISTRY[model_name].get("display_name", model_name)
        user_msg = f"{display_name} 从 {source} 下载失败: {error_msg}"
        logger.error(f"Model download failed: {error_msg}", exc_info=True)
        with download_lock:
            download_tasks[task_id]["status"] = "failed"
            download_tasks[task_id]["error"] = user_msg
            download_tasks[task_id]["message"] = user_msg


_DESKTOP_UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
_MOBILE_UA = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1"
_FB_UA = "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html) facebookexternalhit/1.1"


def _parse_douyin_link(link: str) -> Optional[Dict[str, Any]]:
    import re as _re

    try:
        import requests as _requests
    except ImportError:
        logger.error("requests library not installed, cannot parse Douyin links")
        return None

    session = _requests.Session()
    session.headers.update({
        "Accept": "text/html,application/xhtml+xml,application/xml;q=0.9,image/webp,*/*;q=0.8",
        "Accept-Language": "zh-CN,zh;q=0.9,en;q=0.8",
        "Referer": "https://www.douyin.com/",
    })

    aweme_id = None

    if "v.douyin.com" in link:
        try:
            resp = session.get(link, headers={"User-Agent": _MOBILE_UA}, allow_redirects=True, timeout=15)
            resolved = resp.url
            m = _re.search(r'/video/(\d+)', resolved)
            if m:
                aweme_id = m.group(1)
            else:
                m = _re.search(r'modal_id=(\d+)', resolved)
                if m:
                    aweme_id = m.group(1)
        except Exception as e:
            logger.warning(f"Failed to resolve short URL: {e}")
            return None
    else:
        m = _re.search(r'/video/(\d+)', link)
        if m:
            aweme_id = m.group(1)

    if not aweme_id:
        logger.warning(f"Could not extract aweme_id from: {link}")
        return None

    logger.info(f"Extracted aweme_id: {aweme_id}")

    result = _try_detail_api(session, aweme_id)
    if result:
        return result

    result = _try_share_page(session, link, aweme_id)
    if result:
        return result

    result = _try_iteminfo_api(session, aweme_id)
    if result:
        return result

    result = _try_ssr_page(session, aweme_id)
    if result:
        return result

    return None


def _try_detail_api(session, aweme_id: str) -> Optional[Dict[str, Any]]:
    try:
        url = f"https://www.douyin.com/aweme/v1/web/aweme/detail/?aweme_id={aweme_id}&aid=6383&cookie_enabled=true"
        resp = session.get(url, headers={"User-Agent": _DESKTOP_UA, "Referer": "https://www.douyin.com/"}, timeout=15)
        data = resp.json()
        aweme = _extract_aweme_from_api(data, "aweme_detail")
        if aweme:
            return _build_result(aweme)
    except Exception as e:
        logger.debug(f"Detail API failed: {e}")
    return None


def _try_iteminfo_api(session, aweme_id: str) -> Optional[Dict[str, Any]]:
    try:
        url = f"https://www.iesdouyin.com/web/api/v2/aweme/iteminfo/?item_ids={aweme_id}"
        resp = session.get(url, headers={"User-Agent": _MOBILE_UA}, timeout=15)
        data = resp.json()
        items = data.get("item_list", [])
        if items:
            return _build_result(items[0])
    except Exception as e:
        logger.debug(f"Iteminfo API failed: {e}")
    return None


def _try_share_page(session, link: str, aweme_id: str) -> Optional[Dict[str, Any]]:
    try:
        share_url = f"https://www.iesdouyin.com/share/video/{aweme_id}/" if aweme_id else link
        resp = session.get(share_url, headers={"User-Agent": _FB_UA}, timeout=15)
        html = resp.text

        for pattern_name, pattern in [
            ("RENDER_DATA", _re.compile(r'id="RENDER_DATA"[^>]*>(.*?)</script>', _re.DOTALL)),
            ("_ROUTER_DATA", _re.compile(r'window\._ROUTER_DATA\s*=\s*({.*?})\s*;?\s*</script>', _re.DOTALL)),
            ("__INITIAL_STATE__", _re.compile(r'window\.__INITIAL_STATE__\s*=\s*({.*?})\s*;?\s*</script>', _re.DOTALL)),
        ]:
            m = pattern.search(html)
            if m:
                try:
                    from urllib.parse import unquote as _unquote
                    raw = _unquote(m.group(1)) if pattern_name == "RENDER_DATA" else m.group(1)
                    json_data = json.loads(raw)
                    aweme = _find_aweme_in_json(json_data, aweme_id)
                    if aweme:
                        return _build_result(aweme)
                except Exception as e:
                    logger.debug(f"Failed to parse {pattern_name}: {e}")

        ssr_match = _re.search(r'window\._SSR_DATA\s*=\s*({.*?})\s*;?\s*</script>', html, _re.DOTALL)
        if ssr_match:
            try:
                json_data = json.loads(ssr_match.group(1))
                aweme = _find_aweme_in_json(json_data, aweme_id)
                if aweme:
                    return _build_result(aweme)
            except Exception as e:
                logger.debug(f"Failed to parse _SSR_DATA: {e}")

    except Exception as e:
        logger.debug(f"Share page failed: {e}")
    return None


def _try_ssr_page(session, aweme_id: str) -> Optional[Dict[str, Any]]:
    try:
        url = f"https://www.douyin.com/video/{aweme_id}"
        resp = session.get(url, headers={"User-Agent": _DESKTOP_UA, "Referer": "https://www.douyin.com/"}, timeout=15)
        html = resp.text

        render_match = _re.search(r'id="RENDER_DATA"[^>]*>(.*?)</script>', html, _re.DOTALL)
        if render_match:
            try:
                from urllib.parse import unquote as _unquote
                raw = _unquote(render_match.group(1))
                json_data = json.loads(raw)
                aweme = _find_aweme_in_json(json_data, aweme_id)
                if aweme:
                    return _build_result(aweme)
            except Exception as e:
                logger.debug(f"Failed to parse SSR RENDER_DATA: {e}")

        router_match = _re.search(r'window\._ROUTER_DATA\s*=\s*({.*?})\s*;?\s*</script>', html, _re.DOTALL)
        if router_match:
            try:
                json_data = json.loads(router_match.group(1))
                aweme = _find_aweme_in_json(json_data, aweme_id)
                if aweme:
                    return _build_result(aweme)
            except Exception as e:
                logger.debug(f"Failed to parse SSR _ROUTER_DATA: {e}")

    except Exception as e:
        logger.debug(f"SSR page failed: {e}")
    return None


def _extract_aweme_from_api(data: dict, root_key: str) -> Optional[dict]:
    if root_key in data:
        return data[root_key]
    if "item_list" in data and data["item_list"]:
        return data["item_list"][0]
    return _find_aweme_in_json(data, None)


def _find_aweme_in_json(data: Any, aweme_id: Optional[str]) -> Optional[dict]:
    if isinstance(data, dict):
        for key in ["aweme_detail", "aweme", "detail", "item"]:
            if key in data and isinstance(data[key], dict):
                if "video" in data[key] or "desc" in data[key]:
                    return data[key]

        for path_keys in [
            ["loaderData", f"video_(id)_{aweme_id}", "awemeDetail"] if aweme_id else None,
            ["loaderData", "video_(id)", "awemeDetail"],
            ["app", "videoDetail"],
            ["data", "awemeDetail"],
        ]:
            if path_keys is None:
                continue
            obj = data
            found = True
            for k in path_keys:
                if isinstance(obj, dict) and k in obj:
                    obj = obj[k]
                else:
                    found = False
                    break
            if found and isinstance(obj, dict) and ("video" in obj or "desc" in obj):
                return obj

        if aweme_id:
            result = _find_by_aweme_id(data, aweme_id)
            if result:
                return result

        for v in data.values():
            result = _find_aweme_in_json(v, aweme_id)
            if result:
                return result
    elif isinstance(data, list):
        for item in data:
            result = _find_aweme_in_json(item, aweme_id)
            if result:
                return result
    return None


def _find_by_aweme_id(data: Any, aweme_id: str) -> Optional[dict]:
    if isinstance(data, dict):
        aid = data.get("aweme_id") or data.get("id")
        if aid and str(aid) == str(aweme_id) and ("video" in data or "desc" in data):
            return data
        for v in data.values():
            result = _find_by_aweme_id(v, aweme_id)
            if result:
                return result
    elif isinstance(data, list):
        for item in data:
            result = _find_by_aweme_id(item, aweme_id)
            if result:
                return result
    return None


def _build_result(aweme: dict) -> Dict[str, Any]:
    video_url = ""
    video_info = aweme.get("video", {})
    play_addr = video_info.get("play_addr", {})
    if isinstance(play_addr, dict):
        url_list = play_addr.get("url_list", [])
        if url_list:
            video_url = url_list[0]
        video_url = video_url or play_addr.get("uri", "")
    elif isinstance(play_addr, str):
        video_url = play_addr

    if not video_url:
        for key in ["playAddr", "play_api", "playApi"]:
            v = video_info.get(key)
            if isinstance(v, str) and v:
                video_url = v
                break
            elif isinstance(v, dict):
                url_list = v.get("url_list", [])
                if url_list:
                    video_url = url_list[0]
                    break

    if not video_url:
        bit_rate = video_info.get("bit_rate", [])
        if isinstance(bit_rate, list) and bit_rate:
            best = bit_rate[0]
            for br in bit_rate:
                if isinstance(br, dict):
                    play_addr_br = br.get("play_addr", {})
                    if isinstance(play_addr_br, dict):
                        url_list = play_addr_br.get("url_list", [])
                        if url_list:
                            best = br
            play_addr_best = best.get("play_addr", {})
            if isinstance(play_addr_best, dict):
                url_list = play_addr_best.get("url_list", [])
                if url_list:
                    video_url = url_list[0]

    if video_url and "playwm" in video_url:
        video_url = video_url.replace("playwm", "play")
    if video_url and video_url.startswith("http://"):
        video_url = video_url.replace("http://", "https://")

    cover_url = ""
    cover_info = video_info.get("cover", {})
    if isinstance(cover_info, dict):
        cover_url = cover_info.get("url_list", [""])[0] if cover_info.get("url_list") else ""
    if not cover_url:
        origin_cover = video_info.get("origin_cover", {})
        if isinstance(origin_cover, dict):
            cover_url = origin_cover.get("url_list", [""])[0] if origin_cover.get("url_list") else ""
        elif isinstance(origin_cover, str):
            cover_url = origin_cover
    if not cover_url:
        cover_info2 = aweme.get("cover", {})
        if isinstance(cover_info2, dict):
            cover_url = cover_info2.get("url_list", [""])[0] if cover_info2.get("url_list") else ""

    author_info = aweme.get("author", {})
    author_name = ""
    if isinstance(author_info, dict):
        author_name = author_info.get("nickname", "") or author_info.get("name", "")
    elif isinstance(author_info, str):
        author_name = author_info

    stats = aweme.get("statistics", {}) or aweme.get("stats", {})
    desc = aweme.get("desc", "") or aweme.get("title", "") or aweme.get("description", "")

    return {
        "video_id": str(aweme.get("aweme_id", "")),
        "title": desc,
        "author": author_name or "未知",
        "download_url": video_url,
        "cover": cover_url,
        "likes": stats.get("digg_count", 0) if isinstance(stats, dict) else 0,
        "comments": stats.get("comment_count", 0) if isinstance(stats, dict) else 0,
        "shares": stats.get("share_count", 0) if isinstance(stats, dict) else 0,
        "duration": video_info.get("duration", 0) if isinstance(video_info, dict) else 0,
    }


class TranscribeSidecarHandler(BaseHTTPRequestHandler):
    def _check_token(self) -> bool:
        if not SIDECAR_TOKEN:
            return True
        req_token = self.headers.get("X-Sidecar-Token", "")
        if req_token != SIDECAR_TOKEN:
            self._send_json({"status": "error", "error": "Unauthorized"}, 403)
            return False
        return True

    def _send_json(self, data, status=200):
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.end_headers()
        self.wfile.write(json.dumps(data, ensure_ascii=False).encode("utf-8"))

    def _send_sse(self, event_gen):
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream; charset=utf-8")
        self.send_header("Cache-Control", "no-cache")
        self.send_header("Connection", "close")
        self.send_header("X-Accel-Buffering", "no")
        self.end_headers()
        try:
            for event in event_gen:
                data = json.dumps(event, ensure_ascii=False)
                self.wfile.write(f"data: {data}\n\n".encode("utf-8"))
                self.wfile.flush()
        except Exception as e:
            logger.error(f"SSE stream error: {e}")
            try:
                err = json.dumps({"type": "error", "message": str(e)}, ensure_ascii=False)
                self.wfile.write(f"data: {err}\n\n".encode("utf-8"))
                self.wfile.flush()
            except Exception:
                pass

    def do_GET(self):
        if self.path != "/health":
            if not self._check_token():
                return
        if self.path == "/health":
            with model_lock:
                models_info = {}
                for key in loaded_models:
                    models_info[key] = MODEL_DISPLAY_NAMES.get(key, key)
            with embedding_lock:
                emb_info = {}
                for key in loaded_embedding_models:
                    emb_info[key] = EMBEDDING_MODELS_REGISTRY.get(key, {}).get("description", key)
            self._send_json({
                "status": "ok",
                "models_loaded": list(loaded_models.keys()),
                "models_info": models_info,
                "default_model": DEFAULT_MODEL,
                "embedding_models_loaded": list(loaded_embedding_models.keys()),
                "embedding_models_info": emb_info,
            })
        elif self.path.startswith("/parse"):
            self._handle_parse()
        elif self.path == "/models":
            with model_lock:
                models_list = []
                for key in MODEL_LOADERS:
                    is_loaded = key in loaded_models
                    display_name = MODEL_DISPLAY_NAMES.get(key, key)
                    search_paths = [
                        os.path.join(MODEL_BASE_DIR, key),
                        os.path.join(MODEL_BASE_DIR, display_name),
                        os.path.join(os.getcwd(), "data", "models", key),
                        os.path.join(os.getcwd(), "data", "models", display_name),
                        os.path.join(_LEGACY_MODEL_BASE, key),
                        os.path.join(_LEGACY_MODEL_BASE, display_name),
                    ]
                    if key == "qwen3_asr":
                        qwen3_extra = [
                            os.path.join(MODEL_BASE_DIR, "sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25"),
                            os.path.join(os.getcwd(), "data", "models", "sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25"),
                        ]
                        search_paths = qwen3_extra + search_paths
                        is_installed = _find_model_dir(search_paths, ["conv_frontend.onnx"]) is not None
                    else:
                        is_installed = _find_model_dir(search_paths, ["tokens.txt"]) is not None
                    models_list.append({
                        "id": key,
                        "name": display_name,
                        "loaded": is_loaded,
                        "installed": is_installed,
                        "type": "asr",
                    })
            self._send_json({"models": models_list})
        elif self.path == "/embedding-models":
            models_list = []
            for key, reg in EMBEDDING_MODELS_REGISTRY.items():
                with embedding_lock:
                    is_loaded = key in loaded_embedding_models
                is_installed = _find_embedding_model_dir(reg["search_paths"]) is not None
                models_list.append({
                    "id": key,
                    "name": reg["name"],
                    "dimension": reg["dimension"],
                    "description": reg.get("description", ""),
                    "loaded": is_loaded,
                    "installed": is_installed,
                    "type": "embedding",
                    "hf_repo": reg.get("hf_repo") or "",
                    "ms_repo": reg.get("ms_repo") or "",
                })
            self._send_json({"models": models_list})
        elif self.path.startswith("/download-status/"):
            task_id = self.path.split("/download-status/")[-1]
            with download_lock:
                task = download_tasks.get(task_id, {"status": "not_found"})
            self._send_json(task)
        elif self.path == "/builtin-models":
            asr_list = []
            for key in MODEL_LOADERS:
                with model_lock:
                    is_loaded = key in loaded_models
                display_name = MODEL_DISPLAY_NAMES.get(key, key)
                search_paths = [
                    os.path.join(MODEL_BASE_DIR, key),
                    os.path.join(MODEL_BASE_DIR, display_name),
                    os.path.join(os.getcwd(), "data", "models", key),
                    os.path.join(os.getcwd(), "data", "models", display_name),
                    os.path.join(_LEGACY_MODEL_BASE, key),
                    os.path.join(_LEGACY_MODEL_BASE, display_name),
                ]
                if key == "qwen3_asr":
                    qwen3_extra = [
                        os.path.join(MODEL_BASE_DIR, "sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25"),
                        os.path.join(os.getcwd(), "data", "models", "sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25"),
                    ]
                    search_paths = qwen3_extra + search_paths
                    is_installed = _find_model_dir(search_paths, ["conv_frontend.onnx"]) is not None
                else:
                    is_installed = _find_model_dir(search_paths, ["tokens.txt"]) is not None
                asr_list.append({
                    "id": key,
                    "name": MODEL_DISPLAY_NAMES.get(key, key),
                    "type": "asr",
                    "loaded": is_loaded,
                    "installed": is_installed,
                    "hf_repo": ASR_MODELS_REGISTRY.get(key, {}).get("hf_repo", ""),
                    "ms_repo": ASR_MODELS_REGISTRY.get(key, {}).get("ms_repo") or "",
                })

            emb_list = []
            for key, reg in EMBEDDING_MODELS_REGISTRY.items():
                with embedding_lock:
                    is_loaded = key in loaded_embedding_models
                is_installed = _find_embedding_model_dir(reg["search_paths"]) is not None
                emb_list.append({
                    "id": key,
                    "name": reg["name"],
                    "type": "embedding",
                    "dimension": reg["dimension"],
                    "loaded": is_loaded,
                    "installed": is_installed,
                    "hf_repo": reg.get("hf_repo", ""),
                    "ms_repo": reg.get("ms_repo", ""),
                })

            self._send_json({
                "asr": asr_list,
                "embedding": emb_list,
            })
        else:
            self._send_json({"status": "error", "error": "Unknown path"}, 404)

    def do_POST(self):
        if not self._check_token():
            return

        content_length = int(self.headers.get("Content-Length", 0))
        body = self.rfile.read(content_length).decode("utf-8")

        try:
            data = json.loads(body) if body else {}
        except json.JSONDecodeError:
            self._send_json({"status": "error", "error": "Invalid JSON"}, 400)
            return

        if self.path == "/transcribe":
            self._handle_transcribe(data)
        elif self.path == "/transcribe-stream":
            self._handle_transcribe_stream(data)
        elif self.path == "/extract-audio":
            self._handle_extract_audio(data)
        elif self.path == "/embed":
            self._handle_embed(data)
        elif self.path == "/download-model":
            self._handle_download_model(data)
        elif self.path == "/load-model":
            self._handle_load_model(data)
        elif self.path == "/tts":
            self._handle_tts(data)
        else:
            self._send_json({"status": "error", "error": "Unknown path"}, 404)

    def _handle_parse(self):
        from urllib.parse import urlparse, parse_qs, unquote
        parsed_url = urlparse(self.path)
        params = parse_qs(parsed_url.query)
        link = params.get("link", [""])[0]
        if not link:
            self._send_json({"status": "error", "error": "Missing link parameter"}, 400)
            return

        try:
            result = _parse_douyin_link(link)
            if result is None:
                self._send_json({"status": "error", "error": "Failed to parse Douyin link"}, 500)
                return
            self._send_json({"status": "success", "data": result})
        except Exception as e:
            logger.error(f"Douyin parse failed: {e}", exc_info=True)
            self._send_json({"status": "error", "error": str(e)}, 500)

    def _handle_transcribe(self, data: dict):
        audio_path = data.get("audio_path", "")
        model = data.get("model")
        if not audio_path:
            self._send_json({"status": "error", "error": "Missing audio_path"}, 400)
            return

        try:
            resolved = resolve_path(audio_path)
            if not resolved.exists():
                self._send_json({"status": "error", "error": f"File not found: {audio_path}"}, 400)
                return

            result = do_transcribe(str(resolved), model)
            self._send_json({"status": "success", "data": result})
        except Exception as e:
            logger.error(f"Transcription failed: {e}", exc_info=True)
            self._send_json({"status": "error", "error": str(e)}, 500)

    def _handle_transcribe_stream(self, data: dict):
        audio_path = data.get("audio_path", "")
        model = data.get("model")
        if not audio_path:
            self._send_json({"status": "error", "error": "Missing audio_path"}, 400)
            return

        try:
            resolved = resolve_path(audio_path)
            if not resolved.exists():
                self._send_json({"status": "error", "error": f"File not found: {audio_path}"}, 400)
                return

            event_gen = do_transcribe_streaming(str(resolved), model)
            self._send_sse(event_gen)
        except Exception as e:
            logger.error(f"Streaming transcription failed: {e}", exc_info=True)
            try:
                self._send_json({"status": "error", "error": str(e)}, 500)
            except Exception:
                pass

    def _handle_extract_audio(self, data: dict):
        video_path = data.get("video_path", "")
        if not video_path:
            self._send_json({"status": "error", "error": "Missing video_path"}, 400)
            return

        try:
            resolved = resolve_path(video_path)
            if not resolved.exists():
                self._send_json({"status": "error", "error": f"File not found: {video_path}"}, 400)
                return

            audio_path = extract_audio(str(resolved))
            self._send_json({"status": "success", "data": {"audio_path": audio_path}})
        except Exception as e:
            logger.error(f"Audio extraction failed: {e}", exc_info=True)
            self._send_json({"status": "error", "error": str(e)}, 500)

    def _handle_embed(self, data: dict):
        text = data.get("text", "")
        model_name = data.get("model")
        texts = data.get("texts")

        if not text and not texts:
            self._send_json({"status": "error", "error": "Missing text or texts field"}, 400)
            return

        try:
            if texts:
                results = do_embed_batch(texts, model_name)
                self._send_json({"status": "success", "data": results})
            else:
                result = do_embed(text, model_name)
                self._send_json({"status": "success", "data": result})
        except Exception as e:
            logger.error(f"Embedding failed: {e}", exc_info=True)
            self._send_json({"status": "error", "error": str(e)}, 500)

    def _handle_download_model(self, data: dict):
        model_name = data.get("model_name", "")
        source = data.get("source", "huggingface")

        if not model_name:
            self._send_json({"status": "error", "error": "Missing model_name"}, 400)
            return

        if source not in ("huggingface", "modelscope"):
            self._send_json({"status": "error", "error": "source must be 'huggingface' or 'modelscope'"}, 400)
            return

        all_builtin = list(EMBEDDING_MODELS_REGISTRY.keys()) + list(MODEL_LOADERS.keys())
        if model_name not in all_builtin:
            self._send_json({"status": "error", "error": f"Unknown model: {model_name}. Available: {all_builtin}"}, 400)
            return

        task_id = hashlib.md5(f"{model_name}_{source}_{time.time()}".encode()).hexdigest()[:12]

        thread = threading.Thread(
            target=_download_model_task,
            args=(model_name, source, task_id),
            daemon=True,
        )
        thread.start()

        self._send_json({
            "status": "started",
            "task_id": task_id,
            "model_name": model_name,
            "source": source,
        })

    def _handle_load_model(self, data: dict):
        model_name = data.get("model_name", "")
        if not model_name:
            self._send_json({"status": "error", "error": "Missing model_name"}, 400)
            return

        if model_name in loaded_embedding_models:
            self._send_json({"status": "ok", "message": f"Embedding model '{model_name}' already loaded", "model_name": model_name, "model_type": "embedding"})
            return

        if model_name in loaded_models:
            self._send_json({"status": "ok", "message": f"ASR model '{model_name}' already loaded", "model_name": model_name, "model_type": "asr"})
            return

        if model_name in EMBEDDING_MODELS_REGISTRY:
            try:
                model = load_embedding_model(model_name)
                if model is None:
                    self._send_json({"status": "error", "error": f"Embedding model '{model_name}' not installed"}, 400)
                    return
                with embedding_lock:
                    loaded_embedding_models[model_name] = model
                logger.info(f"Embedding model '{model_name}' loaded on demand")
                self._send_json({"status": "ok", "message": f"Embedding model '{model_name}' loaded", "model_name": model_name, "model_type": "embedding"})
            except Exception as e:
                logger.error(f"Failed to load embedding model '{model_name}': {e}")
                self._send_json({"status": "error", "error": str(e)}, 500)
            return

        if model_name in MODEL_LOADERS:
            try:
                loader = MODEL_LOADERS[model_name]
                recognizer = loader()
                if recognizer is None:
                    self._send_json({"status": "error", "error": f"ASR model '{model_name}' not installed"}, 400)
                    return
                with model_lock:
                    loaded_models[model_name] = recognizer
                logger.info(f"ASR model '{model_name}' loaded on demand")
                self._send_json({"status": "ok", "message": f"ASR model '{model_name}' loaded", "model_name": model_name, "model_type": "asr"})
            except Exception as e:
                logger.error(f"Failed to load ASR model '{model_name}': {e}")
                self._send_json({"status": "error", "error": str(e)}, 500)
            return

        all_builtin = list(EMBEDDING_MODELS_REGISTRY.keys()) + list(MODEL_LOADERS.keys())
        self._send_json({"status": "error", "error": f"Unknown model: {model_name}. Available: {all_builtin}"}, 400)

    def _handle_tts(self, data: dict):
        text = data.get("text", "")
        voice = data.get("voice", "zh-CN-XiaoxiaoNeural")
        rate = data.get("rate", "+0%")
        volume = data.get("volume", "+0%")

        if not text:
            self._send_json({"status": "error", "error": "Missing text"}, 400)
            return

        try:
            import tempfile
            import asyncio

            tmp_dir = tempfile.mkdtemp(prefix="tts_")
            output_path = os.path.join(tmp_dir, "output.mp3")

            async def _do_tts():
                try:
                    import edge_tts
                    communicate = edge_tts.Communicate(text, voice, rate=rate, volume=volume)
                    await communicate.save(output_path)
                    return True
                except ImportError:
                    logger.error("edge_tts not installed, trying sherpa-onnx TTS fallback")
                    return False
                except Exception as e:
                    logger.error(f"edge_tts failed: {e}")
                    return False

            try:
                loop = asyncio.get_event_loop()
                if loop.is_running():
                    import concurrent.futures
                    with concurrent.futures.ThreadPoolExecutor() as pool:
                        success = pool.submit(lambda: asyncio.run(_do_tts())).result()
                else:
                    success = loop.run_until_complete(_do_tts())
            except RuntimeError:
                success = asyncio.run(_do_tts())

            if success and os.path.exists(output_path):
                with open(output_path, "rb") as f:
                    audio_data = f.read()
                self.send_response(200)
                self.send_header("Content-Type", "audio/mpeg")
                self.send_header("Content-Length", str(len(audio_data)))
                self.end_headers()
                self.wfile.write(audio_data)
                try:
                    os.remove(output_path)
                    os.rmdir(tmp_dir)
                except OSError:
                    pass
            else:
                self._send_json({"status": "error", "error": "TTS generation failed. Install edge-tts: pip install edge-tts"}, 500)
        except Exception as e:
            logger.error(f"TTS failed: {e}", exc_info=True)
            self._send_json({"status": "error", "error": str(e)}, 500)

    def log_message(self, format, *args):
        logger.info(f"{args[0]}" if args else "")


def main():
    logger.info(f"Transcribe Sidecar starting... port: {SIDECAR_PORT}")
    logger.info(f"Downloads root: {DOWNLOADS_ROOT}")
    logger.info(f"Model base dir: {MODEL_BASE_DIR}")
    logger.info(f"Embedding model base dir: {EMBEDDING_MODEL_BASE_DIR}")
    logger.info(f"Chunk duration: {CHUNK_DURATION}s, Max workers: {MAX_WORKERS}")

    load_all_models()
    load_all_embedding_models()

    if not loaded_models:
        logger.error("No ASR models loaded! Service will start but transcription will not be available.")

    server = HTTPServer((SIDECAR_HOST, SIDECAR_PORT), TranscribeSidecarHandler)
    logger.info(f"Transcribe Sidecar running at http://{SIDECAR_HOST}:{SIDECAR_PORT}")
    logger.info(f"  GET  /health            - Health check + model status")
    logger.info(f"  GET  /models            - List available ASR models")
    logger.info(f"  GET  /embedding-models  - List available embedding models")
    logger.info(f"  GET  /builtin-models    - List all builtin models (ASR + Embedding)")
    logger.info(f"  POST /transcribe        - Non-streaming transcription")
    logger.info(f"  POST /transcribe-stream - SSE streaming transcription")
    logger.info(f"  POST /extract-audio     - Extract audio from video")
    logger.info(f"  POST /embed             - Compute text embedding")
    logger.info(f"  POST /download-model    - Download model from HuggingFace/ModelScope")
    logger.info(f"  GET  /download-status/<id> - Check download progress")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        logger.info("Service stopped")
        server.server_close()


if __name__ == "__main__":
    main()
