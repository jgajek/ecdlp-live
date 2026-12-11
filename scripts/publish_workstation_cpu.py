"""Audit and publish the RTX workstation's complete CPU thread sweep.

Inputs are scratch directories collected by fresh `ecdlp solve` processes. Only
original signed daily targets with a complete proof enter the published record.
"""

import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import statistics
import subprocess

from audit_ecdsa import audit


DATES = ('2026-12-09', '2026-12-10', '2026-12-11')
THREADS = {
    'ecdlp-36': (1, 4, 8, 12, 16, 24, 32),
    'ecdlp-52': (1, 4, 8, 12, 16, 24, 32),
    'ss-36': (1, 4, 8, 12, 16, 24, 32),
    'ss-52': (1, 4, 8, 12, 16, 24, 32),
    'ecdlp-64': (8, 12, 16, 24, 32),
}
CASE_NAME = re.compile(r'^(\d{4}-\d{2}-\d{2})-(?:(ecdlp-\d+|ss-\d+)-)?t(\d+)$')


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--roots', type=Path, nargs='+', required=True)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--expected-binary-sha256', required=True)
    parser.add_argument('--fixtures', type=Path, default=Path('fixtures'))
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    if args.out.exists():
        raise ValueError('choose a fresh output directory')
    binary = args.binary.resolve(strict=True)
    binary_hash = sha256(binary)
    if binary_hash != args.expected_binary_sha256:
        raise ValueError(f'wrong executable: {binary_hash}')
    version = subprocess.check_output([str(binary), '--version'], text=True).strip()
    source_record = (binary.parent / 'SOURCE.txt').read_text(encoding='utf-8-sig')
    beacons = {date: json.loads((args.fixtures / f'beacon-{date}.json').read_text(encoding='utf-8-sig'))
               for date in DATES}
    expected = {(date, curve, threads) for date in DATES
                for curve, choices in THREADS.items() for threads in choices}
    cases = {}
    for root in args.roots:
        for directory in root.resolve(strict=True).iterdir():
            if not directory.is_dir():
                raise ValueError(f'unexpected scratch entry: {directory}')
            match = CASE_NAME.fullmatch(directory.name)
            if not match:
                raise ValueError(f'unexpected case name: {directory}')
            date, named_curve, thread_text = match.groups()
            threads = int(thread_text)
            proof_path = directory / 'proof.json'
            proof = json.loads(proof_path.read_text(encoding='utf-8-sig'))
            curve = named_curve or proof.get('curve_id')
            key = (date, curve, threads)
            if key not in expected or key in cases:
                raise ValueError(f'unexpected or duplicate case: {key}')
            handle = 'WS_TUNE_64' if curve == 'ecdlp-64' else 'WS_TUNE_SMALL'
            if (proof.get('schema') != 'ecdlp-participant/proof/v1'
                    or proof.get('curve_id') != curve or proof.get('handle') != handle
                    or proof.get('threads') != threads or proof.get('beacon') != beacons[date]
                    or proof.get('message') != f'ecdlp.live|v1|{curve}|{beacons[date]["round"]}|{handle}'
                    or not isinstance(proof.get('compute_ms'), int)
                    or not isinstance(proof.get('total_ops'), int)):
                raise ValueError(f'proof identity mismatch: {key}')
            seconds = float((directory / 'wall-seconds.txt').read_text(encoding='utf-8-sig').strip())
            if not 0 < seconds < 3600:
                raise ValueError(f'invalid complete wall time: {key}: {seconds}')
            audit(proof)
            subprocess.run([str(binary), 'verify', str(proof_path)], check=True,
                           stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
            cases[key] = (seconds, proof_path, proof)
    if cases.keys() != expected:
        raise ValueError(f'incomplete thread sweep: missing {sorted(expected - cases.keys())}')

    args.out.mkdir(parents=True)
    (args.out / 'SOURCE.txt').write_text(source_record, encoding='utf-8')
    (args.out / 'proofs').mkdir()
    rows = []
    for (date, curve, threads), (seconds, proof_path, proof) in sorted(cases.items()):
        name = f'{date}-{curve}-t{threads}.json'
        shutil.copyfile(proof_path, args.out / 'proofs' / name)
        rows.append(dict(date=date, round=beacons[date]['round'], curve=curve, threads=threads,
                         solve_wall_seconds=seconds, compute_ms=proof['compute_ms'],
                         total_ops=proof['total_ops'], proof=f'proofs/{name}',
                         proof_sha256=sha256(proof_path)))
    medians = [dict(curve=curve, threads=threads, verified_solves=len(values),
                    median_wall_seconds=statistics.median(values),
                    min_wall_seconds=min(values), max_wall_seconds=max(values))
               for curve, choices in THREADS.items() for threads in choices
               if (values := [cases[(date, curve, threads)][0] for date in DATES])]
    report = dict(schema='ecdlp-participant/workstation-cpu-actual-solves/v1',
                  hardware='Windows 11 x64; Intel Core i9-14900K; 32 logical CPUs; NVIDIA RTX 4090 present but unused for these CPU solves',
                  binary_version=version, binary_sha256=binary_hash,
                  source_record='SOURCE.txt', dates=list(DATES),
                  conditions='Fresh client process for each signed daily target; auto CPU backend; serial runs; process wall time includes launch through proof output. Background load, cache, power and thermals uncontrolled. No submissions.',
                  verification='Independent Python curve/subgroup/ECDSA audit and native verifier passed for every proof.',
                  runs=rows, medians=medians)
    (args.out / 'results.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
    print(f'Published {len(rows)} independently verified original daily solves to {args.out}')


if __name__ == '__main__':
    main()
