"""Audit native CUDA compiler resources without a GPU (Python 3.10+).

Pass the standard NVRTC shared library, not the Windows .alt.dll variant.
This compiles cubins for the requested architectures and reports compiler data;
it does not establish hardware correctness, occupancy, or throughput.
"""
import argparse
import ctypes as ct
import hashlib
import json
import os
import re
from pathlib import Path


def resources(log):
    entries = {}
    current = None
    for line in log.splitlines():
        match = re.search(r"Compiling entry function '([^']+)'", line)
        if match:
            current = entries.setdefault(match[1], {})
        if current is None:
            continue
        match = re.search(r"(\d+) bytes stack frame, (\d+) bytes spill stores, (\d+) bytes spill loads", line)
        if match:
            current.update(zip(("stack_bytes", "spill_store_bytes", "spill_load_bytes"), map(int, match.groups())))
        match = re.search(r"Used (\d+) registers", line)
        if match:
            current["registers_per_thread"] = int(match[1])
    if "registers_per_thread" not in entries.get("walk", {}):
        raise ValueError("compiler log did not report walk register usage")
    return entries


class Compiler:
    def __init__(self, library):
        # Retain the Windows search-directory handle throughout compilation.
        self.directory = os.add_dll_directory(str(library.parent)) if os.name == "nt" else None
        if os.name == "nt":
            os.environ["PATH"] = str(library.parent) + os.pathsep + os.environ.get("PATH", "")
        self.lib = ct.CDLL(str(library))
        signatures = {
            "nvrtcVersion": [ct.POINTER(ct.c_int), ct.POINTER(ct.c_int)],
            "nvrtcCreateProgram": [ct.POINTER(ct.c_void_p), ct.c_char_p, ct.c_char_p, ct.c_int, ct.c_void_p, ct.c_void_p],
            "nvrtcCompileProgram": [ct.c_void_p, ct.c_int, ct.POINTER(ct.c_char_p)],
            "nvrtcGetProgramLogSize": [ct.c_void_p, ct.POINTER(ct.c_size_t)],
            "nvrtcGetProgramLog": [ct.c_void_p, ct.c_void_p],
            "nvrtcGetCUBINSize": [ct.c_void_p, ct.POINTER(ct.c_size_t)],
            "nvrtcDestroyProgram": [ct.POINTER(ct.c_void_p)],
        }
        for name, arguments in signatures.items():
            function = getattr(self.lib, name)
            function.argtypes = arguments
            function.restype = ct.c_int
        self.lib.nvrtcGetErrorString.argtypes = [ct.c_int]
        self.lib.nvrtcGetErrorString.restype = ct.c_char_p

    def check(self, code):
        if code:
            raise ValueError(self.lib.nvrtcGetErrorString(code).decode())

    def version(self):
        major, minor = ct.c_int(), ct.c_int()
        self.check(self.lib.nvrtcVersion(ct.byref(major), ct.byref(minor)))
        return f"{major.value}.{minor.value}"

    def compile(self, source, architecture):
        program = ct.c_void_p()
        self.check(self.lib.nvrtcCreateProgram(ct.byref(program), source, b"cuda_kernel.cu", 0, None, None))
        try:
            options = [b"--std=c++14", f"--gpu-architecture={architecture}".encode(), b"--ptxas-options=-v"]
            code = self.lib.nvrtcCompileProgram(program, len(options), (ct.c_char_p * len(options))(*options))
            size = ct.c_size_t()
            self.check(self.lib.nvrtcGetProgramLogSize(program, ct.byref(size)))
            buffer = ct.create_string_buffer(max(1, size.value))
            self.check(self.lib.nvrtcGetProgramLog(program, buffer))
            log = buffer.value.decode(errors="replace")
            if code:
                raise ValueError(f"{architecture}: {log}")
            self.check(self.lib.nvrtcGetCUBINSize(program, ct.byref(size)))
            if not size.value:
                raise ValueError("compiler produced no cubin")
            return {"architecture": architecture, "cubin_bytes": size.value, "entries": resources(log), "compiler_log": log}
        finally:
            self.lib.nvrtcDestroyProgram(ct.byref(program))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--library", required=True, type=Path, help="Path to NVRTC DLL or shared library")
    parser.add_argument("--source", type=Path, default=Path(__file__).resolve().parents[1] / "src/cuda_kernel.cu")
    parser.add_argument("--arch", action="append", help="Repeatable real architecture, e.g. sm_89 or sm_120")
    args = parser.parse_args()
    architectures = args.arch or ["sm_89", "sm_120"]
    if any(not re.fullmatch(r"sm_\d{2,3}", arch) for arch in architectures):
        parser.error("architecture must be a real sm_NN/NNN target")
    try:
        source = args.source.read_bytes()
        compiler = Compiler(args.library.resolve(strict=True))
        result = {
            "schema": "ecdlp-participant/cuda-resources/v1",
            "nvrtc_version": compiler.version(),
            "source_sha256": hashlib.sha256(source).hexdigest(),
            "hardware_execution": False,
            "note": "Offline compiler resources only; driver-JIT resources and throughput must be measured on hardware.",
            "targets": [compiler.compile(source, arch) for arch in architectures],
        }
        print(json.dumps(result, indent=2))
    except (OSError, ValueError) as error:
        parser.exit(1, f"CUDA resource audit failed: {error}\n")


if __name__ == "__main__":
    main()
