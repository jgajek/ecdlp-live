"""Expose NVIDIA's pinned NVRTC wheel to subsequent GitHub Actions steps."""
import importlib.util
import os
from pathlib import Path

spec = importlib.util.find_spec("nvidia.cuda_nvrtc")
root = Path(next(iter(spec.submodule_search_locations)))
if os.name == "nt":
    with open(os.environ["GITHUB_PATH"], "a", encoding="utf-8") as stream:
        stream.write(f"{root / 'bin'}\n")
else:
    with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as stream:
        stream.write(f"LD_LIBRARY_PATH={root / 'lib'}:{os.environ.get('LD_LIBRARY_PATH', '')}\n")
