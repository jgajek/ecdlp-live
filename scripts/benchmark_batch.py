"""Compare sequential CLI collection with native one-/multi-worker special-q batches.

All timed methods must finish the same grids and produce identical rows. Audits
run afterwards. This measures this client's implementations on one machine,
including process startup, setup, collection and durable writes; not full NFS.
"""
import argparse
import hashlib
import json
from pathlib import Path
import statistics
import subprocess
import time
from audit_relations import audit, frames


def run(args):
    binary = args.binary.resolve(strict=True)
    base = args.factor_base.resolve(strict=True)
    catalog = args.q_factor_base.resolve(strict=True)
    if args.directory.exists():
        raise ValueError('output directory already exists; refusing overwrite')
    if not (1 <= args.jobs <= 64 and 1 <= args.repeats <= 15 and 1 <= args.workers <= 64):
        raise ValueError('jobs/workers must be 1..64; repeats 1..15')
    binary_hash = hashlib.sha256(binary.read_bytes()).hexdigest()
    base_hash = hashlib.sha256(base.read_bytes()).hexdigest()
    catalog_bytes = catalog.read_bytes()
    catalog_hash = hashlib.sha256(catalog_bytes).hexdigest()
    roots = json.loads(catalog_bytes)
    side = int(args.side == 'quadratic')
    ideals = [(entry['prime'], root) for entry in roots['sides'][side]['ordinary']
              if args.q_min <= entry['prime'] <= args.q_max for root in entry['roots']][:args.jobs]
    if len(ideals) != args.jobs:
        raise ValueError('requested job count exceeds the supplied interval')
    args.directory.mkdir(parents=True)
    common = ['--radius', str(args.radius), '--b-max', str(args.b_max), '--large-primes', '2',
              '--large-prime-bound', '1000000000000', '--cofactor-work', str(args.cofactor_work),
              '--seconds', '60', '--rows', '1000000']
    samples, directories = [], []
    # Warm the executable/loader and input file caches outside the timed samples.
    version = subprocess.run([str(binary), '--version'], check=True, capture_output=True, text=True).stdout.strip()

    def command(*parts):
        result = subprocess.run([str(binary), *map(str, parts)], capture_output=True, text=True, check=True)
        return json.loads(result.stdout)

    for repeat in range(args.repeats):
        order = ['standalone', 'batch1', 'batch_parallel']
        if repeat % 2:
            order.reverse()
        for method in order:
            folder = args.directory/f'{repeat}-{method}'
            folder.mkdir()
            start = time.perf_counter_ns()
            if method == 'standalone':
                states = []
                for index, (q, root) in enumerate(ideals):
                    states.append(command('sieve', 'collect-relations', '--directory', folder/f'{index:06}',
                        '--factor-base', base, '--special-q-side', args.side, '--special-q', q,
                        '--special-q-root', root, '--sieve-first', args.side, *common))
            else:
                status = command('sieve', 'collect-batch', '--directory', folder, '--factor-base', base,
                    '--q-factor-base', catalog, '--side', args.side, '--q-min', args.q_min,
                    '--q-max', args.q_max, '--jobs', args.jobs, '--workers',
                    1 if method == 'batch1' else args.workers, *common)
                states = status['jobs']
            elapsed = time.perf_counter_ns()-start
            if len(states) != args.jobs or not all(s and s['grid_finished'] for s in states):
                raise ValueError('unfinished grids cannot support a matched comparison')
            if [(s['special_q']['prime'], s['special_q']['root']) for s in states] != ideals:
                raise ValueError('methods selected different ideals')
            sample = dict(repeat=repeat, method=method, elapsed_ns=elapsed, rows=sum(s['rows'] for s in states))
            samples.append(sample)
            directories.append((method, folder))
            print(json.dumps(sample), flush=True)

    # Compare actual decoded rows, not just hashes. Independently audit one full
    # representative of each ideal after proving all timed outputs identical.
    reference = None
    row_hashes = None
    for method, folder in directories:
        children = [folder/(f'{i:06}' if method == 'standalone' else f'jobs/{i:06}') for i in range(args.jobs)]
        rows = [[r for frame in frames(child) for r in frame['rows']] for child in children]
        if reference is None:
            reference = rows
            for child in children:
                audit(child)
            row_hashes = [hashlib.sha256(json.dumps(r, sort_keys=True, separators=(',', ':')).encode()).hexdigest() for r in rows]
        elif reference != rows:
            raise ValueError('matched jobs produced different mathematical rows')
    medians = {method: statistics.median(s['elapsed_ns'] for s in samples if s['method'] == method)
               for method in ['standalone', 'batch1', 'batch_parallel']}
    for path, expected in [(binary,binary_hash),(base,base_hash),(catalog,catalog_hash)]:
        if hashlib.sha256(path.read_bytes()).hexdigest() != expected:
            raise ValueError('binary or collection input changed during the benchmark')
    report = dict(schema='ecdlp-participant/benchmark-special-q-batch/v1',
        binary_sha256=binary_hash, version=version,
        factor_base_sha256=base_hash, q_catalog_sha256=catalog_hash,
        side=args.side, ideals=ideals, radius=args.radius, b_max=args.b_max, cofactor_work=args.cofactor_work,
        workers=args.workers, samples=samples, median_ns=medians, independent_representative_audits=args.jobs,
        all_decoded_rows_equal=True, rows_sha256=row_hashes,
        scope='Fresh CLI processes/directories; warm OS caches; full setup, collection and durable writes included. '
              'Native plan/root-catalog validation included for batch methods. Independent audits outside timing. '
              'No complete NFS, cross-host, GPU or external solver throughput claim.')
    (args.directory/'benchmark.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--factor-base', type=Path, required=True)
    parser.add_argument('--q-factor-base', type=Path, required=True)
    parser.add_argument('--directory', type=Path, required=True)
    parser.add_argument('--side', choices=['quartic', 'quadratic'], default='quadratic')
    parser.add_argument('--q-min', type=int, default=100001)
    parser.add_argument('--q-max', type=int, default=200000)
    parser.add_argument('--jobs', type=int, default=8)
    parser.add_argument('--workers', type=int, default=4)
    parser.add_argument('--repeats', type=int, default=3)
    parser.add_argument('--radius', type=int, default=64)
    parser.add_argument('--b-max', type=int, default=64)
    parser.add_argument('--cofactor-work', type=int, default=20000)
    run(parser.parse_args())
