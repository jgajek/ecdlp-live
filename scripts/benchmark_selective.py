"""Compare collector binaries on an identical grid, then audit every saved row.

Uses fresh directories, alternating order, and independent Python mathematics.
This measures one collection workload, not end-to-end NFS or external records.
"""
import argparse
import hashlib
import json
from pathlib import Path
import platform
import statistics
import subprocess
import time

from audit_relations import frames


def positive(text):
    value = int(text)
    if value < 1:
        raise argparse.ArgumentTypeError("must be positive")
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--before', type=Path, required=True)
    parser.add_argument('--after', type=Path, required=True)
    parser.add_argument('--factor-base', type=Path, required=True)
    parser.add_argument('--side', choices=['quartic', 'quadratic'], required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--radius', type=positive, default=4096)
    parser.add_argument('--b-max', type=positive, default=4096)
    parser.add_argument('--repetitions', type=positive, default=3)
    parser.add_argument('--seconds', type=positive, default=120)
    args = parser.parse_args()
    binaries = dict(before=args.before.resolve(), after=args.after.resolve())
    hashes = {label: hashlib.sha256(path.read_bytes()).hexdigest() for label, path in binaries.items()}
    base = args.factor_base.resolve()
    base_hash = hashlib.sha256(base.read_bytes()).hexdigest()
    # Refuse a previous result directory rather than resuming timed runs.
    args.out.mkdir(parents=True, exist_ok=False)
    runs = []
    for trial in range(args.repetitions):
        for label in (['before', 'after'] if trial % 2 == 0 else ['after', 'before']):
            directory = args.out / f'{trial}-{label}'
            command = [str(binaries[label]), 'sieve', 'collect-relations',
                       '--directory', str(directory), '--factor-base', str(base),
                       '--radius', str(args.radius), '--b-max', str(args.b_max),
                       '--large-primes', '0', '--sieve-first', args.side,
                       '--rows', '1000000', '--seconds', str(args.seconds),
                       '--max-bytes', '67108864']
            start = time.perf_counter()
            result = subprocess.run(command, text=True, capture_output=True,
                                    timeout=args.seconds + 300)
            elapsed = time.perf_counter() - start
            if result.returncode:
                raise ValueError(f'{label}: collector exited {result.returncode}: {result.stderr}')
            status = json.loads(result.stdout)
            if not status['grid_finished']:
                raise ValueError(f'{label}: grid did not finish; cannot compare partial runs')
            telemetry = json.loads(next(line.split(': ', 1)[1] for line in result.stderr.splitlines()
                                        if line.startswith('Selective-side collection: ')))
            run = dict(trial=trial, strategy=label, wall_seconds=elapsed, status=status,
                       directory=str(directory), telemetry=telemetry)
            runs.append(run)
            print(json.dumps(run), flush=True)
    # Audits run after all timing to avoid competing with measured collection.
    manifests = set()
    digests = set()
    for run in runs:
        directory = Path(run['directory'])
        manifests.add((directory / 'manifest.json').read_bytes())
        digest = hashlib.sha256()
        rows = 0
        cursor = 0
        for frame in frames(directory):
            cursor = frame['to']
            for row in frame['rows']:
                digest.update(json.dumps(row, sort_keys=True, separators=(',', ':')).encode() + b'\n')
                rows += 1
        if cursor != run['status']['grid_points'] or rows != run['status']['rows']:
            raise ValueError('independent journal count/cursor mismatch')
        run.update(rows_sha256=digest.hexdigest(), independently_audited_rows=rows)
        digests.add(digest.digest())
    if len(manifests) != 1 or len(digests) != 1:
        raise ValueError('collector manifests or independently verified rows differ')
    medians = {label: statistics.median(r['wall_seconds'] for r in runs if r['strategy'] == label)
               for label in binaries}
    report = dict(schema='ecdlp-participant/collector-comparison/v1',
                  host=platform.platform(), binary_sha256=hashes, factor_base_sha256=base_hash,
                  side=args.side, radius=args.radius, b_max=args.b_max,
                  repetitions=args.repetitions, medians_seconds=medians,
                  after_wall_reduction_fraction=1-medians['after']/medians['before'],
                  identical_verified_rows=True,
                  scope='fixed fully-smooth collection grid; no complete NFS or external-reference claim',
                  runs=runs)
    (args.out / 'comparison.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
    print(json.dumps({k: v for k, v in report.items() if k != 'runs'}, indent=2))


if __name__ == '__main__':
    main()
