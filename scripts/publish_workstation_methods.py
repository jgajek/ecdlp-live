"""Independently audit and publish complete RTX-workstation CPU method solves."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess

from audit_ecdsa import audit


CURVE_THREADS = {'ecdlp-36': 4, 'ecdlp-52': 16, 'ecdlp-64': 12,
                 'ss-36': 4, 'ss-52': 12}
METHODS = ('native', 'crandall', 'mov')
ENGINE_MARKER = {'native': '+native-montgomery-rho-v1',
                 'crandall': '+native-crandall-rho-v1',
                 'mov': '+native-mov-fp2-v1'}
DATES = ('2026-12-09', '2026-12-10', '2026-12-11')
RELEASE_SHA256 = 'fb5ecf4495ea6f6812cad0be8aa98e488ad49dc73160337bdab1965ca2718477'


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def expected_cases():
    return {(date, curve, method)
            for date in DATES for curve in CURVE_THREADS
            for method in METHODS if method != 'mov' or curve.startswith('ss-')}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--input', type=Path, required=True)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--fixtures', type=Path, default=Path('fixtures'))
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    if args.out.exists():
        raise ValueError('choose a fresh output directory')
    if sha256(args.binary) != RELEASE_SHA256:
        raise ValueError('wrong published v0.7.9 executable')
    report = json.loads((args.input / 'results.json').read_text(encoding='utf-8-sig'))
    if (report.get('schema') != 'ecdlp-participant/workstation-method-solves/v1'
            or report.get('binary_sha256') != RELEASE_SHA256 or report.get('complete') is not True):
        raise ValueError('incomplete or wrong benchmark report')
    beacons = {d: json.loads((args.fixtures / f'beacon-{d}.json').read_text(encoding='utf-8-sig')) for d in DATES}
    seen = set()
    published = []
    for row in report['runs']:
        date, curve, method = row['date'], row['curve'], row['backend']
        key = (date, curve, method)
        if key not in expected_cases() or key in seen:
            raise ValueError(f'unexpected or duplicate case: {key}')
        seen.add(key)
        if (row['status'] != 'verified-native' or row['threads'] != CURVE_THREADS[curve]
                or row['round'] != beacons[date]['round']
                or not 0 < row['solve_wall_seconds'] < 3600):
            raise ValueError(f'invalid complete solve: {key}')
        path = args.input / row['proof']
        if sha256(path) != row['proof_sha256']:
            raise ValueError(f'proof hash mismatch: {key}')
        proof = json.loads(path.read_text(encoding='utf-8-sig'))
        if (proof.get('schema') != 'ecdlp-participant/proof/v1'
                or proof.get('curve_id') != curve or proof.get('handle') != 'METHOD_BENCH'
                or proof.get('threads') != CURVE_THREADS[curve]
                or proof.get('beacon') != beacons[date]
                or proof.get('message') != f'ecdlp.live|v1|{curve}|{beacons[date]["round"]}|METHOD_BENCH'):
            raise ValueError(f'proof identity mismatch: {key}')
        revision = proof.get('engine_revision', '')
        if ENGINE_MARKER[method] not in revision:
            raise ValueError(f'wrong engine in proof: {key}: {revision}')
        audit(proof)
        subprocess.run([str(args.binary), 'verify', str(path)], check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        name = f'{date}-{curve}-{method}.json'
        published.append({**{k: row[k] for k in ('date', 'round', 'curve', 'backend', 'threads',
                                                 'solve_wall_seconds', 'proof_sha256')},
                          'proof': f'proofs/{name}', 'engine_revision': revision})
    if seen != expected_cases():
        raise ValueError(f'missing cases: {sorted(expected_cases() - seen)}')
    args.out.mkdir(parents=True)
    (args.out / 'proofs').mkdir()
    for row in published:
        source = args.input / f'cases/{row["date"]}-{row["curve"]}-{row["backend"]}-t{row["threads"]}/proof.json'
        shutil.copyfile(source, args.out / row['proof'])
    output = {'schema': 'ecdlp-participant/workstation-method-solves/v1',
              'hardware': 'Windows 11 x64; Intel Core i9-14900K; RTX 4090 present but unused',
              'binary_version': 'ecdlp 0.7.9', 'binary_sha256': RELEASE_SHA256,
              'conditions': report['conditions'], 'dates': list(DATES),
              'verification': 'Published v0.7.9 native verifier and independent Python curve/subgroup/ECDSA audit passed for every proof.',
              'runs': published}
    (args.out / 'results.json').write_text(json.dumps(output, indent=2) + '\n', encoding='utf-8')
    print(f'Published {len(published)} independently verified complete daily solves to {args.out}')


if __name__ == '__main__':
    main()
