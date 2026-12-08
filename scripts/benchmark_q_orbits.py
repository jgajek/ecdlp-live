"""Compare completed q intervals with and without exact Frobenius grid suppression.

Runs native collectors only. Independent audits and equation export happen after
all timed collections. This does not establish full rank or a complete NFS solve.
"""
import argparse
import hashlib
import json
from pathlib import Path
import statistics
import subprocess
import time
from audit_log_system import audit as audit_equations
from audit_q_selection import audit as audit_selection


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def benchmark(args):
    binary = args.binary.resolve(strict=True)
    base = args.factor_base.resolve(strict=True)
    unit = args.unit_maps.resolve(strict=True)
    output = args.out.resolve()
    if output.exists():
        raise ValueError('output already exists; use a fresh directory')
    if not 1 <= args.repeats <= 9:
        raise ValueError('repeats must be in 1..9')
    output.mkdir(parents=True)

    def run(*command):
        start = time.perf_counter_ns()
        result = subprocess.run([str(binary), *map(str, command)], capture_output=True, text=True)
        elapsed = time.perf_counter_ns()-start
        if result.returncode:
            raise ValueError(f'command failed: {command}: {result.stderr}')
        return result, elapsed

    samples = []
    for repeat in range(args.repeats):
        for orbit in ([False, True] if repeat % 2 == 0 else [True, False]):
            mode = 'frobenius' if orbit else 'all-roots'
            batch = output/f'{repeat}-{mode}'
            command = ['sieve', 'collect-batch', '--directory', batch, '--factor-base', base,
                       '--generate-q', '--side', args.side, '--q-min', args.q_min, '--q-max', args.q_max,
                       '--jobs', '4096', '--radius', args.radius, '--b-max', args.b_max,
                       '--large-primes', args.large_primes, '--workers', args.workers,
                       '--seconds', args.seconds, '--rows', '1000000']
            if args.large_primes:
                command += ['--large-prime-bound', args.large_prime_bound, '--cofactor-work', args.cofactor_work,
                            '--norm-cofactor-seeds']
            if orbit:
                command += ['--frobenius-q']
            result, elapsed = run(*command)
            status = json.loads(result.stdout)
            if status['finished_jobs'] != status['planned_jobs'] or status['planned_jobs'] >= 4096:
                raise ValueError('comparison requires a completed interval without reaching the ideal cap')
            (batch/'benchmark-status.json').write_text(json.dumps(status, indent=2)+'\n', encoding='utf-8')
            sample = dict(repeat=repeat, mode=mode, collection_ns=elapsed,
                          planned_jobs=status['planned_jobs'], rows=status['rows'],
                          grid_positions=sum(j['grid_points'] for j in status['jobs']),
                          plan_sha256=status['plan_sha256'])
            samples.append(sample)
            print(json.dumps(sample), flush=True)

    reference = None
    audits = {}
    for sample in samples:
        mode, repeat = sample['mode'], sample['repeat']
        batch = output/f'{repeat}-{mode}'
        equations = output/f'{repeat}-{mode}-equations'
        result, _ = run('sieve', 'build-log-system', '--compact-sources', '--batch', batch,
                        '--unit-maps', unit, '--directory', equations)
        run('sieve', 'verify-log-system', equations)
        raw = (equations/'system.json').read_bytes()
        if reference is None:
            reference = raw
        if raw != reference:
            raise ValueError('the mathematical systems differ; no timing comparison is accepted')
        sample['equations'] = json.loads(result.stdout)
        if repeat == 0:
            audits[mode] = dict(selection=audit_selection(batch, args.q_min, args.q_max, 4096, mode == 'frobenius'),
                                equations=audit_equations(equations))
    medians = {mode: statistics.median(s['collection_ns'] for s in samples if s['mode'] == mode)
               for mode in ['all-roots', 'frobenius']}
    report = dict(schema='ecdlp-participant/benchmark-q-orbits/v1', binary_sha256=sha(binary),
                  factor_base_sha256=sha(base), unit_maps_sha256=sha(unit), samples=samples, audits=audits,
                  median_collection_ns=medians, ratio=medians['all-roots']/medians['frobenius'],
                  equations_byte_identical=True, system_sha256=hashlib.sha256(reference).hexdigest(),
                  parameters={k:v for k,v in vars(args).items() if k not in ['binary','factor_base','unit_maps','out']},
                  scope='Same binary, complete prime interval and grid bounds; norm-v1 cofactor seeds in both modes when large primes are enabled. Exact conjugate grid coverage, not identical raw rows. '
                        'Times include CLI setup, collection, verification and durable journal/status writes; equation export and independent audits excluded. '
                        'Warm caches, affinity not pinned, OS activity uncontrolled. No external-reference, rank or complete-NFS performance claim.')
    (output/'result.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
    print(json.dumps(dict(median_collection_ns=medians, ratio=report['ratio'], equations_byte_identical=True)), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ['binary','factor-base','unit-maps','out']:
        parser.add_argument('--'+name, required=True, type=Path)
    parser.add_argument('--q-min', type=int, required=True)
    parser.add_argument('--q-max', type=int, required=True)
    parser.add_argument('--side', choices=['quartic','quadratic'], default='quadratic')
    parser.add_argument('--radius', type=int, default=256)
    parser.add_argument('--b-max', type=int, default=256)
    parser.add_argument('--large-primes', type=int, choices=[0,1,2,3], default=2)
    parser.add_argument('--large-prime-bound', type=int, default=1000000)
    parser.add_argument('--cofactor-work', type=int, default=20000)
    parser.add_argument('--workers', type=int, default=4)
    parser.add_argument('--seconds', type=int, default=120)
    parser.add_argument('--repeats', type=int, default=3)
    try:
        benchmark(parser.parse_args())
    except (ValueError, OSError, KeyError) as error:
        parser.exit(1, f'Comparison failed: {error}\n')


if __name__ == '__main__':
    main()
