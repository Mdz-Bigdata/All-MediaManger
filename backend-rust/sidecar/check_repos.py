#!/usr/bin/env python3
import sys
sys.path.insert(0, '.')

from modelscope.hub.api import HubApi
hub = HubApi()

repos = [
    'manyeyes/speech_paraformer-large_asr_nat-zh-cn-16k-common-vocab8404-onnx',
    'manyeyes/paraformer-large-zh-en-offline',
    'manyeyes/aliparaformerasr-large-model-offline',
    'csukuangfj/sherpa-onnx-paraformer-zh-2023-09-14',
]

for repo in repos:
    print(f'=== {repo} ===')
    try:
        files = hub.get_model_files(model_id=repo, revision='master', recursive=True)
        total_size = 0
        for f in files:
            ftype = f.get('Type', '')
            if ftype == 'blob':
                name = f.get('Path', '') or f.get('Name', '')
                size = f.get('Size', 0)
                total_size += size
                size_mb = size / (1024*1024) if size else 0
                print(f'  {name} ({size_mb:.1f} MB)')
        print(f'  TOTAL: {total_size / (1024*1024):.1f} MB')
    except Exception as e:
        print(f'  Error: {e}')
    print()
