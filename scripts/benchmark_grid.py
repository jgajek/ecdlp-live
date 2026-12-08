"""Compare one and several native CPU workers on the same saved grid partition.

Every timed run must finish every band and produce identical decoded rows.
Independent audits follow timing. Includes setup and durable writes; not a
complete NFS benchmark or a comparison with another solver implementation.
"""
import argparse
import hashlib
import json
from pathlib import Path
import statistics
import subprocess
import time

from audit_grid_batch import audit
from audit_relations import VerifiedFactorBase


def run(args):
    binary = args.binary.resolve(strict=True)
    base = args.factor_base.resolve(strict=True)
    binary_hash = hashlib.sha256(binary.read_bytes()).hexdigest()
    base_bytes = base.read_bytes()
    base_hash = hashlib.sha256(base_bytes).hexdigest()
    if args.out.exists():
        raise ValueError('output directory exists; refusing to overwrite or resume timed samples')
    if not (1 <= args.jobs <= 4096 and 1 <= args.workers <= 64 and 1 <= args.repeats <= 15):
        raise ValueError('jobs must be 1..4096, workers 1..64, repeats 1..15')
    if not (1 <= args.b_min <= args.b_max <= 1000000 and 1 <= args.radius <= 1000000):
        raise ValueError('invalid physical grid bounds')
    if not (0 <= args.large_primes <= 3):
        raise ValueError('large-primes must be 0..3')
    args.out.mkdir(parents=True)
    common = ['sieve', 'collect-batch', '--grid', '--factor-base', str(base),
              '--radius', str(args.radius), '--b-min', str(args.b_min), '--b-max', str(args.b_max),
              '--jobs', str(args.jobs), '--large-primes', str(args.large_primes),
              '--rows', '1000000', '--seconds', str(args.seconds)]
    for option, value in [('--large-prime-bound', args.large_prime_bound), ('--cofactor-work', args.cofactor_work)]:
        if value is not None:
            common += [option, str(value)]
    if args.quadratic_exceptions:
        common += ['--quadratic-exceptions']
    if args.quadratic_root:
        common += ['--quadratic-root']
    version = subprocess.run([str(binary), '--version'], text=True, capture_output=True, check=True).stdout.strip()
    samples, directories, identity = [], [], None
    for repeat in range(args.repeats):
        order = ['one', 'parallel'] if repeat % 2 == 0 else ['parallel', 'one']
        for method in order:
            directory = args.out/f'{repeat}-{method}'
            command = [str(binary), *common, '--directory', str(directory), '--workers',
                       str(1 if method == 'one' else args.workers)]
            start = time.perf_counter_ns()
            result = subprocess.run(command, text=True, capture_output=True)
            elapsed = time.perf_counter_ns()-start
            if result.returncode:
                raise ValueError(result.stderr)
            status = json.loads(result.stdout)
            if status['errors'] or status['finished_jobs'] != status['planned_jobs']:
                raise ValueError('unfinished grids cannot support a matched comparison; retained journals can be inspected')
            if identity is None:
                identity = status['plan_sha256']
            if identity != status['plan_sha256']:
                raise ValueError('timed methods used different grid plans')
            sample = dict(repeat=repeat, method=method, elapsed_ns=elapsed, rows=status['rows'], jobs=status['planned_jobs'])
            samples.append(sample)
            directories.append(directory)
            (args.out/'samples.json').write_text(json.dumps(samples, indent=2)+'\n', encoding='utf-8')
            print(json.dumps(sample), flush=True)
    proof = VerifiedFactorBase(json.loads(base_bytes))
    reference, checks = None, []
    for directory in directories:
        collected = {}
        checked = audit(directory, lambda index, row: collected.setdefault(index, []).append(row), proof)
        if checked['plan_sha256'] != identity or checked['finished_children'] != checked['bands']:
            raise ValueError('independent partition/identity verification failed')
        decoded = [collected.get(i, []) for i in range(checked['bands'])]
        if reference is None:
            reference = decoded
        if decoded != reference:
            raise ValueError('matched bands produced different mathematical rows')
        checks.append(dict(directory=str(directory), verified_rows=checked['independently_verified_rows'],
                           grid_points=checked['planned_grid_points'], bands=checked['bands']))
    medians = {method: statistics.median(s['elapsed_ns'] for s in samples if s['method'] == method)
               for method in ['one', 'parallel']}
    if hashlib.sha256(binary.read_bytes()).hexdigest() != binary_hash or base.read_bytes() != base_bytes:
        raise ValueError('benchmark executable or factor base changed during the run')
    report = dict(schema='ecdlp-participant/benchmark-grid/v1', version=version,
                  binary_sha256=binary_hash, factor_base_sha256=base_hash,
                  plan_sha256=identity, samples=samples, median_ns=medians,
                  parallel_workers=args.workers, independent_checks=checks, decoded_rows_equal=True,
                  scope='One exact grid partition, fresh directories, alternating order, independent audits after timing; process/setup/search/durable-write costs included. Caches and affinity are not controlled. No complete-NFS or external-solver speedup claim.')
    (args.out/'report.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
    print(json.dumps(report, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', required=True, type=Path)
    parser.add_argument('--factor-base', required=True, type=Path)
    parser.add_argument('--out', required=True, type=Path)
    parser.add_argument('--radius', type=int, default=2048)
    parser.add_argument('--b-min', type=int, default=1)
    parser.add_argument('--b-max', type=int, default=2048)
    parser.add_argument('--jobs', type=int, default=8)
    parser.add_argument('--workers', type=int, default=8)
    parser.add_argument('--repeats', type=int, default=3)
    parser.add_argument('--seconds', type=int, default=600)
    parser.add_argument('--large-primes', type=int, default=0)
    parser.add_argument('--large-prime-bound', type=int)
    parser.add_argument('--cofactor-work', type=int)
    parser.add_argument('--quadratic-exceptions', action='store_true')
    parser.add_argument('--quadratic-root', action='store_true')
    args = parser.parse_args()
    try:
        run(args)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        parser.exit(1, f'Grid benchmark failed: {error}\n')


if __name__ == '__main__':
    main()
