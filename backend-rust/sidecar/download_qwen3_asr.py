
import os
import sys

# 添加当前目录到路径
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from transcribe_sidecar import ASR_MODELS_REGISTRY, _resolve_target_dir
from huggingface_hub import snapshot_download

model_name = "qwen3_asr"
repo_id = ASR_MODELS_REGISTRY[model_name]["hf_repo"]
target_dir = _resolve_target_dir(model_name)

print(f"Downloading Qwen3-ASR model from: {repo_id}")
print(f"Target directory: {target_dir}")

os.makedirs(target_dir, exist_ok=True)

try:
    snapshot_download(
        repo_id=repo_id,
        local_dir=target_dir,
        local_dir_use_symlinks=False,
    )
    print(f"\nDownload complete!")
    print(f"Model files saved to: {target_dir}")

    # 显示下载的文件
    print("\nDownloaded files:")
    for root, dirs, files in os.walk(target_dir):
        level = root.replace(target_dir, '').count(os.sep)
        indent = ' ' * 2 * level
        print(f"{indent}{os.path.basename(root)}/")
        sub_indent = ' ' * 2 * (level + 1)
        for file in files:
            print(f"{sub_indent}{file}")

except Exception as e:
    print(f"Download failed: {e}")
    import traceback
    traceback.print_exc()

