"""Publish only complete, independently audited CUDA daily-curve solves."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess

from audit_ecdsa import audit


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--reports', type=Path, nargs='+', required=True)
    parser.add_argument('--cuda-binary', type=Path, required=True)
    parser.add_argument('--verifier', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()

    if args.out.exists():
        raise ValueError('choose a fresh output directory')
    cuda_binary = args.cuda_binary.resolve(strict=True)
    verifier = args.verifier.resolve(strict=True)
    reports = []
    for source in args.reports:
        path = source.resolve(strict=True)
        report = json.loads(path.read_text(encoding='utf-8-sig'))
        if (report.get('schema') != 'ecdlp-participant/gpu-actual-curve-solves/v1'
                or not report.get('complete') or not report.get('all_curves_solved')):
            raise ValueError(f'incomplete CUDA report: {path}')
        if report.get('binary_sha256') != sha256(cuda_binary):
            raise ValueError(f'CUDA binary hash mismatch: {path}')
        if report.get('binary_version') != subprocess.check_output(
                [str(cuda_binary), '--version'], text=True).strip():
            raise ValueError(f'CUDA binary version mismatch: {path}')
        reports.append((path, report))

    identity = ('date', 'beacon', 'beacon_sha256', 'binary_version',
                'binary_sha256', 'device', 'gpu_threads', 'handle')
    baseline = reports[0][1]
    if any(any(report[key] != baseline[key] for key in identity)
           for _, report in reports[1:]):
        raise ValueError('CUDA reports have different target, client or GPU settings')
    source_record = (cuda_binary.parent / 'SOURCE.txt').read_text(encoding='utf-8')
    if any((path.parent / 'SOURCE.txt').read_text(encoding='utf-8-sig')
           != source_record for path, _ in reports):
        raise ValueError('CUDA source records differ')

    checked = []
    curves = set()
    for path, report in reports:
        root = path.parent
        if (not report['runs'] or len(report['runs']) != len(report['curves'])
                or {item['curve'] for item in report['runs']} != set(report['curves'])):
            raise ValueError(f'CUDA report coverage mismatch: {path}')
        for item in report['runs']:
            curve = item['curve']
            if curve in curves or item.get('status') != 'verified-native':
                raise ValueError(f'duplicate or incomplete curve: {curve}')
            curves.add(curve)
            proof_relative = Path(item['proof'])
            proof_path = (root / proof_relative).resolve(strict=True)
            if (proof_relative.is_absolute() or '..' in proof_relative.parts
                    or not proof_path.is_relative_to(root)
                    or sha256(proof_path) != item['proof_sha256']):
                raise ValueError(f'unsafe or changed proof: {curve}')
            proof = json.loads(proof_path.read_text(encoding='utf-8-sig'))
            if (proof['curve_id'] != curve or proof['handle'] != report['handle']
                    or proof['beacon'] != report['beacon']
                    or proof['threads'] != report['gpu_threads']
                    or '+cuda-mont96-v2' not in proof['engine_revision']
                    or not item['native_beacon_target_signature_verified']
                    or item['round'] != report['beacon']['round']
                    or item['reported_compute_ms'] != proof['compute_ms']
                    or item['solve_wall_seconds'] <= 0):
                raise ValueError(f'proof identity mismatch: {curve}')
            audit(proof)
            subprocess.run([str(verifier), 'verify', str(proof_path)],
                           check=True, stdout=subprocess.DEVNULL)
            checked.append((curve, item, proof_path))

    args.out.mkdir(parents=True)
    (args.out / 'SOURCE.txt').write_text(source_record, encoding='utf-8')
    public = {key: baseline[key] for key in identity}
    public.update(schema='ecdlp-participant/published-gpu-actual-solves/v1',
                  source_reports=[], independent_verification='Passed: Python curve, subgroup and ECDSA audit; published CPU binary proof verifier',
                  runs=[])
    for number, (path, report) in enumerate(reports, 1):
        name = f'source-report-{number}.json'
        shutil.copyfile(path, args.out / name)
        public['source_reports'].append(name)
    for curve, item, proof_path in sorted(checked):
        target = args.out / 'proofs' / f'{curve}.json'
        target.parent.mkdir(exist_ok=True)
        shutil.copyfile(proof_path, target)
        public['runs'].append({**item, 'proof': f'proofs/{curve}.json',
                               'independent_ecdsa_verified': True})
    (args.out / 'results.json').write_text(json.dumps(public, indent=2) + '\n',
                                          encoding='utf-8')
    print(f'Published {len(checked)} independently audited CUDA solves to {args.out}')


if __name__ == '__main__':
    main()
