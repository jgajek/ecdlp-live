"""Audit paired, complete SS-128 CPU solves from archived signed beacons."""

import hashlib
import json
import sys
from pathlib import Path

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parent.parent
EVIDENCE = ROOT / 'docs/benchmarks/ss128-batch-smoothness-2026-12-15'
MANIFEST = EVIDENCE / 'audited-results.json'
FRESH = ROOT / 'docs/benchmarks/ss128-fresh-target-2026-12-15'
REFERENCE = {
    'dec13': (34772212, 3367),
    'dec14': (34801012, 3314),
    'dec15': (34829812, 3357),
}
BASELINE_BINARY = '3af37e143534d69a21a19f5f315c07ade72dae72e722f0a3b3a88a72c7bc02be'
BATCH_BINARY = '31d4a407a9e73fe99fd4d206f71ef226149ec98df2f448d2ca936327498b8e77'
FIELD_LOGS = '59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283'


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))


def create_manifest():
    paired = load(EVIDENCE / 'dec13/results.json')
    dec14 = load(EVIDENCE / 'dec14/baseline-results.json')
    batch14 = load(EVIDENCE / 'dec14/batch-results.json')
    batch15 = load(EVIDENCE / 'dec15/batch-results.json')
    fresh = load(FRESH / 'audited-results.json')['results'][0]
    source = {
        'dec13': {'baseline': paired[0], 'batch': paired[1]},
        'dec14': {'baseline': dec14[0], 'batch': batch14},
        'dec15': {'baseline': {
            'WallMs': fresh['wall_ms'], 'ComputeMs': fresh['post_preload_compute_ms'],
            'Trials': fresh['smooth_lift_trials'],
        }, 'batch': batch15},
    }
    rows = []
    for day, variants in source.items():
        row = {'date_utc': '2026-12-' + day[3:], 'round': REFERENCE[day][0],
               'accepted_proof_id': REFERENCE[day][1], 'variants': {}}
        for variant, metrics in variants.items():
            prefix = (FRESH / 't16' if day == 'dec15' and variant == 'baseline'
                      else EVIDENCE / day / variant)
            proof = (prefix / 'ss-128-34829812-jgajek.json' if day == 'dec15' and variant == 'baseline'
                     else prefix / 'proof.json')
            files = {'proof': proof, 'stdout': prefix / 'stdout.log',
                     'stderr': prefix / 'stderr.log', 'shift_progress': prefix / 'shift-progress.json'}
            row['variants'][variant] = {
                'binary_sha256': BASELINE_BINARY if variant == 'baseline' else BATCH_BINARY,
                'wall_ms': metrics['WallMs'], 'post_preload_compute_ms': metrics['ComputeMs'],
                'smooth_lift_trials': metrics['Trials'],
                'files': {kind: {'path': str(path.relative_to(ROOT)).replace('\\', '/'), 'sha256': sha(path)}
                          for kind, path in files.items()},
            }
        rows.append(row)
    extras = sorted(p for p in EVIDENCE.rglob('*') if p.is_file() and p != MANIFEST
                    and all(p != ROOT / file['path'] for row in rows for variant in row['variants'].values()
                            for file in variant['files'].values()))
    return {
        'schema': 'ecdlp-participant/ss128-batched-smoothness-solves/v1',
        'machine': 'Windows 11 x64; Intel Core i9-14900K; RTX 4090 running BN-96 CUDA concurrently',
        'threads': 16, 'certified_field_logs_sha256': FIELD_LOGS,
        'timer': 'fresh child process, including certified-log replay and signed solve; earlier log construction excluded',
        'submitted': False, 'runs': rows,
        'support_files_sha256': {str(p.relative_to(EVIDENCE)).replace('\\', '/'): sha(p) for p in extras},
    }


def verify(report):
    assert report['schema'] == 'ecdlp-participant/ss128-batched-smoothness-solves/v1'
    assert report['threads'] == 16 and report['certified_field_logs_sha256'] == FIELD_LOGS
    assert report['submitted'] is False and len(report['runs']) == 3
    for day, row in zip(REFERENCE, report['runs']):
        assert (row['date_utc'], row['round'], row['accepted_proof_id']) == (
            '2026-12-' + day[3:], *REFERENCE[day])
        assert set(row['variants']) == {'baseline', 'batch'}
        proofs = []
        progress_keys = []
        for variant, result in row['variants'].items():
            assert result['binary_sha256'] == (BASELINE_BINARY if variant == 'baseline' else BATCH_BINARY)
            assert result['wall_ms'] > result['post_preload_compute_ms'] > 0
            assert result['smooth_lift_trials'][0] == 0 and result['smooth_lift_trials'][1] > 0
            paths = {}
            for kind, file in result['files'].items():
                path = (ROOT / file['path']).resolve()
                assert path.is_relative_to(ROOT) and sha(path) == file['sha256']
                paths[kind] = path
            assert set(paths) == {'proof', 'stdout', 'stderr', 'shift_progress'}
            proof = load(paths['proof'])
            audit(proof)
            assert (proof['curve_id'], proof['handle'], proof['beacon']['round'], proof['threads'], proof['compute_ms']) == (
                'ss-128', 'jgajek', row['round'], 16, result['post_preload_compute_ms'])
            telemetry = [json.loads(line.removeprefix('Curve-log search: '))
                         for line in paths['stderr'].read_text(encoding='utf-8').splitlines()
                         if line.startswith('Curve-log search: ')]
            assert len(telemetry) == 1 and telemetry[0]['field_logs_sha256'] == FIELD_LOGS
            assert telemetry[0]['trials'] == result['smooth_lift_trials']
            progress = load(paths['shift_progress'])
            assert progress['schema'] == 'ecdlp-participant/field-shift-progress/v2'
            assert progress['workers'] == 16 and sum(progress['completed']) > 0
            progress_keys.append(progress['key'])
            proofs.append(proof)
        assert progress_keys[0] == progress_keys[1]
        assert proofs[0]['public_key_compressed'] == proofs[1]['public_key_compressed']
        assert proofs[0]['signature_hex'] == proofs[1]['signature_hex']
        if day == 'dec13':
            raw = load(EVIDENCE / 'dec13/results.json')
            sources = {'baseline': raw[0], 'batch': raw[1]}
        elif day == 'dec14':
            raw = load(EVIDENCE / 'dec14/baseline-results.json')
            assert raw[1]['Variant'] == 'ternary'
            sources = {'baseline': raw[0], 'batch': load(EVIDENCE / 'dec14/batch-results.json')}
        else:
            sources = {'batch': load(EVIDENCE / 'dec15/batch-results.json')}
        for variant, source in sources.items():
            result = row['variants'][variant]
            assert (source['WallMs'], source['ComputeMs'], source['Trials']) == (
                result['wall_ms'], result['post_preload_compute_ms'], result['smooth_lift_trials'])
            assert source['ProofSha256'].lower() == result['files']['proof']['sha256']
            if 'BinarySha256' in source:
                assert source['BinarySha256'].lower() == result['binary_sha256']
        accepted_path = ROOT / f'docs/benchmarks/ss128-nfs-2026-12-{day[3:]}/proof.json'
        accepted = load(accepted_path)
        assert accepted['public_key_compressed'] == proofs[0]['public_key_compressed']
        assert accepted['signature_hex'] == proofs[0]['signature_hex']
    assert set(report['support_files_sha256']) == {
        'dec13/results.json', 'dec13/run.ps1',
        'dec14/baseline-results.json', 'dec14/batch-results.json', 'dec14/run-batch.ps1',
        'dec15/batch-results.json', 'dec15/run-batch.ps1',
    }
    for name, digest in report['support_files_sha256'].items():
        path = (EVIDENCE / name).resolve()
        assert path.is_relative_to(EVIDENCE) and sha(path) == digest
    return report


if __name__ == '__main__':
    if sys.argv[1:] == ['--write']:
        MANIFEST.write_bytes((json.dumps(create_manifest(), indent=2) + '\n').encode('utf-8'))
    verify(load(MANIFEST))
    print('Three signed SS-128 baseline/batch pairs independently audited.')
