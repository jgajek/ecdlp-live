"""Validate release versions, package native binaries, and hash release assets."""
import argparse
import hashlib
import io
import json
import os
import re
import subprocess
import tarfile
import tomllib
import zipfile
from pathlib import Path


def check_version(root: Path, tag: str) -> str:
    version = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    pattern = r"v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?"
    match = re.fullmatch(pattern, tag)
    if not match or (match[4] and any(s.isdigit() and len(s) > 1 and s[0] == "0" for s in match[4].split("."))):
        raise ValueError("tag must be vMAJOR.MINOR.PATCH or a SemVer prerelease such as v0.2.0-rc.1")
    if tag != f"v{version}":
        raise ValueError(f"tag {tag} does not match Cargo.toml version {version}")
    packages = tomllib.loads((root / "Cargo.lock").read_text(encoding="utf-8"))["package"]
    local = [p for p in packages if p["name"] == "ecdlp-participant" and "source" not in p]
    if len(local) != 1 or local[0]["version"] != version:
        raise ValueError("Cargo.lock package version does not match Cargo.toml; refresh the lockfile")
    return version


def archive(destination: Path, prefix: str, files: dict[str, bytes], windows: bool):
    destination.parent.mkdir(parents=True, exist_ok=True)
    if destination.exists():
        raise ValueError(f"refusing to overwrite {destination}")
    if windows:
        with zipfile.ZipFile(destination, "x", compression=zipfile.ZIP_DEFLATED) as bundle:
            for name, data in sorted(files.items()):
                bundle.writestr(f"{prefix}/{name}", data)
    else:
        with tarfile.open(destination, "x:gz") as bundle:
            for name, data in sorted(files.items()):
                info = tarfile.TarInfo(f"{prefix}/{name}")
                info.size = len(data)
                info.mode = 0o755 if name == "ecdlp" else 0o644
                bundle.addfile(info, io.BytesIO(data))


def checksums(directory: Path):
    assets = sorted(p for p in directory.iterdir() if p.name.endswith((".zip", ".tar.gz")))
    if not assets:
        raise ValueError("no release archives found")
    lines = []
    for path in assets:
        with path.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        lines.append(f"{digest}  {path.name}\n")
    (directory / "SHA256SUMS").write_text("".join(lines), encoding="utf-8", newline="\n")


def check_variant(catalog, variant: str):
    if variant not in ("cpu", "cuda"):
        raise ValueError("unknown binary variant")
    if not catalog or any(row.get("cuda_compiled") is not (variant == "cuda") for row in catalog):
        raise ValueError(f"built binary does not match requested {variant} variant")


def tracked_public_notes(root: Path) -> dict[str, bytes]:
    paths = subprocess.check_output(
        ["git", "ls-files", "--", "docs/releases/*.md", "docs/benchmarks-*.md", "docs/benchmarks/", "docs/validation/cuda-sprint-memory-2026-12-20/", "docs/validation-char3-qpa-2026-12-24/", "docs/validation-char3-sprint-2026-12-24/", "docs/validation-precomp-v90-compat-2026-12-24/", "docs/validation-precomp-block-inv-2026-12-25/"], cwd=root, text=True
    ).splitlines()
    return {path: (root / path).read_bytes() for path in paths}


def tracked_vendor_sources(root: Path) -> dict[str, bytes]:
    paths = subprocess.check_output(
        ["git", "ls-files", "--", "third_party/gevermann"], cwd=root, text=True
    ).splitlines()
    if not {"third_party/gevermann/LICENSE", "third_party/gevermann/README.md"}.issubset(paths):
        raise ValueError("characteristic-three third-party license or credit is missing")
    return {path: (root / path).read_bytes() for path in paths}


def package(root: Path, tag: str, output: Path, variant: str = "cpu"):
    version = check_version(root, tag)
    rust = subprocess.check_output(["rustc", "-vV"], text=True)
    target = next(line.removeprefix("host: ") for line in rust.splitlines() if line.startswith("host: "))
    windows = "windows" in target
    binary_name = "ecdlp.exe" if windows else "ecdlp"
    binary = root / Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "release" / binary_name
    reported = subprocess.check_output([str(binary.resolve()), "--version"], text=True).strip()
    if reported != f"ecdlp {version}":
        raise ValueError(f"built binary version mismatch: {reported}")
    check_variant(json.loads(subprocess.check_output([str(binary.resolve()), "curves"], text=True)), variant)
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()
    files = {
        binary_name: binary.read_bytes(),
        "README.md": (root / "README.md").read_bytes(),
        "LICENSE": (root / "LICENSE").read_bytes(),
        "docs/technical.md": (root / "docs/technical.md").read_bytes(),
        "docs/benchmarks.md": (root / "docs/benchmarks.md").read_bytes(),
        "docs/benchmarks-2026-12-09-v0.7.2.md": (root / "docs/benchmarks-2026-12-09-v0.7.2.md").read_bytes(),
        "docs/benchmarks-2026-12-10-v0.7.3.md": (root / "docs/benchmarks-2026-12-10-v0.7.3.md").read_bytes(),
        "docs/benchmarks-2026-12-10-v0.7.4.md": (root / "docs/benchmarks-2026-12-10-v0.7.4.md").read_bytes(),
        "docs/benchmarks-2026-12-10-v0.7.5.md": (root / "docs/benchmarks-2026-12-10-v0.7.5.md").read_bytes(),
        "docs/benchmarks-2026-12-10-v0.7.7.md": (root / "docs/benchmarks-2026-12-10-v0.7.7.md").read_bytes(),
        "docs/benchmarks-80-2026-12-10-v0.7.5.md": (root / "docs/benchmarks-80-2026-12-10-v0.7.5.md").read_bytes(),
        "docs/benchmarks-80-2026-12-08.md": (root / "docs/benchmarks-80-2026-12-08.md").read_bytes(),
        "scripts/benchmark_cpu.py": (root / "scripts/benchmark_cpu.py").read_bytes(),
        "scripts/plan_frontier_q.py": (root / "scripts/plan_frontier_q.py").read_bytes(),
        "scripts/audit_ed448_model.py": (root / "scripts/audit_ed448_model.py").read_bytes(),
        "scripts/test_benchmark_cpu.py": (root / "scripts/test_benchmark_cpu.py").read_bytes(),
        "fixtures/ed448-model.json": (root / "fixtures/ed448-model.json").read_bytes(),
        "fixtures/benchmark-proof-2026-12-08-ecdlp36.json": (root / "fixtures/benchmark-proof-2026-12-08-ecdlp36.json").read_bytes(),
        "docs/solvers.md": (root / "docs/solvers.md").read_bytes(),
        "docs/char3-qpa.md": (root / "docs/char3-qpa.md").read_bytes(),
        "docs/daily.md": (root / "docs/daily.md").read_bytes(),
        "docs/validation-daily-field-logs-2026-12-15/proof.json": (root / "docs/validation-daily-field-logs-2026-12-15/proof.json").read_bytes(),
        "docs/validation-daily-field-logs-2026-12-15/result.json": (root / "docs/validation-daily-field-logs-2026-12-15/result.json").read_bytes(),
        "scripts/workstation-daily.ps1": (root / "scripts/workstation-daily.ps1").read_bytes(),
        "scripts/stop-workstation-daily.ps1": (root / "scripts/stop-workstation-daily.ps1").read_bytes(),
        "scripts/rehearse-cuda-sprint-memory.ps1": (root / "scripts/rehearse-cuda-sprint-memory.ps1").read_bytes(),
        "scripts/install-workstation-daily.ps1": (root / "scripts/install-workstation-daily.ps1").read_bytes(),
        "scripts/workstation-ss128-preload.ps1": (root / "scripts/workstation-ss128-preload.ps1").read_bytes(),
        "scripts/install-workstation-ss128-preload.ps1": (root / "scripts/install-workstation-ss128-preload.ps1").read_bytes(),
        "scripts/workstation-ss128-auto-preload.ps1": (root / "scripts/workstation-ss128-auto-preload.ps1").read_bytes(),
        "scripts/workstation-precompute-p96.ps1": (root / "scripts/workstation-precompute-p96.ps1").read_bytes(),
        "scripts/workstation-p96-postbuild.ps1": (root / "scripts/workstation-p96-postbuild.ps1").read_bytes(),
        "scripts/install-workstation-p96-postbuild.ps1": (root / "scripts/install-workstation-p96-postbuild.ps1").read_bytes(),
        "scripts/workstation-char3-sprint.ps1": (root / "scripts/workstation-char3-sprint.ps1").read_bytes(),
        "scripts/activate-workstation-char3-parallel.ps1": (root / "scripts/activate-workstation-char3-parallel.ps1").read_bytes(),
        "scripts/activate-workstation-char3-priority.ps1": (root / "scripts/activate-workstation-char3-priority.ps1").read_bytes(),
        "scripts/workstation-char3-sprint.example.json": (root / "scripts/workstation-char3-sprint.example.json").read_bytes(),
        "scripts/test_cuda_p96_precomp_special.ps1": (root / "scripts/test_cuda_p96_precomp_special.ps1").read_bytes(),
        "scripts/test_cuda_precomp_block_inv.ps1": (root / "scripts/test_cuda_precomp_block_inv.ps1").read_bytes(),
        "scripts/compare_cuda_p96_precomp.ps1": (root / "scripts/compare_cuda_p96_precomp.ps1").read_bytes(),
        "docs/validation-p96-special-2026-12-23/README.md": (root / "docs/validation-p96-special-2026-12-23/README.md").read_bytes(),
        "scripts/install-workstation-precompute-p96.ps1": (root / "scripts/install-workstation-precompute-p96.ps1").read_bytes(),
        "docs/record-sprint.md": (root / "docs/record-sprint.md").read_bytes(),
        "docs/cluster.md": (root / "docs/cluster.md").read_bytes(),
        "docs/mnt4.md": (root / "docs/mnt4.md").read_bytes(),
        "docs/validation-mnt4-ate.json": (root / "docs/validation-mnt4-ate.json").read_bytes(),
        "fixtures/mnt4-ate-pairing.json": (root / "fixtures/mnt4-ate-pairing.json").read_bytes(),
        "docs/validation-mnt4.json": (root / "docs/validation-mnt4.json").read_bytes(),
        "scripts/audit_mnt4_pairing.py": (root / "scripts/audit_mnt4_pairing.py").read_bytes(),
        "fixtures/mnt4-pairing.json": (root / "fixtures/mnt4-pairing.json").read_bytes(),
        "fixtures/mnt4-characteristic-prime.json": (root / "fixtures/mnt4-characteristic-prime.json").read_bytes(),
        "fixtures/mnt4-subgroup-prime.json": (root / "fixtures/mnt4-subgroup-prime.json").read_bytes(),
        "docs/sieve.md": (root / "docs/sieve.md").read_bytes(),
        "docs/curvesmash.md": (root / "docs/curvesmash.md").read_bytes(),
        "docs/development-plan.md": (root / "docs/development-plan.md").read_bytes(),
        "docs/validation-native.json": (root / "docs/validation-native.json").read_bytes(),
        "docs/validation-gpu-resources.json": (root / "docs/validation-gpu-resources.json").read_bytes(),
        "docs/validation-unit-class-ss128.json": (root / "docs/validation-unit-class-ss128.json").read_bytes(),
        "docs/validation-selective-sieve.json": (root / "docs/validation-selective-sieve.json").read_bytes(),
        "docs/validation-batch-remainders.json": (root / "docs/validation-batch-remainders.json").read_bytes(),
        "docs/validation-special-q.json": (root / "docs/validation-special-q.json").read_bytes(),
        "docs/validation-large-special-q.json": (root / "docs/validation-large-special-q.json").read_bytes(),
        "docs/validation-log-extension.json": (root / "docs/validation-log-extension.json").read_bytes(),
        "docs/validation-recursive-descent.json": (root / "docs/validation-recursive-descent.json").read_bytes(),
        "docs/validation-field-descent.json": (root / "docs/validation-field-descent.json").read_bytes(),
        "docs/validation-field-cache.json": (root / "docs/validation-field-cache.json").read_bytes(),
        "docs/validation-internal-q.json": (root / "docs/validation-internal-q.json").read_bytes(),
        "docs/validation-polynomial-search.json": (root / "docs/validation-polynomial-search.json").read_bytes(),
        "docs/validation-selected-field.json": (root / "docs/validation-selected-field.json").read_bytes(),
        "docs/validation-physical-q.json": (root / "docs/validation-physical-q.json").read_bytes(),
        "docs/validation-thin-q.json": (root / "docs/validation-thin-q.json").read_bytes(),
        "docs/validation-shared-disk.json": (root / "docs/validation-shared-disk.json").read_bytes(),
        "docs/validation-dual-side-descent.json": (root / "docs/validation-dual-side-descent.json").read_bytes(),
        "docs/validation-block-linear.json": (root / "docs/validation-block-linear.json").read_bytes(),
        "docs/validation-log-cycles.json": (root / "docs/validation-log-cycles.json").read_bytes(),
        "docs/validation-multi-source.json": (root / "docs/validation-multi-source.json").read_bytes(),
        "docs/validation-special-q-batch.json": (root / "docs/validation-special-q-batch.json").read_bytes(),
        "scripts/benchmark_batch.py": (root / "scripts/benchmark_batch.py").read_bytes(),
        "scripts/benchmark_grid.py": (root / "scripts/benchmark_grid.py").read_bytes(),
        "scripts/audit_grid_batch.py": (root / "scripts/audit_grid_batch.py").read_bytes(),
        "scripts/benchmark_q_orbits.py": (root / "scripts/benchmark_q_orbits.py").read_bytes(),
        "docs/validation-q-orbits.json": (root / "docs/validation-q-orbits.json").read_bytes(),
        "docs/validation-wide-norms.json": (root / "docs/validation-wide-norms.json").read_bytes(),
        "docs/validation-relation-core.json": (root / "docs/validation-relation-core.json").read_bytes(),
        "docs/validation-root-strips.json": (root / "docs/validation-root-strips.json").read_bytes(),
        "docs/validation-batch-base-sharing.json": (root / "docs/validation-batch-base-sharing.json").read_bytes(),
        "docs/validation-coalesced-sources.json": (root / "docs/validation-coalesced-sources.json").read_bytes(),
        "docs/validation-exact-sieve.json": (root / "docs/validation-exact-sieve.json").read_bytes(),
        "docs/validation-stream-filter.json": (root / "docs/validation-stream-filter.json").read_bytes(),
        "docs/validation-connected-ss128.json": (root / "docs/validation-connected-ss128.json").read_bytes(),
        "docs/quadratic-exceptions-design.md": (root / "docs/quadratic-exceptions-design.md").read_bytes(),
        "docs/validation-quadratic-exceptions.json": (root / "docs/validation-quadratic-exceptions.json").read_bytes(),
        "docs/validation-grid-batches.json": (root / "docs/validation-grid-batches.json").read_bytes(),
        "docs/validation-external-ss256.json": (root / "docs/validation-external-ss256.json").read_bytes(),
        "docs/validation-adaptive-q.json": (root / "docs/validation-adaptive-q.json").read_bytes(),
        "docs/validation-triple-large-primes.json": (root / "docs/validation-triple-large-primes.json").read_bytes(),
        "scripts/audit_q_selection.py": (root / "scripts/audit_q_selection.py").read_bytes(),
        "docs/validation-generated-q.json": (root / "docs/validation-generated-q.json").read_bytes(),
        "docs/validation-compact-sources.json": (root / "docs/validation-compact-sources.json").read_bytes(),
        "docs/validation-new-curves.json": (root / "docs/validation-new-curves.json").read_bytes(),
        "docs/validation-v416-curves.md": (root / "docs/validation-v416-curves.md").read_bytes(),
        "scripts/audit_log_extension.py": (root / "scripts/audit_log_extension.py").read_bytes(),
        "scripts/benchmark_selective.py": (root / "scripts/benchmark_selective.py").read_bytes(),
        "docs/validation.json": (root / "docs/validation.json").read_bytes(),
        "docs/validation-80.json": (root / "docs/validation-80.json").read_bytes(),
        "docs/validation-all-curves.json": (root / "docs/validation-all-curves.json").read_bytes(),
        "docs/validation-cuda.json": (root / "docs/validation-cuda.json").read_bytes(),
        "docs/validation-precomp80.json": (root / "docs/validation-precomp80.json").read_bytes(),
        "docs/validation-precomp80-hardware-proof.json": (root / "docs/validation-precomp80-hardware-proof.json").read_bytes(),
        "docs/validation-precomp-cache.json": (root / "docs/validation-precomp-cache.json").read_bytes(),
        "docs/validation-precomp-cache-built-proof.json": (root / "docs/validation-precomp-cache-built-proof.json").read_bytes(),
        "docs/validation-precomp-cache-reloaded-proof.json": (root / "docs/validation-precomp-cache-reloaded-proof.json").read_bytes(),
        "docs/validation-precomp-cache-final-proof.json": (root / "docs/validation-precomp-cache-final-proof.json").read_bytes(),
        "docs/validation-precomp80-cache-2026-12-14.json": (root / "docs/validation-precomp80-cache-2026-12-14.json").read_bytes(),
        "docs/validation-precomp80-cache-build-proof.json": (root / "docs/validation-precomp80-cache-build-proof.json").read_bytes(),
        "docs/validation-precomp80-cache-reload-proof.json": (root / "docs/validation-precomp80-cache-reload-proof.json").read_bytes(),
        "docs/validation-daily-prepared-2026-12-14.json": (root / "docs/validation-daily-prepared-2026-12-14.json").read_bytes(),
        "docs/validation-daily-prepared-build-proof.json": (root / "docs/validation-daily-prepared-build-proof.json").read_bytes(),
        "docs/validation-daily-prepared-reload-proof.json": (root / "docs/validation-daily-prepared-reload-proof.json").read_bytes(),
        "docs/validation-cuda96-kernel-handoff.json": (root / "docs/validation-cuda96-kernel-handoff.json").read_bytes(),
        "scripts/audit_curve_vectors.py": (root / "scripts/audit_curve_vectors.py").read_bytes(),
        "fixtures/new-curves.json": (root / "fixtures/new-curves.json").read_bytes(),
        "fixtures/v416-curves.json": (root / "fixtures/v416-curves.json").read_bytes(),
        "fixtures/v5-curves.json": (root / "fixtures/v5-curves.json").read_bytes(),
        "fixtures/field-logs-ss36.json": (root / "fixtures/field-logs-ss36.json").read_bytes(),
        "fixtures/field-logs-ss36.zip": (root / "fixtures/field-logs-ss36.zip").read_bytes(),
        "scripts/audit_ecdsa.py": (root / "scripts/audit_ecdsa.py").read_bytes(),
        "scripts/audit_daily_artifact.py": (root / "scripts/audit_daily_artifact.py").read_bytes(),
        "scripts/audit_ss128_balanced_product_2026_12_25.py": (root / "scripts/audit_ss128_balanced_product_2026_12_25.py").read_bytes(),
        "scripts/audit_ss128_fixed_projection_2026_12_25.py": (root / "scripts/audit_ss128_fixed_projection_2026_12_25.py").read_bytes(),
        "scripts/audit_ecdlp80_precomp_second_target.py": (root / "scripts/audit_ecdlp80_precomp_second_target.py").read_bytes(),
        "scripts/audit_cuda64_table29_2026_12_20.py": (root / "scripts/audit_cuda64_table29_2026_12_20.py").read_bytes(),
        "scripts/audit_ss68_table27_2026_12_20.py": (root / "scripts/audit_ss68_table27_2026_12_20.py").read_bytes(),
        "scripts/audit_small_sprint_modes_2026_12_20.py": (root / "scripts/audit_small_sprint_modes_2026_12_20.py").read_bytes(),
        "scripts/audit_cuda_sprint_memory_2026_12_20.py": (root / "scripts/audit_cuda_sprint_memory_2026_12_20.py").read_bytes(),
        "scripts/audit_polynomial.py": (root / "scripts/audit_polynomial.py").read_bytes(),
        "scripts/audit_polynomial_search.py": (root / "scripts/audit_polynomial_search.py").read_bytes(),
        "fixtures/sieve-polynomial-search-ss128.json": (root / "fixtures/sieve-polynomial-search-ss128.json").read_bytes(),
        "fixtures/sieve-fp2-ss128-selected.json": (root / "fixtures/sieve-fp2-ss128-selected.json").read_bytes(),
        "scripts/audit_factor_base.py": (root / "scripts/audit_factor_base.py").read_bytes(),
        "scripts/audit_schirokauer.py": (root / "scripts/audit_schirokauer.py").read_bytes(),
        "scripts/audit_cofactor.py": (root / "scripts/audit_cofactor.py").read_bytes(),
        "scripts/audit_relations.py": (root / "scripts/audit_relations.py").read_bytes(),
        "scripts/audit_units.py": (root / "scripts/audit_units.py").read_bytes(),
        "scripts/audit_log_system.py": (root / "scripts/audit_log_system.py").read_bytes(),
        "scripts/audit_rank.py": (root / "scripts/audit_rank.py").read_bytes(),
        "scripts/audit_field_logs.py": (root / "scripts/audit_field_logs.py").read_bytes(),
        "scripts/audit_field_target.py": (root / "scripts/audit_field_target.py").read_bytes(),
        "scripts/audit_curve_target.py": (root / "scripts/audit_curve_target.py").read_bytes(),
        "scripts/audit_unit_class.py": (root / "scripts/audit_unit_class.py").read_bytes(),
        "fixtures/sieve-unit-class-ss36.json": (root / "fixtures/sieve-unit-class-ss36.json").read_bytes(),
        "fixtures/sieve-unit-class-ss128.json": (root / "fixtures/sieve-unit-class-ss128.json").read_bytes(),
        "fixtures/sieve-unit-class-ss128-selected.json": (root / "fixtures/sieve-unit-class-ss128-selected.json").read_bytes(),
        "fixtures/sieve-pairings.json": (root / "fixtures/sieve-pairings.json").read_bytes(),
        "fixtures/sieve-curve-target-ss36.json": (root / "fixtures/sieve-curve-target-ss36.json").read_bytes(),
        "fixtures/sieve-field-target-ss36.json": (root / "fixtures/sieve-field-target-ss36.json").read_bytes(),
        "fixtures/sieve-recursive-descent-ss36.json": (root / "fixtures/sieve-recursive-descent-ss36.json").read_bytes(),
        "fixtures/sieve-recursive-lift-ss36.json": (root / "fixtures/sieve-recursive-lift-ss36.json").read_bytes(),
        "fixtures/sieve-recursive-target-lift-ss36.json": (root / "fixtures/sieve-recursive-target-lift-ss36.json").read_bytes(),
        "scripts/bench_cofactor.py": (root / "scripts/bench_cofactor.py").read_bytes(),
        "fixtures/sieve-cofactor-m127.json": (root / "fixtures/sieve-cofactor-m127.json").read_bytes(),
        "fixtures/sieve-schirokauer-ss128.json": (root / "fixtures/sieve-schirokauer-ss128.json").read_bytes(),
        "fixtures/sieve-factor-base-ss128-257.json": (root / "fixtures/sieve-factor-base-ss128-257.json").read_bytes(),
        "fixtures/sieve-fp2-ss128.json": (root / "fixtures/sieve-fp2-ss128.json").read_bytes(),
        "fixtures/sieve-relations-legacy.json": (root / "fixtures/sieve-relations-legacy.json").read_bytes(),
        "fixtures/sieve-unit-maps-ss-36.json": (root / "fixtures/sieve-unit-maps-ss-36.json").read_bytes(),
        "fixtures/sieve-unit-maps-ss-52.json": (root / "fixtures/sieve-unit-maps-ss-52.json").read_bytes(),
        "scripts/test_daily.py": (root / "scripts/test_daily.py").read_bytes(),
        "scripts/test_cluster.py": (root / "scripts/test_cluster.py").read_bytes(),
        "scripts/test_sieve.py": (root / "scripts/test_sieve.py").read_bytes(),
        "scripts/audit_quadratic_local.py": (root / "scripts/audit_quadratic_local.py").read_bytes(),
        "scripts/audit_quadratic_exceptions.py": (root / "scripts/audit_quadratic_exceptions.py").read_bytes(),
        "scripts/generate_exceptional_target_vectors.py": (root / "scripts/generate_exceptional_target_vectors.py").read_bytes(),
        "scripts/audit_quadratic_targets.py": (root / "scripts/audit_quadratic_targets.py").read_bytes(),
        "fixtures/quadratic-target-vectors.json": (root / "fixtures/quadratic-target-vectors.json").read_bytes(),
        "fixtures/sieve-quadratic-log-vectors-ss36.json": (root / "fixtures/sieve-quadratic-log-vectors-ss36.json").read_bytes(),
        "fixtures/sieve-linear-ss128.json": (root / "fixtures/sieve-linear-ss128.json").read_bytes(),
        "fixtures/sieve-rank-ss128.json": (root / "fixtures/sieve-rank-ss128.json").read_bytes(),
        "fixtures/sieve-linear-ss128-legacy-certificate.json": (root / "fixtures/sieve-linear-ss128-legacy-certificate.json").read_bytes(),
        "fixtures/beacon-2026-12-06.json": (root / "fixtures/beacon-2026-12-06.json").read_bytes(),
        "fixtures/beacon-2026-12-07.json": (root / "fixtures/beacon-2026-12-07.json").read_bytes(),
        "fixtures/beacon-2026-12-08.json": (root / "fixtures/beacon-2026-12-08.json").read_bytes(),
        "fixtures/beacon-2026-12-09.json": (root / "fixtures/beacon-2026-12-09.json").read_bytes(),
        "fixtures/beacon-2026-12-10.json": (root / "fixtures/beacon-2026-12-10.json").read_bytes(),
        "fixtures/beacon-2026-12-11.json": (root / "fixtures/beacon-2026-12-11.json").read_bytes(),
        "fixtures/beacon-2026-12-13.json": (root / "fixtures/beacon-2026-12-13.json").read_bytes(),
        "scripts/test-cuda.ps1": (root / "scripts/test-cuda.ps1").read_bytes(),
        "scripts/run-cuda-96.ps1": (root / "scripts/run-cuda-96.ps1").read_bytes(),
        "scripts/merge_cuda96_checkpoints.py": (root / "scripts/merge_cuda96_checkpoints.py").read_bytes(),
        "scripts/audit_cuda96_checkpoint_sample.py": (root / "scripts/audit_cuda96_checkpoint_sample.py").read_bytes(),
        "scripts/rebase_cuda96_checkpoint.py": (root / "scripts/rebase_cuda96_checkpoint.py").read_bytes(),
        "scripts/test_merge_cuda96_checkpoints.py": (root / "scripts/test_merge_cuda96_checkpoints.py").read_bytes(),
        "scripts/test_rebase_cuda96_checkpoint.py": (root / "scripts/test_rebase_cuda96_checkpoint.py").read_bytes(),
        "scripts/benchmark-workstation-cpu.ps1": (root / "scripts/benchmark-workstation-cpu.ps1").read_bytes(),
        "SOURCE.txt": f"Tag: {tag}\nCommit: {commit}\nTarget: {target}\nVariant: {variant}\nSource: https://github.com/jgajek/ecdlp-live/tree/{commit}\n".encode(),
    }
    # Include versioned public notes so links in the walkthrough also work in
    # development archives. Never sweep untracked drafts into a public package.
    files.update(tracked_public_notes(root))
    files.update(tracked_vendor_sources(root))
    prefix = f"ecdlp-participant-{tag}-{target}"
    if variant == "cuda":
        prefix += "-cuda"
    destination = output / (prefix + (".zip" if windows else ".tar.gz"))
    archive(destination, prefix, files, windows)
    print(destination)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("check", "package"):
        command = commands.add_parser(name)
        command.add_argument("--tag", required=True)
        if name == "package":
            command.add_argument("--out", type=Path, default=Path("dist"))
            command.add_argument("--variant", choices=("cpu", "cuda"), default="cpu")
    command = commands.add_parser("checksums")
    command.add_argument("directory", type=Path)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    try:
        if args.command == "check":
            print(check_version(root, args.tag))
        elif args.command == "package":
            package(root, args.tag, args.out, args.variant)
        else:
            checksums(args.directory)
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Release error: {error}\n")


if __name__ == "__main__":
    main()
