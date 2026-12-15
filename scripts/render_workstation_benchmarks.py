"""Render one workstation-first benchmark view from audited solve evidence."""

import json
import hashlib
import gzip
import math
from pathlib import Path
import statistics
from datetime import date
from decimal import Decimal, ROUND_HALF_UP
from audit_ecdsa import audit
from audit_field_target import audit as audit_field_target
from audit_ss128_batch import verify as verify_ss128_batch


ROOT = Path(__file__).resolve().parent.parent
DOCS = ROOT / 'docs'
AUTO = DOCS / 'benchmarks/cpu-workstation-2026-12-11-v0.7.9-release/results.json'
METHODS = DOCS / 'benchmarks/cpu-methods-2026-12-11-v0.7.9-release/results.json'
GPU = DOCS / 'benchmarks/gpu-2026-12-11-v0.7.9-release/results.json'
SITE = max((DOCS / 'benchmarks').glob('leaderboard-20??-??-??.json'))
SITE_14 = DOCS / 'benchmarks/leaderboard-2026-12-14.json'
BSGS_COLD = DOCS / 'benchmarks/bsgs-2026-12-11/cold/results.json'
BSGS_PREPARED = DOCS / 'benchmarks/bsgs-2026-12-11/prepared/results.json'
PRECOMP_64 = DOCS / 'benchmarks/precomp-64-2026-12-11/audited-results.json'
PRECOMP_SMALL = DOCS / 'benchmarks/precomp-small-2026-12-11/audited-results.json'
CUDA_L2 = DOCS / 'benchmarks/cuda-l2-2026-12-11/audited-results.json'
CUDA96 = DOCS / 'benchmarks/cuda96-2026-12-11/audited-result.json'
SS68 = DOCS / 'benchmarks/ss68-2026-12-13/audited-result.json'
SS68_CPU = DOCS / 'benchmarks/ss68-2026-12-13/cpu-comparison.json'
SS68_PREPARED = DOCS / 'benchmarks/ss68-2026-12-13/prepared-audited-result.json'
SS68_TABLE_TUNING = DOCS / 'benchmarks/ss68-precomp-tuning-2026-12-13/tuning.json'
SS68_THREAD_SWEEP = DOCS / 'benchmarks/ss68-thread-sweep-2026-12-13/results.json'
SS68_TABLE29 = DOCS / 'benchmarks/ss68-table29-2026-12-13/results.json'
ECDLP64_TABLE28 = DOCS / 'benchmarks/ecdlp64-table28-2026-12-13/tuning.json'
CPU64_MATCHED = DOCS / 'benchmarks/cpu64-matched-2026-12-13/results.json'
SS68_CPU_REPEATED = DOCS / 'benchmarks/ss68-cpu-repeated-2026-12-13/results.json'
CPU80 = DOCS / 'benchmarks/cpu80-negation-2026-12-11/audited-result.json'
CPU80_SEEDED = DOCS / 'benchmarks/cpu80-seeded-2026-12-12/audited-result.json'
CPU80_SEEDED_NEGATION = DOCS / 'benchmarks/cpu80-seeded-negation-2026-12-12/audited-result.json'
CPU80_WORD_NEGATION_MATCHED = DOCS / 'benchmarks/cpu80-word-negation-matched-2026-12-12/audited-result.json'
LIVE_SPRINT_14 = DOCS / 'benchmarks/record-sprint-2026-12-14/audited-results.json'
LIVE_SPRINT_15 = DOCS / 'benchmarks/record-sprint-2026-12-15/audited-results.json'
DAILY_EXTRA_15 = DOCS / 'benchmarks/daily-extra-2026-12-15/audited-results.json'
SS128_NFS = DOCS / 'benchmarks/ss128-nfs-2026-12-14/audited-result.json'
SS128_NFS_15 = DOCS / 'benchmarks/ss128-nfs-2026-12-15/audited-result.json'
SS128_NFS_13 = DOCS / 'benchmarks/ss128-nfs-2026-12-13/audited-result.json'
SS128_CACHE = DOCS / 'benchmarks/ss128-cache-only-2026-12-15/audited-result.json'
SS128_PRELOAD = DOCS / 'benchmarks/ss128-preload-2026-12-15/audited-result.json'
SS128_THREADS = DOCS / 'benchmarks/ss128-threads-2026-12-15/audited-results.json'
SS128_FRESH = DOCS / 'benchmarks/ss128-fresh-target-2026-12-15/audited-results.json'
SS128_RECURSIVE = DOCS / 'benchmarks/ss128-recursive-pilot-2026-12-15/audited-result.json'
SS128_BATCH = DOCS / 'benchmarks/ss128-batch-smoothness-2026-12-15/audited-results.json'
CPU80_AUTO = DOCS / 'benchmarks/cpu80-auto-2026-12-14/audited-result.json'
THREADS = {'ecdlp-36': 4, 'ecdlp-52': 16, 'ecdlp-64': 12,
           'ss-36': 4, 'ss-52': 12}
CURVES = ('ecdlp-36', 'ecdlp-52', 'ecdlp-64', 'ecdlp-80', 'ss-36', 'ss-52')
DATES = {'2026-12-09', '2026-12-10', '2026-12-11'}
EXPECTED_SHA256 = 'fb5ecf4495ea6f6812cad0be8aa98e488ad49dc73160337bdab1965ca2718477'


def load(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))


def verify_site_snapshot(site):
    if 'source_sha256' not in site:
        return
    source = SITE.with_name(SITE.stem + '-source.json').read_bytes()
    if hashlib.sha256(source).hexdigest() != site['source_sha256']:
        raise ValueError('leaderboard source hash mismatch')
    overview = json.loads(source)
    if (overview['beacon']['round'] != site['round'] or
            len(overview['curves']) != len(site['curves'])):
        raise ValueError('leaderboard source round or curve count mismatch')
    current = {row['id']: row for row in overview['curves']}
    if len(current) != len(site['curves']):
        raise ValueError('duplicate source curve')
    for row in site['curves']:
        original = current.get(row['id'])
        if original is None or (original['track'], original['effectiveSecurityBits']) != (
                row['track'], row['effective_security_bits']):
            raise ValueError('leaderboard source curve metadata mismatch')
        record = original['allTimeRecord']
        expected = None if record is None else {
            'proof_id': record['id'], 'handle': record['handle'],
            'solve_ms': record['solveMs'], 'utc_date': record['utcDate'],
        }
        if row['record'] != expected:
            raise ValueError('leaderboard source record mismatch')


def ss68_thread_sweep():
    report = load(SS68_THREAD_SWEEP)
    baseline = load(SS68_TABLE_TUNING)
    table28 = next(v for v in baseline['variants'] if v['table_bits'] == 28)
    if (report['schema'] != 'ecdlp-participant/ss68-precomp-thread-sweep/v1' or
            report['binary_sha256'] != '9d35bc8bf8443bae39512862ccc41905ffd4e6b7b8fb5917b0aa16523b87209f' or
            {v['gpu_threads'] for v in report['variants']} != {65536, 131072} or
            report['baseline_32768']['median_online_ms'] != table28['median_online_ms']):
        raise ValueError('invalid SS-68 thread sweep identity')
    expected_rounds = {row['round'] for row in table28['solves']}
    for variant in report['variants']:
        rows = variant['solves']
        values = [row['online_complete_seconds'] * 1000 for row in rows]
        if (len(rows) != 7 or {row['round'] for row in rows} != expected_rounds or
                variant['table_bits'] != 28 or variant['dp_bits'] != 8 or
                not math.isclose(variant['median_online_ms'], statistics.median(values), abs_tol=1e-4) or
                not math.isclose(variant['slowest_online_ms'], max(values), abs_tol=1e-4)):
            raise ValueError('invalid SS-68 thread sweep results')
        for row in rows:
            path = (SS68_THREAD_SWEEP.parent / row['proof']).resolve()
            if (not path.is_relative_to(SS68_THREAD_SWEEP.parent.resolve()) or
                    hashlib.sha256(path.read_bytes()).hexdigest() != row['proof_sha256'] or row['submitted']):
                raise ValueError('invalid SS-68 thread sweep proof path or hash')
            proof = load(path)
            if (proof['curve_id'] != 'ss-68' or proof['beacon']['round'] != row['round'] or
                    proof['threads'] != variant['gpu_threads'] or proof['handle'] != 'jgajek'):
                raise ValueError('invalid SS-68 thread sweep proof identity')
            audit(proof)
    return baseline, report


def ss68_table29(baseline, binary_sha256):
    report = load(SS68_TABLE29)
    root = SS68_TABLE29.parent.resolve()
    run_path = (root / report['process_record']).resolve()
    stdout_path = (root / report['stdout']).resolve()
    if not run_path.is_relative_to(root) or not stdout_path.is_relative_to(root):
        raise ValueError('SS-68 table-29 process evidence leaves its directory')
    run = load(run_path)
    process_rows = [json.loads(line) for line in
                    stdout_path.read_text(encoding='utf-8').splitlines()]
    rows = report['solves']
    values = [row['online_complete_seconds'] * 1000 for row in rows]
    if (report['schema'] != 'ecdlp-participant/ss68-table29-actual-solves/v1' or
            report['binary_sha256'] != binary_sha256 or
            (report['table_bits'], report['dp_bits'], report['gpu_threads']) != (29, 8, 65536) or
            run['exit_code'] != 0 or run['executable_sha256'] != report['binary_sha256'] or
            (run['table_bits'], run['dp_bits'], run['gpu_threads']) != (29, 8, 65536) or
            len(rows) != 7 or len(process_rows) != 7 or
            {row['round'] for row in rows} != {row['round'] for row in baseline['solves']} or
            not math.isclose(report['median_online_ms'], statistics.median(values), abs_tol=1e-4) or
            not math.isclose(report['slowest_online_ms'], max(values), abs_tol=1e-4)):
        raise ValueError('invalid SS-68 table-29 result identity')
    for row, process_row in zip(rows, process_rows):
        path = (SS68_TABLE29.parent / row['proof']).resolve()
        if (not path.is_relative_to(SS68_TABLE29.parent.resolve()) or
                hashlib.sha256(path.read_bytes()).hexdigest() != row['proof_sha256'] or
                row['submitted'] or process_row['submitted'] or
                row['round'] != process_row['round'] or
                row['online_complete_seconds'] != process_row['online_complete_seconds'] or
                row['search_seconds'] != process_row['search_seconds'] or
                process_row['preparation_seconds'] != report['public_setup_seconds']):
            raise ValueError('invalid SS-68 table-29 process or proof binding')
        proof = load(path)
        if (proof['curve_id'] != 'ss-68' or proof['beacon']['round'] != row['round'] or
                proof['threads'] != 65536 or proof['handle'] != 'jgajek' or
                row['online_complete_seconds'] * 1000 < proof['compute_ms']):
            raise ValueError('invalid SS-68 table-29 signed proof')
        audit(proof)
    return report


def cpu64_matched():
    report = load(CPU64_MATCHED)
    root = CPU64_MATCHED.parent.resolve()
    dates = {'2026-12-06', '2026-12-07', '2026-12-08', '2026-12-09',
             '2026-12-10', '2026-12-11', '2026-12-13'}
    binary_hash = '28e57090eafb54f0cce53a77689a37ee447a1ef8f96ff09e7b944c355b1eaa40'
    rows = report['records']
    if (report['schema'] != 'ecdlp-participant/cpu64-matched-signed-solve-audit/v1' or
            report['curve'] != 'ecdlp-64' or report['binary_version'] != 'ecdlp 0.7.20' or
            report['binary_sha256'] != binary_hash or report['paired_targets'] != 7 or
            len(rows) != 14 or
            {(r['date'], r['backend']) for r in rows} !=
            {(d, b) for d in dates for b in ('auto', 'native')}):
        raise ValueError('invalid ECDLP-64 matched solve identity')
    keys = {}
    for row in rows:
        proof_path = (root / row['proof']).resolve()
        run_path = (root / row['run']).resolve()
        if (not proof_path.is_relative_to(root) or not run_path.is_relative_to(root) or
                hashlib.sha256(proof_path.read_bytes()).hexdigest() != row['proof_sha256'] or
                hashlib.sha256(run_path.read_bytes()).hexdigest() != row['run_sha256']):
            raise ValueError('invalid ECDLP-64 proof or process record hash')
        proof = load(proof_path)
        run = load(run_path)
        beacon_path = ROOT / f'fixtures/beacon-{row["date"]}.json'
        if (run['schema'] != 'ecdlp-participant/workstation-cpu-single-solve/v1' or
                run['status'] != 'verified-native' or
                run['binary_sha256'] != binary_hash or
                run['date'] != row['date'] or run['backend'] != row['backend'] or
                run['curve'] != 'ecdlp-64' or run['threads'] != 12 or
                run['handle'] != 'jgajek' or
                run['solve_wall_seconds'] != row['wall_seconds'] or
                run['reported_compute_ms'] != row['compute_ms'] or
                run['proof_sha256'] != row['proof_sha256'] or
                run['beacon_sha256'] != row['beacon_sha256'] or
                hashlib.sha256(beacon_path.read_bytes().replace(b'\r\n', b'\n')).hexdigest() != row['beacon_lf_sha256'] or
                proof['beacon'] != load(beacon_path) or
                proof['beacon']['round'] != row['round'] or
                proof['compute_ms'] != row['compute_ms'] or
                proof['public_key_compressed'] != row['public_key_compressed'] or
                proof['curve_id'] != 'ecdlp-64' or proof['handle'] != 'jgajek' or
                proof['threads'] != 12 or not math.isfinite(row['wall_seconds']) or
                row['wall_seconds'] <= 0):
            raise ValueError('invalid ECDLP-64 signed process evidence')
        if row['date'] in keys and keys[row['date']] != proof['public_key_compressed']:
            raise ValueError('ECDLP-64 methods did not solve the same daily target')
        keys[row['date']] = proof['public_key_compressed']
        audit(proof)
    for backend in ('auto', 'native'):
        values = [row['wall_seconds'] for row in rows if row['backend'] == backend]
        measured = report['methods'][backend]
        if (len(values) != 7 or measured['solves'] != 7 or
                not math.isclose(measured['median_wall_seconds'], statistics.median(values)) or
                not math.isclose(measured['min_wall_seconds'], min(values)) or
                not math.isclose(measured['max_wall_seconds'], max(values)) or
                not math.isclose(measured['sum_wall_seconds'], sum(values))):
            raise ValueError('invalid ECDLP-64 matched method statistics')
    auto_wins = sum(next(r['wall_seconds'] for r in rows if r['date'] == d and r['backend'] == 'auto') <
                    next(r['wall_seconds'] for r in rows if r['date'] == d and r['backend'] == 'native')
                    for d in dates)
    if auto_wins != report['auto_faster_on_paired_targets']:
        raise ValueError('invalid ECDLP-64 paired win count')
    return report


def ss68_cpu_repeated():
    report = load(SS68_CPU_REPEATED)
    root = SS68_CPU_REPEATED.parent.resolve()
    binary_hash = '28e57090eafb54f0cce53a77689a37ee447a1ef8f96ff09e7b944c355b1eaa40'
    beacon_path = ROOT / 'fixtures/beacon-2026-12-13.json'
    rows = report['records']
    if (report['schema'] != 'ecdlp-participant/ss68-live-repeated-signed-solve-audit/v1' or
            report['curve'] != 'ss-68' or report['date'] != '2026-12-13' or
            report['round'] != 34772212 or report['site_curve_start_date'] != '2026-12-13' or
            report['binary_version'] != 'ecdlp 0.7.20' or report['binary_sha256'] != binary_hash or
            len(rows) != 14 or
            {(r['repeat'], r['backend']) for r in rows} !=
            {(i, b) for i in range(1, 8) for b in ('auto', 'mov')} or
            hashlib.sha256(beacon_path.read_bytes().replace(b'\r\n', b'\n')).hexdigest() !=
            report['beacon_lf_sha256']):
        raise ValueError('invalid repeated SS-68 CPU solve identity')
    keys = set()
    for row in rows:
        proof_path = (root / row['proof']).resolve()
        run_path = (root / row['run']).resolve()
        if (not proof_path.is_relative_to(root) or not run_path.is_relative_to(root) or
                hashlib.sha256(proof_path.read_bytes()).hexdigest() != row['proof_sha256'] or
                hashlib.sha256(run_path.read_bytes()).hexdigest() != row['run_sha256']):
            raise ValueError('invalid repeated SS-68 proof or process record hash')
        proof = load(proof_path)
        run = load(run_path)
        if (run['schema'] != 'ecdlp-participant/workstation-cpu-single-solve/v1' or
                run['status'] != 'verified-native' or run['binary_sha256'] != binary_hash or
                run['date'] != '2026-12-13' or run['round'] != report['round'] or
                run['curve'] != 'ss-68' or run['backend'] != row['backend'] or
                run['threads'] != 20 or run['handle'] != 'jgajek' or
                run['proof_sha256'] != row['proof_sha256'] or
                run['beacon_sha256'] != row['beacon_sha256'] or
                run['solve_wall_seconds'] != row['wall_seconds'] or
                run['reported_compute_ms'] != row['compute_ms'] or
                proof['beacon'] != load(beacon_path) or
                proof['beacon']['round'] != report['round'] or
                proof['curve_id'] != 'ss-68' or proof['handle'] != 'jgajek' or
                proof['threads'] != 20 or proof['compute_ms'] != row['compute_ms'] or
                proof['total_ops'] != row['total_ops'] or
                proof['public_key_compressed'] != row['public_key_compressed'] or
                ('+native-mov-fp2-v1+' if row['backend'] == 'mov' else
                 '+native-montgomery-rho-v1+') not in proof['engine_revision'] or
                not math.isfinite(row['wall_seconds']) or row['wall_seconds'] <= 0 or
                row['compute_ms'] <= 0):
            raise ValueError('invalid repeated SS-68 signed process evidence')
        keys.add(row['public_key_compressed'])
        audit(proof)
    if len(keys) != 1:
        raise ValueError('SS-68 repeats did not solve the same signed target')
    for backend in ('auto', 'mov'):
        values = [r['wall_seconds'] for r in rows if r['backend'] == backend]
        rates = [r['total_ops'] / (r['compute_ms'] / 1000) for r in rows if r['backend'] == backend]
        measured = report['methods'][backend]
        if (measured['solves'] != 7 or
                not math.isclose(measured['median_wall_seconds'], statistics.median(values)) or
                not math.isclose(measured['mean_wall_seconds'], statistics.mean(values)) or
                not math.isclose(measured['median_reported_ops_per_second'], statistics.median(rates))):
            raise ValueError('invalid repeated SS-68 method statistics')
    mov_wins = sum(next(r['wall_seconds'] for r in rows if r['repeat'] == i and r['backend'] == 'mov') <
                   next(r['wall_seconds'] for r in rows if r['repeat'] == i and r['backend'] == 'auto')
                   for i in range(1, 8))
    if mov_wins != report['mov_faster_on_paired_repeats']:
        raise ValueError('invalid repeated SS-68 paired win count')
    return report


def seconds(value):
    return f'{value:.3f} s'


def site_record(curve):
    record = curve['record']
    if record is None:
        return '—'
    duration = f'{record["solve_ms"] / 1000:,.3f} s'
    return f'[{duration}](https://ecdlp.live/proof/{record["proof_id"]}) · {record["handle"]}'


def verified_rows(report):
    if report['binary_sha256'] != EXPECTED_SHA256:
        raise ValueError('mixed or wrong release binaries')
    return report['runs']


def bsgs_rows(path, expected_hash, time_key):
    report = load(path)
    if report['source']['binary_sha256'] != expected_hash or report['submitted']:
        raise ValueError('wrong BSGS development binary or submission scope')
    if not report['complete_original_signed_daily_solves']:
        raise ValueError('BSGS evidence must contain complete original daily solves')
    for row in report['runs']:
        if not all(row[key] for key in ('native_verified', 'published_v0710_verified', 'independent_ecdsa_verified')):
            raise ValueError('unverified BSGS proof')
        if row['submitted'] or not math.isfinite(row[time_key]) or row[time_key] <= 0:
            raise ValueError('invalid BSGS timing or submission scope')
        proof_path = (path.parent / row['proof']).resolve()
        if not proof_path.is_relative_to(path.parent.resolve()):
            raise ValueError('BSGS proof path leaves its evidence directory')
        if hashlib.sha256(proof_path.read_bytes()).hexdigest() != row['proof_sha256']:
            raise ValueError('BSGS proof hash mismatch')
        proof = load(proof_path)
        if proof['curve_id'] != row['curve']:
            raise ValueError('BSGS proof curve mismatch')
        audit(proof)
    return report['runs']


def precomp_rows():
    report = load(PRECOMP_64)
    expected_hash = '2381d84f8156e6eb53ba5a56bc6160864d53b0f7cf227a4cb3d6f7b8a9f26f68'
    source = load(PRECOMP_64.parent / 'SOURCE.json')
    if (source['binary_sha256'] != expected_hash or
            report['schema'] != 'ecdlp-participant/cuda-precomputed-actual-solves/v1' or
            report['submitted'] or not report['independently_audited_complete_series']):
        raise ValueError('wrong or incomplete fixed-generator preprocessing evidence')
    rows = report['runs']
    if (len(rows) != 3 or {row['date'] for row in rows} != DATES or
            {row['curve'] for row in rows} != {'ecdlp-64'}):
        raise ValueError('fixed-generator sample must cover three original ECDLP-64 targets')
    for row in rows:
        if (row['binary_sha256'] != expected_hash or row['table_bits'] != 29 or
                row['dp_bits'] != 9 or row['gpu_threads'] != 32768 or row['submitted'] or
                not all(row[key] for key in ('native_verified', 'published_v0712_verified', 'independent_ecdsa_verified')) or
                not math.isfinite(row['online_complete_seconds']) or row['online_complete_seconds'] <= 0):
            raise ValueError('invalid fixed-generator solve report')
        proof_path = (PRECOMP_64.parent / row['proof']).resolve()
        if not proof_path.is_relative_to(PRECOMP_64.parent.resolve()):
            raise ValueError('fixed-generator proof escapes the evidence directory')
        if hashlib.sha256(proof_path.read_bytes()).hexdigest() != row['proof_sha256']:
            raise ValueError('fixed-generator proof hash mismatch')
        proof = load(proof_path)
        if proof['curve_id'] != 'ecdlp-64' or proof['beacon']['round'] != row['round']:
            raise ValueError('fixed-generator proof mismatch')
        audit(proof)
    return rows


def precomp_small_rows():
    report = load(PRECOMP_SMALL)
    expected_hash = 'd773a0a336be1f006f2050a8d289205c6d9183c9463a8086a60b3b8f64428d5c'
    source = load(PRECOMP_SMALL.parent / 'SOURCE.json')
    curves = {'ecdlp-36', 'ss-36', 'ecdlp-52', 'ss-52'}
    if (report['schema'] != 'ecdlp-participant/cuda-precomputed-small-original-solves/v1' or
            report['binary_sha256'] != expected_hash or source['binary_sha256'] != expected_hash or
            report['submitted'] or not report['complete_original_signed_daily_solves']):
        raise ValueError('wrong or incomplete small fixed-generator evidence')
    rows = report['runs']
    if len(rows) != 12 or {(r['curve'], r['date']) for r in rows} != {(c, d) for c in curves for d in DATES}:
        raise ValueError('small fixed-generator evidence must cover twelve original targets')
    for row in rows:
        if (row['submitted'] or not all(row[key] for key in
                ('native_verified', 'published_v0712_verified', 'independent_ecdsa_verified')) or
                not math.isfinite(row['online_complete_seconds']) or row['online_complete_seconds'] <= 0):
            raise ValueError('invalid small fixed-generator solve report')
        proof_path = (PRECOMP_SMALL.parent / row['proof']).resolve()
        if not proof_path.is_relative_to(PRECOMP_SMALL.parent.resolve()):
            raise ValueError('small fixed-generator proof escapes its evidence directory')
        if hashlib.sha256(proof_path.read_bytes()).hexdigest() != row['proof_sha256']:
            raise ValueError('small fixed-generator proof hash mismatch')
        proof = load(proof_path)
        if proof['curve_id'] != row['curve'] or proof['beacon']['round'] != row['round']:
            raise ValueError('small fixed-generator proof mismatch')
        audit(proof)
    return rows


def cuda_l2_rows():
    report = load(CUDA_L2)
    expected_hash = '41f6f2a314504431f153e6cb3def890e200ba1103e47eb8e8b31c9080258451f'
    source = load(CUDA_L2.parent / 'SOURCE.json')
    if (report['schema'] != 'ecdlp-participant/cuda-l2-actual-solves/v1' or
            report['expected_runs'] != 18 or not report['complete'] or report['submitted'] or
            source['binary_sha256'] != expected_hash):
        raise ValueError('wrong or incomplete CUDA L2 actual-solve evidence')
    rows = report['runs']
    if len(rows) != 18 or {(r['curve'], r['date']) for r in rows} != {(c, d) for c in CURVES for d in DATES}:
        raise ValueError('CUDA L2 evidence must cover eighteen original targets')
    for row in rows:
        if (row['binary_sha256'] != expected_hash or row['gpu_threads'] != 32768 or
                row['submitted'] or not all(row[key] for key in
                ('native_verified', 'published_v0712_verified', 'independent_ecdsa_verified')) or
                not math.isfinite(row['complete_wall_seconds']) or row['complete_wall_seconds'] <= 0):
            raise ValueError('invalid CUDA L2 actual-solve report')
        proof_path = (CUDA_L2.parent / row['proof']).resolve()
        if not proof_path.is_relative_to(CUDA_L2.parent.resolve()):
            raise ValueError('CUDA L2 proof escapes its evidence directory')
        if hashlib.sha256(proof_path.read_bytes()).hexdigest() != row['proof_sha256']:
            raise ValueError('CUDA L2 proof hash mismatch')
        proof = load(proof_path)
        if proof['curve_id'] != row['curve']:
            raise ValueError('CUDA L2 proof curve mismatch')
        audit(proof)
    return rows


def cuda96_result():
    report = load(CUDA96)
    if (report['schema'] != 'ecdlp-participant/cuda96-original-solve/v1' or
            report['source_tag'] != 'v0.7.13' or
            report['source_commit'] != 'eff4f59853f3f443bec8cd1750be2a7fa306e34f' or
            report['binary_sha256'] != 'c9b0ca85ef40e4612483bdba3a9e7b153d0cba6a328104f4f1635f375d3e4373' or
            report['curve'] != 'ecdlp-96' or report['effective_security_bits'] != 48 or
            report['date'] != '2026-12-11' or report['round'] != 34714612 or
            report['backend'] != 'cuda-mont96-v2' or report['gpu_threads'] != 131072 or
            report['dp_bits'] != 28 or not report['checkpointed'] or report['submitted'] or
            not report['native_verified'] or not report['independent_ecdsa_verified']):
        raise ValueError('wrong or incomplete 48-bit CUDA solve evidence')
    proof_path = (CUDA96.parent / report['proof']).resolve()
    if not proof_path.is_relative_to(CUDA96.parent.resolve()):
        raise ValueError('CUDA-96 proof escapes its evidence directory')
    if hashlib.sha256(proof_path.read_bytes()).hexdigest() != report['proof_sha256']:
        raise ValueError('CUDA-96 proof hash mismatch')
    proof = load(proof_path)
    if (proof['curve_id'] != report['curve'] or proof['beacon']['round'] != report['round'] or
            proof['handle'] != 'jgajek' or proof['threads'] != report['gpu_threads'] or
            proof['compute_ms'] != report['cumulative_solver_elapsed_ms'] or
            proof['total_ops'] != report['search_ops'] or
            not proof['engine_revision'].endswith('+' + report['backend']) or
            report['cumulative_solver_elapsed_ms'] <= 0 or report['search_ops'] <= 0):
        raise ValueError('CUDA-96 proof/report mismatch')
    audit(proof)
    return report


def cpu80_result():
    report = load(CPU80)
    if (report['schema'] != 'ecdlp-participant/cpu80-original-solve/v1' or
            report['binary_sha256'] != '8d68eb1dc8f22deb0b5808493337a8d23f25e69d7774ca74de8a7bf021c2b871' or
            report['curve'] != 'ecdlp-80' or report['date'] != '2026-12-11' or
            report['round'] != 34714612 or report['effective_security_bits'] != 40 or
            report['backend'] != 'word-negation' or report['threads'] != 20 or
            report['submitted'] or not report['native_verified'] or
            not report['independent_ecdsa_verified'] or
            not math.isfinite(report['complete_wall_seconds']) or
            report['complete_wall_seconds'] <= 0):
        raise ValueError('wrong or incomplete CPU-80 solve evidence')
    proof_path = (CPU80.parent / report['proof']).resolve()
    if not proof_path.is_relative_to(CPU80.parent.resolve()):
        raise ValueError('CPU-80 proof escapes its evidence directory')
    if hashlib.sha256(proof_path.read_bytes()).hexdigest() != report['proof_sha256']:
        raise ValueError('CPU-80 proof hash mismatch')
    proof = load(proof_path)
    if (proof['curve_id'] != report['curve'] or proof['beacon']['round'] != report['round'] or
            proof['handle'] != 'CPU_NEGATION' or proof['threads'] != report['threads'] or
            proof['compute_ms'] != report['proof_compute_ms'] or
            proof['total_ops'] != report['search_ops'] or
            not proof['engine_revision'].endswith('+crandall-word-negation-v2')):
        raise ValueError('CPU-80 proof/report mismatch')
    audit(proof)
    return report


def cpu80_seeded_result():
    report = load(CPU80_SEEDED)
    if (report['schema'] != 'ecdlp-participant/cpu80-original-solve/v1' or
            report['binary_sha256'] != 'ad4f8b03dc3f7e496e5ad775603e84729f2a65c8b079d1bf8411424812eb7701' or
            report['curve'] != 'ecdlp-80' or report['date'] != '2026-12-12' or
            report['round'] != 34743412 or report['effective_security_bits'] != 40 or
            report['backend'] != 'word-seeded' or report['threads'] != 20 or
            not report['submitted'] or not report['native_verified'] or
            not report['independent_ecdsa_verified'] or
            not math.isfinite(report['complete_wall_seconds']) or
            report['complete_wall_seconds'] <= 0 or report['submission_id'] != 3215 or
            report['site_all_time_record'] or report['daily_rank_at_submission'] != 8 or
            report['site_solve_ms'] != 67643124):
        raise ValueError('wrong or incomplete CPU-80 seeded solve evidence')
    proof_path = (CPU80_SEEDED.parent / report['proof']).resolve()
    receipt_path = (CPU80_SEEDED.parent / report['receipt']).resolve()
    for path in (proof_path, receipt_path):
        if not path.is_relative_to(CPU80_SEEDED.parent.resolve()):
            raise ValueError('CPU-80 seeded evidence escapes its directory')
    if hashlib.sha256(proof_path.read_bytes()).hexdigest() != report['proof_sha256']:
        raise ValueError('CPU-80 seeded proof hash mismatch')
    if hashlib.sha256(receipt_path.read_bytes()).hexdigest() != report['receipt_sha256']:
        raise ValueError('CPU-80 seeded receipt hash mismatch')
    proof = load(proof_path)
    receipt = load(receipt_path)
    if (proof['curve_id'] != report['curve'] or proof['beacon']['round'] != report['round'] or
            proof['handle'] != 'jgajek' or proof['threads'] != report['threads'] or
            proof['compute_ms'] != report['proof_compute_ms'] or
            proof['total_ops'] != report['search_ops'] or
            not proof['engine_revision'].endswith('+crandall-word-seeded-v1')):
        raise ValueError('CPU-80 seeded proof/report mismatch')
    submission = receipt['submission']
    if (receipt['ok'] is not True or receipt['dailyRank'] != report['daily_rank_at_submission'] or
            receipt['isAllTimeRecord'] != report['site_all_time_record'] or
            submission['id'] != report['submission_id'] or
            submission['curveId'] != proof['curve_id'] or
            submission['round'] != proof['beacon']['round'] or
            submission['handle'] != proof['handle'] or
            submission['utcDate'] != report['date'] or
            submission['publicKeyHex'] != proof['public_key_compressed'] or
            submission['signatureHex'] != proof['signature_hex'] or
            submission['computeMs'] != proof['compute_ms'] or
            submission['solveMs'] != report['site_solve_ms']):
        raise ValueError('CPU-80 seeded receipt/proof mismatch')
    audit(proof)
    return report


def cpu80_seeded_negation_result():
    report = load(CPU80_SEEDED_NEGATION)
    if (report['schema'] != 'ecdlp-participant/cpu80-original-solve/v1' or
            report['binary_sha256'] != '3b622315de74949fae8e3399a29b36492a6382907641efb009553274a8346b55' or
            report['curve'] != 'ecdlp-80' or report['date'] != '2026-12-12' or
            report['round'] != 34743412 or report['effective_security_bits'] != 40 or
            report['backend'] != 'word-seeded-negation' or report['threads'] != 20 or
            report['submitted'] or not report['native_verified'] or
            not report['independent_ecdsa_verified'] or
            not math.isfinite(report['complete_wall_seconds']) or
            report['complete_wall_seconds'] <= 0 or
            report['proof_compute_ms'] != 4399556 or
            report['search_ops'] != 613230023374):
        raise ValueError('wrong or incomplete CPU-80 seeded-negation solve evidence')
    proof_path = (CPU80_SEEDED_NEGATION.parent / report['proof']).resolve()
    if not proof_path.is_relative_to(CPU80_SEEDED_NEGATION.parent.resolve()):
        raise ValueError('CPU-80 seeded-negation proof escapes its evidence directory')
    if hashlib.sha256(proof_path.read_bytes()).hexdigest() != report['proof_sha256']:
        raise ValueError('CPU-80 seeded-negation proof hash mismatch')
    proof = load(proof_path)
    seeded = load(CPU80_SEEDED.parent / load(CPU80_SEEDED)['proof'])
    if (proof['curve_id'] != report['curve'] or
            proof['beacon'] != seeded['beacon'] or
            proof['beacon']['round'] != report['round'] or
            proof['public_key_compressed'] != seeded['public_key_compressed'] or
            proof['handle'] != seeded['handle'] or proof['message'] != seeded['message'] or
            proof['signature_hex'] != seeded['signature_hex'] or
            proof['threads'] != report['threads'] or
            proof['compute_ms'] != report['proof_compute_ms'] or
            proof['total_ops'] != report['search_ops'] or
            not proof['engine_revision'].endswith('+crandall-word-seeded-negation-v1')):
        raise ValueError('CPU-80 seeded-negation proof/report mismatch')
    audit(proof)
    return report


def cpu80_word_negation_matched_result():
    report = load(CPU80_WORD_NEGATION_MATCHED)
    combined = cpu80_seeded_negation_result()
    status = load(CPU80_WORD_NEGATION_MATCHED.parent / 'status.json')
    if (report['schema'] != 'ecdlp-participant/cpu80-original-solve/v1' or
            report['binary_sha256'] != combined['binary_sha256'] or
            report['curve'] != 'ecdlp-80' or report['date'] != '2026-12-12' or
            report['round'] != 34743412 or report['effective_security_bits'] != 40 or
            report['backend'] != 'word-negation' or report['threads'] != 20 or
            report['submitted'] or not report['native_verified'] or
            not report['independent_ecdsa_verified'] or
            not math.isfinite(report['complete_wall_seconds']) or
            report['complete_wall_seconds'] <= 0 or
            status['schema'] != 'ecdlp-participant/cpu80-matched-solve/v1' or
            status['phase'] != 'verified' or status['binary_sha256'] != report['binary_sha256'] or
            status['source_proof_sha256'] != combined['proof_sha256'] or
            report['source_proof_sha256'] != combined['proof_sha256']):
        raise ValueError('wrong or incomplete matched CPU-80 word-negation evidence')
    proof_path = (CPU80_WORD_NEGATION_MATCHED.parent / report['proof']).resolve()
    if not proof_path.is_relative_to(CPU80_WORD_NEGATION_MATCHED.parent.resolve()):
        raise ValueError('matched CPU-80 proof escapes its evidence directory')
    if hashlib.sha256(proof_path.read_bytes()).hexdigest() != report['proof_sha256']:
        raise ValueError('matched CPU-80 proof hash mismatch')
    proof = load(proof_path)
    source = load(CPU80_SEEDED_NEGATION.parent / combined['proof'])
    for key in ('curve_id', 'handle', 'beacon', 'public_key_compressed', 'message', 'signature_hex'):
        if proof[key] != source[key]:
            raise ValueError(f'matched CPU-80 target mismatch: {key}')
    if (proof['threads'] != report['threads'] or
            proof['compute_ms'] != report['proof_compute_ms'] or
            proof['total_ops'] != report['search_ops'] or
            not proof['engine_revision'].endswith('+crandall-word-negation-v2')):
        raise ValueError('matched CPU-80 proof/report mismatch')
    audit(proof)
    return report


def ss68_result():
    report = load(SS68)
    folder = SS68.parent
    run = load(folder / 'run.json')
    proof_path = (folder / report['proof']).resolve()
    receipt_path = (folder / report['receipt']).resolve()
    if (report['schema'] != 'ecdlp-participant/ss68-original-solve/v1' or
            report['curve'] != 'ss-68' or report['date'] != '2026-12-13' or
            report['round'] != 34772212 or report['backend'] != 'cuda-mont96-v2-l2' or
            report['upstream_core_revision'] != '07a74e0560607149c665a9707ae038b182574a82' or
            report['binary_sha256'] != '5cd6060f0609a784a2aaf1f499a94334c58905d0d7172a5c77442601dfd492b2' or
            report['gpu_threads'] != 131072 or report['dp_bits'] != 14 or
            report['submission_id'] != 3251 or not report['native_verified'] or
            not report['independent_ecdsa_verified'] or not report['submitted'] or
            report['is_all_time_record'] or not math.isfinite(report['fresh_process_wall_seconds']) or
            report['fresh_process_wall_seconds'] <= 0 or
            not proof_path.is_relative_to(folder.resolve()) or
            not receipt_path.is_relative_to(folder.resolve())):
        raise ValueError('wrong or incomplete SS-68 original solve evidence')
    if (run['schema'] != 'ecdlp-participant/ss68-actual-run/v1' or
            run['exit_code'] != 0 or not run['proof_exists'] or run['checkpoint_exists'] or
            run['binary_sha256'] != report['binary_sha256'] or
            run['proof_sha256'] != report['proof_sha256'] or
            run['gpu_threads'] != report['gpu_threads'] or run['dp_bits'] != report['dp_bits'] or
            not math.isclose(run['wall_seconds'], report['fresh_process_wall_seconds'], abs_tol=1e-6)):
        raise ValueError('SS-68 process record mismatch')
    if hashlib.sha256(proof_path.read_bytes()).hexdigest() != report['proof_sha256']:
        raise ValueError('SS-68 proof hash mismatch')
    proof = load(proof_path)
    if (proof['curve_id'] != report['curve'] or proof['beacon']['round'] != report['round'] or
            proof['handle'] != 'jgajek' or proof['threads'] != report['gpu_threads'] or
            proof['compute_ms'] != report['solver_elapsed_ms'] or
            proof['total_ops'] != report['search_ops'] or
            proof['engine_revision'] != report['upstream_core_revision'] + '+cuda-mont96-v2'):
        raise ValueError('SS-68 proof/report mismatch')
    audit(proof)
    receipt = load(receipt_path)
    submission = receipt['submission']
    if (not receipt['ok'] or receipt['isAllTimeRecord'] or
            submission['id'] != report['submission_id'] or
            submission['curveId'] != report['curve'] or
            submission['utcDate'] != report['date'] or
            submission['round'] != report['round'] or
            submission['handle'] != proof['handle'] or
            submission['publicKeyHex'] != proof['public_key_compressed'] or
            submission['signatureHex'] != proof['signature_hex'] or
            submission['computeMs'] != proof['compute_ms']):
        raise ValueError('SS-68 site receipt does not match the saved proof')
    return report


def ss68_cpu_results():
    report = load(SS68_CPU)
    folder = SS68_CPU.parent.resolve()
    gpu_proof = load(SS68.parent / 'proof.json')
    if (report['schema'] != 'ecdlp-participant/ss68-cpu-original-solves/v1' or
            report['curve'] != 'ss-68' or report['date'] != '2026-12-13' or
            report['round'] != 34772212 or report['client_version'] != 'v0.7.18' or
            report['upstream_core_revision'] != '07a74e0560607149c665a9707ae038b182574a82' or
            report['binary_sha256'] != '2363724dfe9ba7e1d9ceb50e168fa8ed7cbcc7472ea3da3fa6bc267241803e3e' or
            report['threads'] != 20 or report['same_signed_target_as_submitted_cuda_proof'] != 3251 or
            len(report['runs']) != 2 or {r['backend'] for r in report['runs']} != {'native', 'mov'}):
        raise ValueError('wrong or incomplete SS-68 CPU comparison')
    results = {}
    for row in report['runs']:
        method = row['backend']
        proof_path = (folder / row['proof']).resolve()
        run_path = (folder / row['process_record']).resolve()
        if (not proof_path.is_relative_to(folder) or not run_path.is_relative_to(folder) or
                not row['native_verified'] or not row['independent_ecdsa_verified'] or row['submitted'] or
                not math.isfinite(row['fresh_process_wall_seconds']) or
                row['fresh_process_wall_seconds'] <= row['solver_elapsed_ms'] / 1000 or
                hashlib.sha256(proof_path.read_bytes()).hexdigest() != row['proof_sha256']):
            raise ValueError('invalid SS-68 CPU proof evidence')
        run = load(run_path)
        if (run['schema'] != 'ecdlp-participant/ss68-cpu-actual-run/v1' or
                run['backend'] != method or run['exit_code'] != 0 or not run['proof_exists'] or
                run['binary_sha256'] != report['binary_sha256'] or
                run['proof_sha256'] != row['proof_sha256'] or run['threads'] != report['threads'] or
                not math.isclose(run['wall_seconds'], row['fresh_process_wall_seconds'], abs_tol=1e-6)):
            raise ValueError('SS-68 CPU process record mismatch')
        proof = load(proof_path)
        suffix = '+native-montgomery-rho-v1+Endomorphism' if method == 'native' else '+native-mov-fp2-v1+Endomorphism'
        if (proof['curve_id'] != report['curve'] or proof['beacon']['round'] != report['round'] or
                proof['beacon'] != gpu_proof['beacon'] or
                proof['public_key_compressed'] != gpu_proof['public_key_compressed'] or
                proof['message'] != gpu_proof['message'] or
                proof['signature_hex'] != gpu_proof['signature_hex'] or
                proof['threads'] != report['threads'] or proof['compute_ms'] != row['solver_elapsed_ms'] or
                proof['total_ops'] != row['search_ops'] or
                proof['engine_revision'] != report['upstream_core_revision'] + suffix):
            raise ValueError('SS-68 CPU proof/report mismatch')
        audit(proof)
        results[method] = row
    return results


def ss68_prepared_result():
    report = load(SS68_PREPARED)
    folder = SS68_PREPARED.parent.resolve()
    if (report['schema'] != 'ecdlp-participant/ss68-prepared-sprint-original-solve/v1' or
            report['curve'] != 'ss-68' or report['date'] != '2026-12-13' or
            report['round'] != 34772212 or report['gpu'] != 'NVIDIA RTX 4090' or
            report['upstream_core_revision'] != '07a74e0560607149c665a9707ae038b182574a82' or
            report['binary_sha256'] != '1d48413de276637859151fa2971f22dce94a0dbe4f0bb2611f1a4c2d3ddf4cfd' or
            report['gpu_threads'] != 32768 or report['table_bits'] != 26 or report['dp_bits'] != 8 or
            report['same_signed_target_as_submitted_cuda_proof'] != 3251 or
            not report['native_verified'] or not report['independent_ecdsa_verified'] or report['submitted']):
        raise ValueError('invalid SS-68 prepared sprint identity')
    paths = [(folder / report[key]).resolve() for key in ('proof', 'process_record', 'outcome')]
    if any(not path.is_relative_to(folder) for path in paths):
        raise ValueError('SS-68 prepared evidence path escaped its folder')
    proof_path, run_path, outcome_path = paths
    if (hashlib.sha256(proof_path.read_bytes()).hexdigest() != report['proof_sha256'] or
            hashlib.sha256(outcome_path.read_bytes()).hexdigest() != report['outcome_sha256']):
        raise ValueError('SS-68 prepared evidence hash mismatch')
    run, outcome, proof = load(run_path), load(outcome_path), load(proof_path)
    if (run['schema'] != 'ecdlp-participant/ss68-prepared-sprint-actual-run/v1' or
            run['curve'] != report['curve'] or run['date'] != report['date'] or
            run['binary_sha256'] != report['binary_sha256'] or run['exit_code'] != 0 or
            not run['proof_exists'] or not run['outcome_exists'] or
            run['proof_sha256'] != report['proof_sha256'] or
            run['outcome_sha256'] != report['outcome_sha256'] or
            not math.isclose(run['wall_seconds'], report['fresh_process_wall_seconds'], abs_tol=1e-6)):
        raise ValueError('SS-68 prepared process record mismatch')
    if (outcome['curve'] != report['curve'] or outcome['round'] != report['round'] or
            outcome['backend'] != 'cuda-precomputed' or outcome['status'] != 'dry-run-verified' or
            outcome['receipt'] is not None or outcome['error'] is not None or
            outcome['record_ms'] is not None or outcome['submission_elapsed_seconds'] is not None or
            outcome['proof'].replace('\\', '/').split('/')[-1] != 'ss-68-34772212-jgajek.json' or
            not math.isclose(outcome['preparation_seconds'], report['public_preparation_seconds'], abs_tol=1e-6) or
            not math.isclose(outcome['online_elapsed_seconds'], report['online_complete_seconds'], abs_tol=1e-6) or
            not math.isclose(outcome['post_beacon_proof_seconds'], report['post_beacon_proof_seconds'], abs_tol=1e-6) or
            report['fresh_process_wall_seconds'] <= report['public_preparation_seconds'] + report['online_complete_seconds']):
        raise ValueError('SS-68 prepared sprint outcome mismatch')
    submitted = load(SS68.parent / 'proof.json')
    beacon = load(ROOT / 'fixtures/beacon-2026-12-13.json')
    if (proof['curve_id'] != report['curve'] or proof['handle'] != 'jgajek' or
            proof['beacon'] != beacon or proof['beacon'] != submitted['beacon'] or
            proof['public_key_compressed'] != submitted['public_key_compressed'] or
            proof['message'] != submitted['message'] or
            proof['signature_hex'] != submitted['signature_hex'] or
            proof['threads'] != report['gpu_threads'] or proof['total_ops'] != 0 or
            proof['compute_ms'] > report['post_beacon_proof_seconds'] * 1000 or
            proof['engine_revision'] != report['upstream_core_revision'] + '+record-sprint-cuda-precomputed-v1'):
        raise ValueError('SS-68 prepared proof does not match the signed daily target')
    audit(proof)
    return report


def live_sprint_14_result():
    report = load(LIVE_SPRINT_14)
    root = LIVE_SPRINT_14.parent.resolve()
    curves = {'ecdlp-36', 'ecdlp-52', 'ecdlp-64', 'ss-36', 'ss-52', 'ss-68'}
    if (report['schema'] != 'ecdlp-participant/actual-live-record-sprint/v1' or
            report['utc_date'] != '2026-12-14' or report['round'] != 34801012 or
            len(report['results']) != 6 or
            {row['curve'] for row in report['results']} != curves):
        raise ValueError('invalid December 14 live sprint identity')

    def evidence(row, name, digest):
        path = (root / name).resolve()
        if (not path.is_relative_to(root) or
                hashlib.sha256(path.read_bytes()).hexdigest() != digest):
            raise ValueError(f'invalid December 14 {row["curve"]} evidence')
        return load(path)

    def checked_proof(row):
        proof = evidence(row, row['proof'], row['proof_sha256'])
        if (proof['curve_id'] != row['curve'] or
                proof['beacon']['round'] != report['round'] or
                proof['handle'] != 'jgajek' or
                row['native_verify'] != 'passed' or
                row['independent_ecdsa_audit'] != 'passed' or
                not row['accepted']):
            raise ValueError('invalid December 14 signed proof identity')
        audit(proof)
        return proof

    for row in report['results']:
        proof = checked_proof(row)
        outcome = evidence(row, row['outcome'], row['outcome_sha256'])
        receipt = outcome['receipt']['submission']
        if (receipt['id'] != row['site_proof_id'] or
                receipt['curveId'] != row['curve'] or
                receipt['round'] != report['round'] or
                receipt['solveMs'] != row['site_solve_ms'] or
                receipt['signatureHex'] != proof['signature_hex'] or
                outcome['status'] != 'accepted-outside-record'):
            raise ValueError('invalid December 14 sprint site receipt')
    extra = report['additional_live_solve']
    proof = checked_proof(extra)
    receipt = evidence(extra, extra['receipt'], extra['receipt_sha256'])['submission']
    metrics = evidence(extra, extra['metrics'], extra['metrics_sha256'])
    if (extra['curve'] != 'ecdlp-80' or
            receipt['id'] != extra['site_proof_id'] or
            receipt['curveId'] != extra['curve'] or
            receipt['round'] != report['round'] or
            receipt['solveMs'] != extra['site_solve_ms'] or
            receipt['signatureHex'] != proof['signature_hex'] or
            not math.isclose(extra['online_complete_seconds'],
                             metrics['online_complete_seconds'], abs_tol=1e-6)):
        raise ValueError('invalid December 14 ECDLP-80 site receipt or timing')
    return report


def live_sprint_15_result():
    report = load(LIVE_SPRINT_15)
    root = LIVE_SPRINT_15.parent.resolve()
    if (report['schema'] != 'ecdlp-participant/actual-live-record-sprint/v1' or
            report['utc_date'] != '2026-12-15' or report['round'] != 34829812 or
            len(report['results']) != 5 or
            {row['curve'] for row in report['results']} !=
            {'ecdlp-36', 'ecdlp-52', 'ss-36', 'ss-52', 'ss-68'}):
        raise ValueError('invalid December 15 live sprint identity')
    log = (root / report['sprint_log']).resolve()
    # Git may materialize the archived LF text log with CRLF on Windows.
    if (not log.is_relative_to(root) or
            hashlib.sha256(log.read_bytes().replace(b'\r\n', b'\n')).hexdigest() !=
            report['sprint_log_sha256']):
        raise ValueError('invalid December 15 sprint log')
    for row in report['results']:
        files = {}
        for kind in ('proof', 'outcome'):
            path = (root / row[kind]).resolve()
            if (not path.is_relative_to(root) or
                    hashlib.sha256(path.read_bytes()).hexdigest() != row[f'{kind}_sha256']):
                raise ValueError(f'invalid December 15 {row["curve"]} {kind}')
            files[kind] = load(path)
        proof, outcome = files['proof'], files['outcome']
        receipt = outcome['receipt']['submission']
        if (proof['curve_id'] != row['curve'] or
                proof['beacon']['round'] != report['round'] or
                proof['compute_ms'] != row['proof_compute_ms'] or
                not 0.009 <= outcome['post_beacon_proof_seconds'] <= 0.027 or
                not 0.293 <= outcome['beacon_elapsed_seconds'] <= 0.295 or
                row['native_verify'] != 'passed' or
                row['independent_ecdsa_audit'] != 'passed' or
                not row['site_accepted'] or not outcome['receipt']['ok'] or
                outcome['status'] != 'accepted-outside-record' or
                (receipt['id'], receipt['curveId'], receipt['round'],
                 receipt['computeMs'], receipt['solveMs']) !=
                (row['site_proof_id'], row['curve'], report['round'],
                 row['proof_compute_ms'], row['site_solve_ms']) or
                (receipt['publicKeyHex'], receipt['signatureHex']) !=
                (proof['public_key_compressed'], proof['signature_hex'])):
            raise ValueError(f'invalid December 15 {row["curve"]} site receipt')
        audit(proof)
    return report


def daily_extra_15_result():
    report = load(DAILY_EXTRA_15)
    root = DAILY_EXTRA_15.parent.resolve()
    if (report['schema'] != 'ecdlp-participant/actual-daily-extra-solves/v1' or
            report['utc_date'] != '2026-12-15' or report['round'] != 34829812 or
            report['client_version'] != 'v0.7.26' or
            {row['curve'] for row in report['results']} != {'ecdlp-64', 'ecdlp-80'} or
            len(report['results']) != 2):
        raise ValueError('invalid December 15 daily extras identity')
    for row in report['results']:
        records = {}
        for kind in ('proof', 'receipt'):
            path = (root / row[kind]).resolve()
            if (not path.is_relative_to(root) or
                    hashlib.sha256(path.read_bytes()).hexdigest() != row[f'{kind}_sha256']):
                raise ValueError(f'invalid December 15 {row["curve"]} {kind}')
            records[kind] = load(path)
        proof = records['proof']
        receipt = records['receipt']
        submission = receipt['submission']
        if (not receipt['ok'] or not row['site_accepted'] or
                row['native_verify'] != 'passed' or
                row['independent_ecdsa_audit'] != 'passed' or
                (submission['id'], submission['curveId'], submission['round'],
                 submission['computeMs'], submission['solveMs']) !=
                (row['site_proof_id'], row['curve'], report['round'],
                 row['proof_compute_ms'], row['site_solve_ms']) or
                (submission['publicKeyHex'], submission['signatureHex']) !=
                (proof['public_key_compressed'], proof['signature_hex'])):
            raise ValueError(f'invalid December 15 {row["curve"]} receipt')
        audit(proof)
    return report


def ss128_nfs_signed_result(path, expected_date, expected_round, verifier_flag=None):
    report = load(path)
    root = path.parent.resolve()
    if (report['schema'] != 'ecdlp-participant/ss128-native-nfs-original-solve/v1' or
            report['curve'] != 'ss-128' or report['date_utc'] != expected_date or
            report['round'] != expected_round or report['threads'] != 8 or
            not report['native_verified'] or
            not report['independent_ecdsa_verified'] or not report['site_accepted'] or
            report['site_all_time_record'] or
            (verifier_flag is not None and not report.get(verifier_flag))):
        raise ValueError(f'invalid {expected_date} SS-128 result identity')
    files = {}
    for kind, digest in (('proof', 'proof_sha256'),
                         ('site_receipt', 'site_receipt_sha256')):
        path = (root / report[kind]).resolve()
        if (not path.is_relative_to(root) or
                hashlib.sha256(path.read_bytes()).hexdigest() != report[digest]):
            raise ValueError(f'invalid {expected_date} SS-128 {kind}')
        files[kind] = load(path)
    proof, receipt = files['proof'], files['site_receipt']
    submission = receipt['submission']
    if (not receipt['ok'] or
            (proof['curve_id'], proof['beacon']['round'], proof['threads'],
             proof['compute_ms']) !=
            (report['curve'], report['round'], report['threads'],
             report['proof_compute_ms']) or
            (submission['id'], submission['curveId'], submission['round'],
             submission['computeMs'], submission['solveMs'], submission['utcDate']) !=
            (report['site_proof_id'], report['curve'], report['round'],
             report['proof_compute_ms'], report['site_solve_ms'], expected_date) or
            (submission['publicKeyHex'], submission['signatureHex']) !=
            (proof['public_key_compressed'], proof['signature_hex'])):
        raise ValueError(f'invalid {expected_date} SS-128 proof and receipt')
    audit(proof)
    return report


def ss128_cache_only_result():
    report = load(SS128_CACHE)
    root = SS128_CACHE.parent.resolve()
    if (report['schema'] != 'ecdlp-participant/ss128-cache-only-matched-signed-solves/v1' or
            report['curve'] != 'ss-128' or report['threads'] != 8 or
            report['forest_max_nodes'] != 0 or len(report['cases']) != 2 or
            not report['generator_native_verified'] or
            not report['generator_tagged_v0_7_35_verified'] or
            not report['generator_independent_field_audit_verified']):
        raise ValueError('invalid SS-128 cache-only benchmark identity')

    def checked(key, digest):
        path = (root / report[key]).resolve()
        if (not path.is_relative_to(root) or
                hashlib.sha256(path.read_bytes()).hexdigest() != report[digest]):
            raise ValueError(f'invalid SS-128 cache-only {key}')
        return path

    plan = load(checked('forest_plan', 'forest_plan_file_sha256'))
    prepared = load(checked('prepare_log', 'prepare_log_sha256'))
    generator_path = checked('generator_proof', 'generator_proof_sha256')
    generator = load(generator_path)
    if (plan['limits']['max_nodes'] != 0 or
            plan['base_record_sha256'] != report['field_logs_sha256'] or
            not prepared['verified'] or
            prepared['base_record_sha256'] != report['field_logs_sha256'] or
            prepared['plan_sha256'] != report['forest_plan_sha256'] or
            audit_field_target(generator)['curve'] != 'ss-128'):
        raise ValueError('invalid SS-128 cache-only plan or generator')
    for key in ('generator_before_hash', 'generator_after_hash'):
        path = (root / report[key]).resolve()
        if (not path.is_relative_to(root) or
                path.read_text().strip().lower() != report['generator_proof_sha256']):
            raise ValueError('SS-128 generator changed across target runs')

    expected = [('2026-12-14', 34801012, False),
                ('2026-12-13', 34772212, True)]
    for row, (day, round_number, hit) in zip(report['cases'], expected):
        proof_path = (root / row['proof']).resolve()
        log_path = (root / row['stderr_log']).resolve()
        if (not proof_path.is_relative_to(root) or
                not log_path.is_relative_to(root) or
                hashlib.sha256(proof_path.read_bytes()).hexdigest() != row['proof_sha256'] or
                hashlib.sha256(log_path.read_bytes()).hexdigest() != row['stderr_log_sha256'] or
                (row['date_utc'], row['round'], row['generator_cache_hit']) !=
                (day, round_number, hit) or
                not row['native_verified'] or not row['tagged_v0_7_35_verified'] or
                not row['independent_ecdsa_verified']):
            raise ValueError(f'invalid SS-128 cache-only {day} evidence')
        proof = load(proof_path)
        audit(proof)
        baseline_path = (root / row['baseline_audit']).resolve()
        if not baseline_path.is_relative_to(DOCS.resolve()):
            raise ValueError('SS-128 baseline escapes the document root')
        baseline = load(baseline_path)
        prior = load(baseline_path.parent / baseline['proof'])
        audit(prior)
        if (proof['curve_id'] != 'ss-128' or proof['beacon']['round'] != round_number or
                proof['compute_ms'] != row['compute_ms'] or proof['threads'] != report['threads'] or
                (proof['public_key_compressed'], proof['message']) !=
                (prior['public_key_compressed'], prior['message']) or
                (baseline['proof_compute_ms'], baseline['site_proof_id']) !=
                (row['baseline_compute_ms'], row['prior_site_proof_id'])):
            raise ValueError(f'cache-only and baseline targets differ for {day}')
        telemetry = json.loads(log_path.read_text().split('Curve-log search: ', 1)[1])
        if (telemetry['field_logs_sha256'] != report['field_logs_sha256'] or
                telemetry['trials'] != row['smooth_lift_trials'] or
                (telemetry['trials'][0] == 0) != hit):
            raise ValueError(f'invalid SS-128 cache-hit telemetry for {day}')
    daily = report['daily_offline']
    daily_files = {}
    for kind in ('config', 'proof', 'stderr_log', 'stdout_log'):
        path = (root / daily[kind]).resolve()
        if (not path.is_relative_to(root) or
                hashlib.sha256(path.read_bytes()).hexdigest() != daily[f'{kind}_sha256']):
            raise ValueError(f'invalid SS-128 offline daily {kind}')
        daily_files[kind] = path
    config = load(daily_files['config'])
    proof = load(daily_files['proof'])
    audit(proof)
    first = load(root / report['cases'][0]['proof'])
    telemetry = json.loads(daily_files['stderr_log'].read_text().split('Curve-log search: ', 1)[1])
    if (daily['date_utc'] != '2026-12-14' or daily['round'] != 34801012 or
            daily['submit'] or config['submit'] or config['curves'] != ['ss-128'] or
            not config['field_logs']['ss-128']['descent_directory'].replace('\\', '/').endswith('/forest') or
            (proof['curve_id'], proof['beacon']['round'], proof['compute_ms']) !=
            ('ss-128', daily['round'], daily['compute_ms']) or
            (proof['public_key_compressed'], proof['message']) !=
            (first['public_key_compressed'], first['message']) or
            telemetry['field_logs_sha256'] != report['field_logs_sha256'] or
            telemetry['trials'] != daily['smooth_lift_trials'] or
            daily['smooth_lift_trials'] != [0, 0] or
            not daily['native_verified'] or not daily['tagged_v0_7_35_verified'] or
            not daily['independent_ecdsa_verified']):
        raise ValueError('invalid SS-128 offline daily cache-hit evidence')
    return report


def ss128_preload_result():
    report = load(SS128_PRELOAD)
    root = SS128_PRELOAD.parent.resolve()
    if (report['schema'] != 'ecdlp-participant/ss128-prebeacon-signed-validation/v1' or
            (report['curve'], report['date_utc'], report['round'], report['threads']) !=
            ('ss-128', '2026-12-14', 34801012, 8) or
            report['released_verifier'] != 'v0.7.36' or report['submitted'] or
            not report['beacon_from_signed_offline_fixture'] or
            not report['preload_started_before_beacon_read'] or
            not report['native_verified'] or not report['released_v0_7_36_verified'] or
            not report['independent_ecdsa_verified']):
        raise ValueError('invalid SS-128 pre-beacon result identity')
    files = {}
    for kind in ('proof', 'stdout_log', 'stderr_log'):
        path = (root / report[kind]).resolve()
        if (not path.is_relative_to(root) or
                hashlib.sha256(path.read_bytes()).hexdigest() != report[f'{kind}_sha256']):
            raise ValueError(f'invalid SS-128 pre-beacon {kind}')
        files[kind] = path
    proof = load(files['proof'])
    audit(proof)
    prior_path = (root / report['baseline_proof']).resolve()
    baseline_path = (root / report['baseline_audit']).resolve()
    if not prior_path.is_relative_to(DOCS.resolve()) or not baseline_path.is_relative_to(DOCS.resolve()):
        raise ValueError('SS-128 pre-beacon baseline escapes document root')
    prior = load(prior_path)
    audit(prior)
    baseline = load(baseline_path)
    daily = baseline['daily_offline']
    stderr = files['stderr_log'].read_text()
    stdout = files['stdout_log'].read_text()
    stages = {}
    for line in stderr.splitlines():
        if line.startswith('Field-log replay ') and ': ' in line:
            name, duration = line.rsplit(': ', 1)
            if not duration.endswith(' ms'):
                raise ValueError('invalid SS-128 pre-beacon timing line')
            stages[name] = int(duration[:-3])
    telemetry = json.loads(stderr.split('Curve-log search: ', 1)[1])
    if ((proof['curve_id'], proof['beacon']['round'], proof['threads'], proof['compute_ms']) !=
            (report['curve'], report['round'], report['threads'], report['post_beacon_compute_ms']) or
            (proof['public_key_compressed'], proof['message'], proof['signature_hex']) !=
            (prior['public_key_compressed'], prior['message'], prior['signature_hex']) or
            prior['compute_ms'] != daily['compute_ms'] or
            prior['compute_ms'] != report['baseline_compute_ms'] or
            stages.get('Field-log replay total') != report['certified_replay_ms'] or
            stages.get('Field-log replay rank certificate') != report['rank_replay_ms'] or
            not 0 < report['rank_replay_ms'] < report['certified_replay_ms'] < report['wall_ms'] or
            report['wall_ms'] < report['certified_replay_ms'] + proof['compute_ms'] or
            telemetry['field_logs_sha256'] != report['field_logs_sha256'] or
            telemetry['trials'] != report['smooth_lift_trials'] or
            report['smooth_lift_trials'] != [0, 0] or
            f'({proof["compute_ms"] / 1000:.3f}s,' not in stdout):
        raise ValueError('invalid SS-128 pre-beacon proof or telemetry')
    return report


def ss128_threads_result():
    report = load(SS128_THREADS)
    root = SS128_THREADS.parent.resolve()
    if (report['schema'] != 'ecdlp-participant/ss128-thread-sweep-signed-solves/v1' or
            (report['curve'], report['date_utc'], report['round']) !=
            ('ss-128', '2026-12-14', 34801012) or
            report['binary_sha256'] !=
            '3af37e143534d69a21a19f5f315c07ade72dae72e722f0a3b3a88a72c7bc02be' or
            report['field_logs_sha256'] !=
            '59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283' or
            report['submitted'] or not report['all_signatures_equal'] or
            [row['threads'] for row in report['results']] != [8, 12, 16, 20, 24, 32]):
        raise ValueError('invalid SS-128 thread sweep identity')
    identities = set()
    for row in report['results']:
        files = {}
        for kind in ('proof', 'stdout', 'stderr'):
            path = (root / row[kind]).resolve()
            if (not path.is_relative_to(root) or
                    hashlib.sha256(path.read_bytes()).hexdigest() != row[f'{kind}_sha256']):
                raise ValueError(f'invalid SS-128 thread sweep {kind}')
            files[kind] = path
        proof = load(files['proof'])
        audit(proof)
        stderr = files['stderr'].read_text()
        stdout = files['stdout'].read_text()
        telemetry = json.loads(stderr.split('Curve-log search: ', 1)[1])
        if ((proof['curve_id'], proof['beacon']['round'], proof['threads'],
             proof['compute_ms'], proof['handle'], proof['message']) !=
                ('ss-128', 34801012, row['threads'], row['post_preload_compute_ms'],
                 'jgajek', 'ecdlp.live|v1|ss-128|34801012|jgajek') or
                telemetry['field_logs_sha256'] != report['field_logs_sha256'] or
                telemetry['trials'] != [0, 0] or
                row['wall_ms'] <= proof['compute_ms'] or
                f'({proof["compute_ms"] / 1000:.3f}s,' not in stdout):
            raise ValueError('invalid SS-128 thread sweep signed solve or telemetry')
        identities.add((proof['public_key_compressed'], proof['signature_hex']))
    if len(identities) != 1:
        raise ValueError('SS-128 thread sweep proofs differ in target or signature')
    return report


def ss128_fresh_result():
    report = load(SS128_FRESH)
    root = SS128_FRESH.parent.resolve()
    if (report['schema'] != 'ecdlp-participant/ss128-isolated-fresh-target-thread-solves/v1' or
            (report['curve'], report['date_utc'], report['round']) !=
            ('ss-128', '2026-12-15', 34829812) or
            report['binary_sha256'] !=
            '3af37e143534d69a21a19f5f315c07ade72dae72e722f0a3b3a88a72c7bc02be' or
            report['field_logs_sha256'] !=
            '59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283' or
            report['initial_forest_plan_sha256'] !=
            '4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f' or
            report['initial_generator_cache_sha256'] !=
            '23c5f097b18216d35b1c7938008ef51381aea3e05a92d869d524f5d84cc2f56b' or
            report['initial_forest_files'] !=
            ['forest.json', 'field-results/generator.json'] or
            report['run_script_sha256'] !=
            '027140086878116dc444ecd5c4ad0071d0907234032904d40093335c6c4093e9' or
            report['same_target_as_submitted_proof'] != 3357 or
            not report['same_target_and_signature'] or report['submitted'] or
            [row['threads'] for row in report['results']] != [16, 20]):
        raise ValueError('invalid isolated SS-128 fresh-target comparison identity')
    script = (root / report['run_script']).resolve()
    if (not script.is_relative_to(root) or
            hashlib.sha256(script.read_bytes()).hexdigest() != report['run_script_sha256']):
        raise ValueError('invalid isolated SS-128 run script')
    original_report = load(SS128_NFS_15)
    if (original_report['site_proof_id'] != report['same_target_as_submitted_proof'] or
            not original_report['site_accepted']):
        raise ValueError('isolated SS-128 comparison lacks its accepted reference proof')
    original = load(SS128_NFS_15.parent / original_report['proof'])
    audit(original)
    signatures = {(original['public_key_compressed'], original['signature_hex'])}
    progress_keys = set()
    for row in report['results']:
        files = {}
        for kind in ('proof', 'stdout', 'stderr', 'shift_progress'):
            path = (root / row[kind]).resolve()
            if (not path.is_relative_to(root) or
                    hashlib.sha256(path.read_bytes()).hexdigest() != row[f'{kind}_sha256']):
                raise ValueError(f'invalid isolated SS-128 {kind}')
            files[kind] = path
        proof = load(files['proof'])
        audit(proof)
        telemetry = json.loads(files['stderr'].read_text().split('Curve-log search: ', 1)[1])
        progress = load(files['shift_progress'])
        if ((proof['curve_id'], proof['beacon']['round'], proof['threads'],
             proof['compute_ms'], proof['handle'], proof['message']) !=
                ('ss-128', 34829812, row['threads'], row['post_preload_compute_ms'],
                 'jgajek', 'ecdlp.live|v1|ss-128|34829812|jgajek') or
                telemetry['field_logs_sha256'] != report['field_logs_sha256'] or
                telemetry['trials'] != row['smooth_lift_trials'] or
                row['smooth_lift_trials'][0] != 0 or
                row['smooth_lift_trials'][1] <= 0 or
                progress['schema'] != 'ecdlp-participant/field-shift-progress/v2' or
                progress['workers'] != row['threads'] or
                len(progress['completed']) != row['threads'] or
                sum(progress['completed']) <= 0 or progress['partials'] or
                not row['post_preload_compute_ms'] < row['wall_ms'] or
                f'({proof["compute_ms"] / 1000:.3f}s,' not in files['stdout'].read_text()):
            raise ValueError('invalid isolated SS-128 signed solve or target-search telemetry')
        signatures.add((proof['public_key_compressed'], proof['signature_hex']))
        progress_keys.add(progress['key'])
    if len(signatures) != 1 or len(progress_keys) != 1:
        raise ValueError('isolated SS-128 solves differ in signed target or progress key')
    return report


def ss128_recursive_result(fresh):
    report = load(SS128_RECURSIVE)
    root = SS128_RECURSIVE.parent.resolve()
    if (report['schema'] != 'ecdlp-participant/ss128-recursive-pilot-solve/v1' or
            (report['curve'], report['date_utc'], report['round'], report['threads']) !=
            ('ss-128', '2026-12-15', 34829812, 16) or
            report['binary_sha256'] != fresh['binary_sha256'] or
            report['field_logs_sha256'] != fresh['field_logs_sha256'] or
            report['generator_cache_sha256'] != fresh['initial_generator_cache_sha256'] or
            report['max_nodes'] != report['registered_nodes'] or
            report['max_nodes'] != 8 or report['certified_extension_published'] or
            report['submitted'] or not report['same_target_signature_as_baseline'] or
            report['run_script'] != 'run.ps1' or report['proof'] != 'proof.json'):
        raise ValueError('invalid recursive SS-128 pilot identity')
    expected_files = {'proof.json', 'run.ps1', 'prepare-stdout.log',
                      'solve-stdout.log', 'solve-stderr.log', 'verify-stdout.log',
                      'prepare-ms.txt', 'solve-ms.txt', 'exit-code.txt',
                      'forest.json.gz', 'nodes.json', 'shift-progress.json'}
    if set(report['files_sha256']) != expected_files:
        raise ValueError('incomplete recursive SS-128 pilot archive')
    for name, expected in report['files_sha256'].items():
        path = (root / name).resolve()
        if (not path.is_relative_to(root) or
                hashlib.sha256(path.read_bytes()).hexdigest() != expected):
            raise ValueError(f'invalid recursive SS-128 file {name}')
    forest_bytes = gzip.decompress((root / 'forest.json.gz').read_bytes())
    if (hashlib.sha256(forest_bytes).hexdigest() != report['forest_file_sha256'] or
            int((root / 'prepare-ms.txt').read_text()) != report['preparation_wall_ms'] or
            int((root / 'solve-ms.txt').read_text()) != report['solve_wall_ms'] or
            int((root / 'exit-code.txt').read_text()) != 0):
        raise ValueError('invalid recursive SS-128 process result')
    plan = json.loads(forest_bytes)
    prepared = load(root / 'prepare-stdout.log')
    nodes = load(root / 'nodes.json')
    progress = load(root / 'shift-progress.json')
    if (plan['schema'] != 'ecdlp-participant/recursive-field-descent/v1' or
            plan['base_record_sha256'] != report['field_logs_sha256'] or
            plan['limits'] != {'max_nodes': 8, 'max_depth': 6, 'rows_per_node': 32} or
            plan['collection']['cofactor_work'] != 20000 or
            not prepared['verified'] or prepared['complete_nfs'] or
            prepared['base_record_sha256'] != report['field_logs_sha256'] or
            prepared['plan_sha256'] != report['forest_plan_sha256'] or
            nodes['schema'] != 'ecdlp-participant/recursive-field-jobs/v1' or
            nodes['plan_sha256'] != report['forest_plan_sha256'] or
            len(nodes['nodes']) != report['registered_nodes'] or
            len({node['id'] for node in nodes['nodes']}) != report['registered_nodes'] or
            progress['schema'] != 'ecdlp-participant/field-shift-progress/v2' or
            progress['workers'] != 16 or len(progress['completed']) != 16 or
            sum(progress['completed']) <= 0):
        raise ValueError('invalid recursive SS-128 forest or search progress')
    proof = load(root / report['proof'])
    audit(proof)
    baseline_row = next(row for row in fresh['results'] if row['threads'] == 16)
    baseline_path = (SS128_FRESH.parent / baseline_row['proof']).resolve()
    baseline = load(baseline_path)
    audit(baseline)
    telemetry = json.loads((root / 'solve-stderr.log').read_text().split('Curve-log search: ', 1)[1])
    if ((proof['curve_id'], proof['beacon']['round'], proof['handle'],
         proof['threads'], proof['compute_ms'], proof['message']) !=
            ('ss-128', 34829812, 'jgajek', 16, report['proof_compute_ms'],
             'ecdlp.live|v1|ss-128|34829812|jgajek') or
            (proof['public_key_compressed'], proof['signature_hex']) !=
            (baseline['public_key_compressed'], baseline['signature_hex']) or
            report['baseline_proof'] != '../ss128-fresh-target-2026-12-15/' + baseline_row['proof'] or
            report['baseline_solve_wall_ms'] != baseline_row['wall_ms'] or
            report['baseline_smooth_lift_trials'] != baseline_row['smooth_lift_trials'] or
            telemetry['field_logs_sha256'] != report['field_logs_sha256'] or
            telemetry['trials'] != report['smooth_lift_trials'] or
            report['smooth_lift_trials'][0] != 0 or
            report['smooth_lift_trials'][1] <= 0 or
            report['solve_wall_ms'] <= report['baseline_solve_wall_ms'] or
            f'({proof["compute_ms"] / 1000:.3f}s,' not in (root / 'solve-stdout.log').read_text() or
            'Valid: daily beacon, derived public key, handle-bound signature.' not in
            (root / 'verify-stdout.log').read_text()):
        raise ValueError('invalid recursive SS-128 signed solve comparison')
    return report


def main():
    auto = verified_rows(load(AUTO))
    methods = verified_rows(load(METHODS))
    gpu = verified_rows(load(GPU))
    site = load(SITE)
    verify_site_snapshot(site)
    site14 = load(SITE_14)
    live14 = live_sprint_14_result()
    live15 = live_sprint_15_result()
    live15_outcomes = [load(LIVE_SPRINT_15.parent / row['outcome']) for row in live15['results']]
    post_beacon_ms = [row['post_beacon_proof_seconds'] * 1000 for row in live15_outcomes]
    beacon_ms = statistics.median(row['beacon_elapsed_seconds'] * 1000 for row in live15_outcomes)
    daily15 = daily_extra_15_result()
    ss128_nfs15 = ss128_nfs_signed_result(SS128_NFS_15, '2026-12-15', 34829812,
                                           'tagged_v0_7_31_verified')
    ss128_nfs13 = ss128_nfs_signed_result(SS128_NFS_13, '2026-12-13', 34772212)
    ss128_cache = ss128_cache_only_result()
    ss128_cache_by_day = {row['date_utc']: row for row in ss128_cache['cases']}
    ss128_preload = ss128_preload_result()
    ss128_threads = ss128_threads_result()
    ss128_threads_by_count = {row['threads']: row for row in ss128_threads['results']}
    ss128_fresh = ss128_fresh_result()
    ss128_fresh_by_count = {row['threads']: row for row in ss128_fresh['results']}
    ss128_recursive = ss128_recursive_result(ss128_fresh)
    ss128_batch = verify_ss128_batch(load(SS128_BATCH))
    ss128_nfs = load(SS128_NFS)
    if (ss128_nfs['curve'] != 'ss-128' or
            ss128_nfs['schema'] != 'ecdlp-participant/ss128-native-nfs-original-solve/v1' or
            not ss128_nfs['native_verified'] or
            not ss128_nfs['tagged_v0_7_31_verified'] or
            not ss128_nfs['independent_ecdsa_verified'] or
            not ss128_nfs['site_accepted']):
        raise ValueError('invalid December 14 SS-128 evidence')
    cpu80_auto = load(CPU80_AUTO)
    if (cpu80_auto['curve'] != 'ecdlp-80' or cpu80_auto['date'] != '2026-12-14' or
            cpu80_auto['backend'] != 'auto' or not cpu80_auto['native_verified'] or
            not cpu80_auto['independent_ecdsa_verified']):
        raise ValueError('invalid December 14 ECDLP-80 CPU evidence')
    bsgs_cold = bsgs_rows(BSGS_COLD, '827d97f979fefe53cb30bb68786314111e2724811609b12411934afae931ddff', 'fresh_process_wall_seconds')
    bsgs_prepared = bsgs_rows(BSGS_PREPARED, 'aaff67cf798ea6ffff1a815d210620656c4dea5788760e8df9e4b8035176c917', 'online_complete_seconds')
    precomp = precomp_rows()
    precomp_online = statistics.median(row['online_complete_seconds'] for row in precomp)
    precomp_setup = precomp[0]['preparation_seconds']
    precomp_small = precomp_small_rows()
    precomp_small_online = {curve: statistics.median(row['online_complete_seconds'] for row in precomp_small if row['curve'] == curve)
                            for curve in ('ecdlp-36', 'ss-36', 'ecdlp-52', 'ss-52')}
    precomp_small_setup = {curve: next(row['preparation_seconds'] for row in precomp_small if row['curve'] == curve)
                           for curve in precomp_small_online}
    cuda_l2 = cuda_l2_rows()
    cuda96 = cuda96_result()
    ss68 = ss68_result()
    ss68_cpu = ss68_cpu_results()
    ss68_prepared = ss68_prepared_result()
    ss68_tuning, ss68_threads = ss68_thread_sweep()
    ecdlp64_table28 = load(ECDLP64_TABLE28)
    if ecdlp64_table28['schema'] != 'ecdlp-participant/ecdlp64-precomp-actual-solve-tuning/v1':
        raise ValueError('invalid ECDLP-64 table-28 evidence')
    ss68_table26 = next(v for v in ss68_tuning['variants'] if v['table_bits'] == 26)
    ss68_table28 = next(v for v in ss68_tuning['variants'] if v['table_bits'] == 28)
    ss68_t65536 = next(v for v in ss68_threads['variants'] if v['gpu_threads'] == 65536)
    ss68_t131072 = next(v for v in ss68_threads['variants'] if v['gpu_threads'] == 131072)
    ss68_t29 = ss68_table29(ss68_t65536, ss68_threads['binary_sha256'])
    cpu64 = cpu64_matched()
    ss68_cpu_repeat = ss68_cpu_repeated()
    cpu80 = cpu80_result()
    cpu80_seeded = cpu80_seeded_result()
    cpu80_seeded_negation = cpu80_seeded_negation_result()
    cpu80_word_negation_matched = cpu80_word_negation_matched_result()
    cuda_l2_times = {curve: statistics.median(row['complete_wall_seconds'] for row in cuda_l2 if row['curve'] == curve)
                     for curve in CURVES}
    bsgs_curves = {'ecdlp-36', 'ss-36', 'ecdlp-52', 'ss-52'}
    if len(bsgs_cold) != 4 or {row['curve'] for row in bsgs_cold} != bsgs_curves or len(bsgs_prepared) != 36:
        raise ValueError('incomplete BSGS comparison')
    bsgs_fresh = {row['curve']: row['fresh_process_wall_seconds'] for row in bsgs_cold}
    bsgs_online = {}
    bsgs_setup = {}
    for curve in bsgs_curves:
        for threads in (32768, 65536, 131072):
            rows = [r for r in bsgs_prepared if r['curve'] == curve and r['gpu_threads'] == threads]
            if len(rows) != 3 or {r['date'] for r in rows} != DATES or any(not r['prepared_before_beacon'] for r in rows):
                raise ValueError('incomplete prepared BSGS signed-target sample')
            if threads == 32768:
                bsgs_online[curve] = statistics.median(r['online_complete_seconds'] for r in rows)
                bsgs_setup[curve] = rows[0]['preparation_seconds']
    site_date = date.fromisoformat(site['snapshot_utc_date'])
    if SITE.name != f'leaderboard-{site_date.isoformat()}.json' or len(site['curves']) != 42:
        raise ValueError('expected a 42-curve dated leaderboard snapshot')
    if len({c['id'] for c in site['curves']}) != 42:
        raise ValueError('duplicate site curve')
    if len(gpu) != 6 or {r['curve'] for r in gpu} != set(CURVES):
        raise ValueError('incomplete CUDA actual-solve record')
    gpu_by_curve = {r['curve']: r for r in gpu}
    for r in gpu:
        if r['status'] != 'verified-native' or not r['independent_ecdsa_verified']:
            raise ValueError('unverified CUDA solve')
    method_times = {}
    for curve, threads in THREADS.items():
        rows = [r for r in auto if r['curve'] == curve and r['threads'] == threads]
        if {r['date'] for r in rows} != DATES or len(rows) != 3:
            raise ValueError(f'incomplete auto sample: {curve}')
        method_times[(curve, 'auto')] = statistics.median(r['solve_wall_seconds'] for r in rows)
        choices = ('native', 'crandall', 'mov') if curve.startswith('ss-') else ('native', 'crandall')
        for method in choices:
            rows = [r for r in methods if r['curve'] == curve and r['backend'] == method]
            if {r['date'] for r in rows} != DATES or len(rows) != 3 or any(r['threads'] != threads for r in rows):
                raise ValueError(f'incomplete method sample: {curve}/{method}')
            method_times[(curve, method)] = statistics.median(r['solve_wall_seconds'] for r in rows)
    if len(methods) != 36:
        raise ValueError('unexpected method case count')

    site_by_id = {c['id']: c for c in site['curves']}
    if site14['snapshot_utc_date'] != '2026-12-14':
        raise ValueError('invalid historical December 14 leaderboard snapshot')
    site14_by_id = {c['id']: c for c in site14['curves']}
    intro = [
        '# Current actual-curve benchmarks', '',
        '**Reference machine:** Windows 11 x64, Intel Core i9-14900K (32 logical CPUs), one NVIDIA RTX 4090 (24 GiB). The original five-curve CPU and baseline CUDA rho comparisons use the exact published [v0.7.9 executable](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.9); SS-68 single-target CPU uses published v0.7.18; the newer matched ECDLP-64 and repeated SS-68 CPU comparisons use [v0.7.20](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.20). L2 CUDA rho, BSGS, earlier fixed-generator preprocessing, SS-68 CUDA rho and CPU word-negation, word-seeded and word-seeded-negation use explicitly identified development binaries. The 48-bit ECDLP-96 result uses tagged v0.7.13; the latest table-size and thread-count comparisons use tagged v0.7.19. Every timed case is a complete signed beacon-derived solve, checked by the native verifier and an independent curve/subgroup/signature audit. SS-68 examples before the site’s December 13 launch are retrospective, as noted below. Fresh-process timers include startup, beacon verification, target derivation, setup, search, signing and proof output. Prepared and checkpointed times are identified separately. The December 12 ECDLP-80 word-seeded proof was submitted as [site proof #3215](https://ecdlp.live/proof/3215), and the December 13 SS-68 proof as [#3251](https://ecdlp.live/proof/3251); other historical benchmark proofs were saved locally.', '',
        '## CPU algorithm versus CUDA comparison', '',
        'CPU and CUDA L2 cells are **median complete wall times across the same three daily targets, December 9–11 UTC**, except the marked CPU ECDLP-80 result, which is one complete December 11 solve. The published CUDA rho and development BSGS columns are **one complete December 11 UTC solve per curve** at 32,768 GPU threads. All fresh CUDA paths include process startup; BSGS also includes its public-table preparation. Client versions, sample sizes, caches and random-walk luck differ; these are observed comparisons, not a future solve-time guarantee.', '',
        '| Curve | CPU `auto` | CPU `native` | CPU `crandall` | CPU `mov` | CUDA rho v0.7.9 | CUDA rho L2 (dev) | CUDA BSGS (dev) | CPU threads |',
        '| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |',
    ]
    live14_lines = [
        '## December 14 live solves: six sprint proofs and ECDLP-80', '',
        'The tagged v0.7.20 Windows CUDA executable prepared ECDLP-64, SS-68 and four BSGS tables before the signed midnight beacon. It completed and directly submitted all six original daily challenges from the RTX 4090 workstation. Each saved proof passed the same release verifier and an independent ECDSA/curve audit. The [proofs, site receipts, executable hash and audited result](benchmarks/record-sprint-2026-12-14/audited-results.json) are archived. Public preparation is separate from the local beacon-to-proof interval; the official site clock measures midnight-to-submission arrival. One solve per curve is an observation, not an algorithm median.', '',
        '| Curve | CUDA method | Public setup | Local proof ready | Site accepted | All-time record at snapshot |',
        '| --- | --- | ---: | ---: | ---: | ---: |',
    ]
    for row in live14['results']:
        method = 'BSGS' if row['backend'] == 'cuda-bsgs' else 'Fixed generator'
        record = site14_by_id[row['curve']]['record']
        record_link = (f'[{record["solve_ms"]} ms, {record["handle"]}]'
                       f'(https://ecdlp.live/proof/{record["proof_id"]})')
        live14_lines.append(
            f'| `{row["curve"]}` | {method} | {seconds(row["preparation_seconds"])} | '
            f'{row["local_ready_ms"]} ms | '
            f'[{row["site_solve_ms"]} ms, #{row["site_proof_id"]}]'
            f'(https://ecdlp.live/proof/{row["site_proof_id"]}) | {record_link} |'
        )
    extra = live14['additional_live_solve']
    live14_lines += ['',
        'The SS-68 site result was 6 ms outside the standing all-time record. Receipt-time daily ranks and first-blood flags can change as earlier submissions are verified, so this record uses accepted proof IDs and the archived all-time leaderboard snapshot rather than claiming a lasting daily rank.', '',
        f'After the sprint, tagged {extra["client_version"]} prepared a 2²⁹-endpoint ECDLP-80 generator table on the same RTX 4090 and solved the original signed daily target. Public preparation took {seconds(extra["preparation_seconds"])}; the complete signed-beacon-read-to-saved-proof interval after preparation took {seconds(extra["online_complete_seconds"])}. The site accepted [proof #{extra["site_proof_id"]}](https://ecdlp.live/proof/{extra["site_proof_id"]}) at {extra["site_solve_ms"] / 1000:,.3f} s after midnight. The [proof, receipt and timing record](benchmarks/record-sprint-2026-12-14/audited-results.json) passed the released verifier and independent ECDSA audit. It is one complete solve, not a median, and the public table was built after midnight; its online interval must not be mistaken for the full session or the site clock. The standing [0.385 s ECDLP-80 record](https://ecdlp.live/proof/2914) remains credited to rossng.', '',
    ]
    live15_lines = [
        '## December 15 live sprint: five accepted CUDA proofs', '',
        'The tagged v0.7.31 CUDA executable prepared four small-curve BSGS tables and an SS-68 fixed-generator table before the signed midnight beacon. It solved and directly submitted five original daily targets on the RTX 4090 workstation. Every archived proof passed the released native verifier and an independent curve/ECDSA audit; each matches its site receipt. The [proofs, outcomes, executable hash and audited result](benchmarks/record-sprint-2026-12-15/audited-results.json) are archived. The site clock includes submission arrival, while local proof-ready time starts at the signed beacon. These are five same-round observations, not method medians.', '',
        '| Curve | CUDA method | Local proof ready | Site accepted |',
        '| --- | --- | ---: | ---: |',
    ]
    for row in live15['results']:
        method = 'BSGS' if row['backend'] == 'cuda-bsgs' else 'Fixed generator'
        live15_lines.append(
            f'| `{row["curve"]}` | {method} | {row["local_ready_ms"]} ms | '
            f'[{row["site_solve_ms"]} ms, #{row["site_proof_id"]}]'
            f'(https://ecdlp.live/proof/{row["site_proof_id"]}) |'
        )
    live15_lines += ['',
        f'The verified-beacon-to-durable-proof interval was {min(post_beacon_ms):.1f}–{max(post_beacon_ms):.1f} ms. Beacon acquisition took {beacon_ms:.1f} ms, the main measured local delay. The additional signed site feed in v0.7.34 is an unmeasured attempt to shorten it.',
        '']
    live15_lines += [
        'The persistent CUDA daily runner then completed two more original signed December 15 targets on the same workstation, using tagged v0.7.26 CUDA rho. Both [proofs and accepted site receipts](benchmarks/daily-extra-2026-12-15/audited-results.json) passed the native verifier and an independent ECDSA/curve audit. These later site times include the delay after midnight and are distinct from native solve timers. Neither set an all-time record.', '',
        '| Additional curve | Native solve timer | Site accepted |',
        '| --- | ---: | ---: |',
    ]
    for row in daily15['results']:
        live15_lines.append(
            f'| `{row["curve"]}` | {seconds(row["proof_compute_ms"] / 1000)} | '
            f'[{seconds(row["site_solve_ms"] / 1000)}, #{row["site_proof_id"]}]'
            f'(https://ecdlp.live/proof/{row["site_proof_id"]}) |'
        )
    live15_lines += ['']
    live15_lines += [
        f'The same certified SS-128 factor-base logs supported a second original signed target on December 15. A bounded eight-thread native CPU smooth-lift search found a proof in {seconds(ss128_nfs15["proof_compute_ms"] / 1000)} of target-run time, including log replay; the earlier relation and linear-algebra campaign is excluded. The site accepted [proof #{ss128_nfs15["site_proof_id"]}](https://ecdlp.live/proof/{ss128_nfs15["site_proof_id"]}) at {seconds(ss128_nfs15["site_solve_ms"] / 1000)} after midnight. The [proof, receipt, binary hash and independent audit record](benchmarks/ss128-nfs-2026-12-15/audited-result.json) are retained.', '',
        f'The tagged v0.7.35 executable recovered a third original signed SS-128 target, from December 13, in {seconds(ss128_nfs13["proof_compute_ms"] / 1000)} of native target-run time with eight CPU threads. The released verifier and an independent ECDSA audit passed. The site accepted the later submission as [proof #{ss128_nfs13["site_proof_id"]}](https://ecdlp.live/proof/{ss128_nfs13["site_proof_id"]}), {seconds(ss128_nfs13["site_solve_ms"] / 1000)} after the round\'s midnight anchor. The [proof, site receipt, exact binary hash and trial counts](benchmarks/ss128-nfs-2026-12-13/audited-result.json) are archived. All three target runs reuse the same earlier field-log campaign, whose cost is excluded. They show repeatable recovery from certified logs, but do not establish a general descent method or a representative solve-time distribution.', '',
        '### SS-128 CPU generator-cache comparison', '',
        'The development zero-node workspace saved exact, independently checked field answers while preserving the parallel large-field search. Two original signed targets were solved again with the same certified log bundle and eight CPU threads. Both new proofs passed the tagged verifier and independent ECDSA audit; the generator certificate passed native and independent field audits. These are repeated historical targets, so the new proofs were not submitted again. [Proofs, generator certificate, plan and telemetry](benchmarks/ss128-cache-only-2026-12-15/audited-result.json) bind the observations to the exact development executable.', '',
        '| Signed target | Uncached native target run | Cache-only native target run | Generator trials, old → new | Target trials, old → new |',
        '| --- | ---: | ---: | ---: | ---: |',
        f'| December 14 | {seconds(ss128_cache_by_day["2026-12-14"]["baseline_compute_ms"] / 1000)} | {seconds(ss128_cache_by_day["2026-12-14"]["compute_ms"] / 1000)} | 1,682 → {ss128_cache_by_day["2026-12-14"]["smooth_lift_trials"][0]:,} | 145,559 → {ss128_cache_by_day["2026-12-14"]["smooth_lift_trials"][1]:,} |',
        f'| December 13 | {seconds(ss128_cache_by_day["2026-12-13"]["baseline_compute_ms"] / 1000)} | {seconds(ss128_cache_by_day["2026-12-13"]["compute_ms"] / 1000)} | 1,634,541 → {ss128_cache_by_day["2026-12-13"]["smooth_lift_trials"][0]:,} | 1,162,770 → {ss128_cache_by_day["2026-12-13"]["smooth_lift_trials"][1]:,} |', '',
        f'The December 14 run populated the cache; its timing was effectively unchanged. On the December 13 target, the generator answer was a verified cache hit and the native target run saved 948.200 s in this one paired observation. An offline daily run then reproduced the signed December 14 proof with both field answers cached, using zero search trials but still taking {seconds(ss128_cache["daily_offline"]["compute_ms"] / 1000)} for certified-log replay and proof creation. Every target-run timer excludes the earlier factor-base-log campaign and the one-time zero-node workspace preparation. Different executable builds and randomized parallel scheduling limit any general speed claim.', '',
        f'An opt-in [pre-beacon SS-128 validation](benchmarks/ss128-preload-2026-12-15/audited-result.json) replayed the exact certified logs before reading the archived signed December 14 beacon. The same fully cached target and signature then produced a verified proof in {seconds(ss128_preload["post_beacon_compute_ms"] / 1000)} of post-beacon native compute time. Its complete wall time was {seconds(ss128_preload["wall_ms"] / 1000)}, including {seconds(ss128_preload["certified_replay_ms"] / 1000)} of prior certificate replay; rank replay accounted for {seconds(ss128_preload["rank_replay_ms"] / 1000)}. The published v0.7.36 verifier and independent ECDSA audit passed. This repeated historical target was not submitted and does not measure a live midnight result or reduce the total CPU work.', '',
        '### SS-128 CPU thread count with full signed solves', '',
        'The published v0.7.37 Windows CPU executable solved that **same archived, signed December 14 target** six more times, with both field answers already certified in the reusable cache. Each fresh child process replayed the full field-log certificate, read and verified the signed beacon, recovered the curve scalar, and wrote a handle-bound proof. All six proofs passed the released native verifier and independent ECDSA audit. The RTX 4090 continued a BN-96 search during these CPU runs. [Proofs, logs, hashes and exact timings](benchmarks/ss128-threads-2026-12-15/audited-results.json) are archived.', '',
        '| CPU threads | Complete child-process wall | Native compute after preload |',
        '| ---: | ---: | ---: |',
        *[f'| {row["threads"]} | {seconds(row["wall_ms"] / 1000)} | {seconds(row["post_preload_compute_ms"] / 1000)} |' for row in ss128_threads['results']], '',
        f'Sixteen threads was fastest in this one-target sweep and cut {seconds((ss128_threads_by_count[8]["wall_ms"] - ss128_threads_by_count[16]["wall_ms"]) / 1000)} from the eight-thread complete wall time. The 20-thread result was only {seconds((ss128_threads_by_count[20]["wall_ms"] - ss128_threads_by_count[16]["wall_ms"]) / 1000)} slower, so this sample does not distinguish those settings reliably. The certified-log construction happened earlier and is excluded from every row. Repeated deterministic answers and signatures make this a replay/thread-tuning comparison, not six independent daily targets or a representative speedup distribution. The December 16 SS-128 preloader and its daily fallback profile now use 16 threads; a live midnight result remains unmeasured.', '',
        '### SS-128 CPU thread count with a fresh target search', '',
        'For a different signed December 15 target, each v0.7.37 solve started with its **own** certified generator-only forest: the same field-log bundle, forest plan and generator answer, but no saved target answer or shift-progress state. The archived run script creates those forests separately. Both processes replayed the complete rank certificate before reading the archived beacon and then found the curve scalar through nonzero smooth-lift search. Both proofs reproduce the accepted target and signature of [site proof #3357](https://ecdlp.live/proof/3357), passed the released verifier and independent ECDSA audit, and were saved without duplicate submission. The [run script, proofs, search progress, logs and byte hashes](benchmarks/ss128-fresh-target-2026-12-15/audited-results.json) are retained.', '',
        '| CPU threads | Complete child-process wall | Native compute after preload | Target lift trials |',
        '| ---: | ---: | ---: | ---: |',
        *[f'| {row["threads"]} | {seconds(row["wall_ms"] / 1000)} | {seconds(row["post_preload_compute_ms"] / 1000)} | {row["smooth_lift_trials"][1]:,} |' for row in ss128_fresh['results']], '',
        f'Sixteen threads finished {seconds((ss128_fresh_by_count[20]["wall_ms"] - ss128_fresh_by_count[16]["wall_ms"]) / 1000)} earlier on this one target, but its walk also needed {ss128_fresh_by_count[20]["smooth_lift_trials"][1] - ss128_fresh_by_count[16]["smooth_lift_trials"][1]:,} fewer trials. The different search paths prevent attributing that wall-time gap to CPU throughput. An earlier sequential attempt reused the first run\'s target-answer cache and is excluded. These retrospective solves exclude the earlier field-log campaign, network delivery and site submission; they are not live midnight or population-wide performance estimates.', '',
        '### SS-128 bounded recursive descent comparison', '',
        'A separate v0.7.37 CPU run solved that same signed December 15 target with a fresh **eight-node recursive-descent forest** and the same certified generator answer. The forest registered all eight allowed ideal jobs, published no new certified log extension, and fell back to parallel smooth-lift search. The proof passed the native verifier and independent ECDSA audit; its target signature matches the zero-node baseline. [Proof, forest plan, node roster, search checkpoint, timings and hashes](benchmarks/ss128-recursive-pilot-2026-12-15/audited-result.json) are archived.', '',
        '| Same signed target, 16 CPU threads | Complete solve wall | Target lift trials |',
        '| --- | ---: | ---: |',
        f'| Zero-node closed-roster baseline | {seconds(ss128_recursive["baseline_solve_wall_ms"] / 1000)} | {ss128_recursive["baseline_smooth_lift_trials"][1]:,} |',
        f'| Eight-node recursive-descent pilot | {seconds(ss128_recursive["solve_wall_ms"] / 1000)} | {ss128_recursive["smooth_lift_trials"][1]:,} |', '',
        f'The pilot took {seconds((ss128_recursive["solve_wall_ms"] - ss128_recursive["baseline_solve_wall_ms"]) / 1000)} longer in this one pair and used {ss128_recursive["smooth_lift_trials"][1] - ss128_recursive["baseline_smooth_lift_trials"][1]:,} more target trials. Its separate forest preparation took {seconds(ss128_recursive["preparation_wall_ms"] / 1000)} and is excluded from both solve rows, as is the earlier field-log construction. This bounded setting did not improve this target, so the daily configuration remains the zero-node parallel search. Other forest sizes or targets could behave differently; this is a completed-solve comparison, not a general throughput measurement.', '',
        '### SS-128 batched smoothness screening on three signed targets', '',
        'The same 16-thread generator-only search was run with the released v0.7.37 baseline and a development binary that batches the norm smoothness screen for each shift. All six runs began from separate forests with the same certified logs and no saved target answer. Each proof passed native verification and an independent ECDSA audit, and each pair reproduces the corresponding accepted site signature. [Exact scripts, proofs, search checkpoints, telemetry, binary and file hashes](benchmarks/ss128-batch-smoothness-2026-12-15/audited-results.json) are archived.', '',
        '| Signed target | Baseline complete wall | Batch complete wall | Baseline trials/s | Batch trials/s |',
        '| --- | ---: | ---: | ---: | ---: |',
        *[f'| {row["date_utc"]} | {seconds(row["variants"]["baseline"]["wall_ms"] / 1000)} | {seconds(row["variants"]["batch"]["wall_ms"] / 1000)} | {row["variants"]["baseline"]["smooth_lift_trials"][1] * 1000 / row["variants"]["baseline"]["post_preload_compute_ms"]:,.1f} | {row["variants"]["batch"]["smooth_lift_trials"][1] * 1000 / row["variants"]["batch"]["post_preload_compute_ms"]:,.1f} |' for row in ss128_batch['runs']], '',
        'Candidate throughput rose by 2.06%, 2.45% and 2.37% on the three targets, respectively. Complete wall time improved on December 13 and 15 but regressed slightly on December 14. The different parallel search paths needed different trial counts, so complete wall time cannot isolate the screening cost. These are retrospective completed solves, excluding earlier certified-log construction and network submission; no duplicate proof was submitted.', '',
    ]
    ss128_line = ('The experimental native NFS path also solved the original signed December 14 SS-128 target on the workstation CPU with eight threads. Certified factor-base logs came from 73,626 filtered equations and a full-rank 52,067-column system; the native target search then found a smooth lift. The saved proof passed the development binary, tagged v0.7.31 and an independent curve/ECDSA audit, and the site accepted [proof #3314](https://ecdlp.live/proof/3314). Its 287.416-second native target-run timer includes precomputation replay but excludes the earlier relation campaign, linear algebra and log construction. The site reported 79,448.464 seconds from midnight UTC to arrival. The [proof, receipt and exact binary hash](benchmarks/ss128-nfs-2026-12-14/audited-result.json) are retained. This is one successful target solve using bounded smooth-lift search, not a measured general descent method or a claim to the standing [0.254-second record](https://ecdlp.live/proof/3276).')
    intro[4:4] = live14_lines + [ss128_line, ''] + live15_lines
    for curve in CURVES:
        values = [seconds(method_times[(curve, method)]) if (curve, method) in method_times else '—'
                  for method in ('auto', 'native', 'crandall', 'mov')]
        if curve == 'ecdlp-80':
            values[2] = seconds(cpu80['complete_wall_seconds']) + '†'
        values.append(seconds(gpu_by_curve[curve]['solve_wall_seconds']))
        values.append(seconds(cuda_l2_times[curve]))
        values.append(seconds(bsgs_fresh[curve]) if curve in bsgs_fresh else '—')
        intro.append(f'| `{curve}` | ' + ' | '.join(values) + f' | {20 if curve == "ecdlp-80" else THREADS.get(curve, "—")} |')
    intro += ['',
        '`auto` is the existing specialized CPU route on these small curves; `native` is batched fixed-width curve rho; `crandall` uses specialized small-prime arithmetic; `mov` maps the supersingular problem into an extension field and runs rho there. †The ECDLP-80 CPU word-negation result is [one audited original signed solve](benchmarks/cpu80-negation-2026-12-11/audited-result.json), not a three-day median. A dash means **no published full workstation solve for that method**, not zero work. `auto` has the lowest observed CPU median on four curves; `native` leads ECDLP-64 only in this older three-target sample. The newer matched seven-target ECDLP-64 comparison below favors `auto`. The CPU completed the 36- and 52-bit cases faster than the fresh CUDA processes in this sample.', '',
        'The [CPU thread sweep](benchmarks-2026-12-11-v0.7.9-workstation-cpu.md) retains 99 complete proofs and all worker counts. The [CPU method record](benchmarks-2026-12-11-v0.7.9-workstation-methods.md) retains 36 additional complete proofs. The [published CUDA record](benchmarks-2026-12-11-v0.7.9-cuda.md) retains six proofs. The [L2 CUDA record](benchmarks/cuda-l2-2026-12-11/audited-results.json) retains eighteen independently audited original signed proofs and exact executable/source hashes. All CUDA L2 cases were fresh processes with the waiting record client and its idle tables resident on the same workstation.', '',
        '### Matched ECDLP-64 CPU comparison, v0.7.20', '',
        'The same seven original signed daily targets from December 6–11 and 13 were each solved with the tagged v0.7.20 Windows CUDA executable on the CPU at 12 threads. The methods ran serially in fresh processes, alternating which ran first; a BN-96 CUDA search continued concurrently. These wall times include process startup, target derivation, solving, signing and proof output. All fourteen proofs passed the release verifier and an independent Python curve/ECDSA audit. The [individual proofs, process records and audited summary](benchmarks/cpu64-matched-2026-12-13/results.json) bind each time to the signed target and executable hash. Archived PowerShell run records use LF line endings for portable checkout; each row also retains its original workstation byte hash.', '',
        '| CPU method | Median complete wall, seven targets | Fastest | Slowest | Paired wins |',
        '| --- | ---: | ---: | ---: | ---: |',
        f'| `auto` | {seconds(cpu64["methods"]["auto"]["median_wall_seconds"])} | {seconds(cpu64["methods"]["auto"]["min_wall_seconds"])} | {seconds(cpu64["methods"]["auto"]["max_wall_seconds"])} | {cpu64["auto_faster_on_paired_targets"]}/7 |',
        f'| `native` | {seconds(cpu64["methods"]["native"]["median_wall_seconds"])} | {seconds(cpu64["methods"]["native"]["min_wall_seconds"])} | {seconds(cpu64["methods"]["native"]["max_wall_seconds"])} | {7 - cpu64["auto_faster_on_paired_targets"]}/7 |', '',
        'This sample favors the existing `auto` default on ECDLP-64. Random collision times can vary greatly, so it does not prove a fixed speed ratio. The earlier three-target v0.7.9 row above used different dates and a different binary; it remains useful historical evidence rather than a current route choice.', '',
        'The opt-in [ECDLP-80 CUDA negation-quotient result](benchmarks/cuda-negation-2026-12-13/audited-result.json) is one complete original signed December 13 solve on the same RTX 4090. It took 3,849.593 s of cumulative full-process wall time across three checkpointed attempts, with a BN-96 CUDA search running concurrently throughout. The saved proof passed the development client, published v0.7.19, and an independent Python ECDSA audit. A separate Python arithmetic audit checked 34 relations sampled from a checksum-verified 611,103-point intermediate checkpoint. The result is excluded from the median table above because the workload, date, and random walk differ. It does not establish a speedup over full-point L2 rho.', '',
        '## Prepared CUDA BSGS: complete online proofs', '',
        'These development measurements use 32,768 GPU threads and one curve per prepared client. Each cell is the median of three complete original signed daily targets, December 9–11. The contiguous online timer starts **after public table and fixed-point preparation, before reading the signed beacon file**, and ends after target derivation, solving, signing, full native verification and durable proof output. Setup is separate. These times exclude HTTP delivery and process startup and do not establish a prepared CPU/GPU ranking.', '',
        '| Curve | One-time preparation | Complete online proof | GPU threads |',
        '| --- | ---: | ---: | ---: |',
    ]
    for curve in CURVES:
        if curve in bsgs_online:
            intro.append(f'| `{curve}` | {seconds(bsgs_setup[curve])} | {bsgs_online[curve] * 1000:.3f} ms | 32,768 |')
    intro += ['',
        'The [BSGS development record](benchmarks-2026-12-11-cuda-bsgs.md) keeps all 40 audited cold/prepared proofs, exact source and executable hashes, the three thread configurations and setup costs. Each 52-bit table uses 3 GiB for keys and indices. No benchmark proof was submitted and no site record is claimed. A simultaneous record sprint has its own scheduling and network costs.', '',
        '## Prepared CUDA fixed-generator search', '',
        'The fixed-generator engine was measured on the same three original signed daily targets as BSGS, with 32,768 GPU threads. Each median spans beacon-file read through durable verified proof after public preparation. The 64-bit table used 2^29 distinguished endpoints and about 12 GiB of GPU memory; the smaller tables use less memory. All candidates were checked in the original curve group before signing.', '',
        '| Curve | Fixed-generator setup | Fixed-generator online median | BSGS online median |',
        '| --- | ---: | ---: | ---: |',
    ]
    for curve in ('ecdlp-36', 'ecdlp-52', 'ss-36', 'ss-52'):
        intro.append(f'| `{curve}` | {seconds(precomp_small_setup[curve])} | {precomp_small_online[curve] * 1000:.3f} ms | {bsgs_online[curve] * 1000:.3f} ms |')
    intro += [f'| `ecdlp-64` | {seconds(precomp_setup)} | {precomp_online * 1000:.3f} ms | — |', '',
        'The [twelve audited 36/52-bit proofs](benchmarks/precomp-small-2026-12-11/audited-results.json) and [three audited 64-bit proofs](benchmarks/precomp-64-2026-12-11/audited-results.json) retain individual timings, exact source/binary and proof hashes. A separate [SS-68 prepared sprint rehearsal](benchmarks/ss68-2026-12-13/prepared-audited-result.json) completed one original signed target with {setup} public setup and {online} beacon-file-to-proof online time; it is a single solve, not a median. These local intervals exclude beacon download and submission delivery; millisecond differences in small samples are not guaranteed future speedups or site records.'.format(setup=seconds(ss68_prepared['public_preparation_seconds']), online=f'{ss68_prepared["online_complete_seconds"] * 1000:.3f} ms'), '',
        'For the December 14 sprint, the published v0.7.19 executable solved the **same seven signed beacon-derived SS-68 targets** with two public table sizes while a BN-96 search ran on the same GPU. The site lists December 13 as [SS-68’s start date](https://ecdlp.live/api/overview), so December 6–11 are retrospective pre-launch targets; only December 13 was an active daily challenge. Every saved proof passed native verification on creation and an independent ECDSA/curve audit. [Individual times, proof hashes and audit output](benchmarks/ss68-precomp-tuning-2026-12-13/tuning.json) are retained; none of these repeat-target proofs was submitted.', '',
        '| SS-68 public table | Public setup | Median complete online proof, seven days | Slowest of seven |',
        '| --- | ---: | ---: | ---: |',
        f'| 2²⁶ endpoints, DP8 | {seconds(ss68_table26["preparation_seconds"])} | {ss68_table26["median_online_ms"]:.3f} ms | {ss68_table26["slowest_online_ms"]:.3f} ms |',
        f'| 2²⁸ endpoints, DP8 | {seconds(ss68_table28["preparation_seconds"])} | {ss68_table28["median_online_ms"]:.3f} ms | {ss68_table28["slowest_online_ms"]:.3f} ms |', '',
        'The [same seven signed SS-68 targets](benchmarks/ss68-thread-sweep-2026-12-13/results.json) were then solved with the tagged v0.7.19 binary at two larger GPU thread counts, keeping the 2²⁸-endpoint, DP8 table. All 14 new proofs passed the native verifier and an independent ECDSA/curve audit. The BN-96 quotient search shared the GPU; the variants ran sequentially.', '',
        '| SS-68 GPU threads | Public setup | Median complete online proof, seven days | Slowest of seven |',
        '| --- | ---: | ---: | ---: |',
        f'| 32,768 (prior run) | {seconds(ss68_table28["preparation_seconds"])} | {ss68_table28["median_online_ms"]:.3f} ms | {ss68_table28["slowest_online_ms"]:.3f} ms |',
        f'| 65,536 | {seconds(ss68_t65536["public_setup_seconds"])} | {ss68_t65536["median_online_ms"]:.3f} ms | {ss68_t65536["slowest_online_ms"]:.3f} ms |',
        f'| 131,072 | {seconds(ss68_t131072["public_setup_seconds"])} | {ss68_t131072["median_online_ms"]:.3f} ms | {ss68_t131072["slowest_online_ms"]:.3f} ms |', '',
        'A [2²⁹-endpoint run at 65,536 threads](benchmarks/ss68-table29-2026-12-13/results.json) solved the same seven signed targets with the same tagged executable. Its {setup} public setup yielded a {median:.3f} ms median and {slow:.3f} ms slowest complete online proof; all seven proofs passed native and independent verification. This is a small {difference:.3f} ms median difference from the table-28/65,536-thread run, and the 2²⁹ table needs about 12.88 GB, 6.44 GB more device storage than the 2²⁸ table. The December 14 sprint retains table 28 because the larger table cannot fit alongside its other two prepared CUDA processes during the measured co-residency setup.'.format(setup=seconds(ss68_t29['public_setup_seconds']), median=ss68_t29['median_online_ms'], slow=ss68_t29['slowest_online_ms'], difference=ss68_t65536['median_online_ms']-ss68_t29['median_online_ms']), '',
        'Each thread count changes the deterministic walk seeds, so this small sample mixes throughput with random-walk luck. The 65,536-thread configuration gave the best 2²⁸-table online median and is used for the December 14 SS-68 sprint. The 2²⁸ table needs at least 6.44 GB of device storage, so it is a conditional workstation tuning choice rather than a default for every GPU. A [seven-target ECDLP-64 table-28 run](benchmarks/ecdlp64-table28-2026-12-13/tuning.json) independently verified every proof with {setup} public setup, {median:.3f} ms median online time and {slow:.3f} ms slowest online time. This uses different dates and a different executable from the earlier table-29 comparison, so it does not establish that table-28 is faster for ECDLP-64. A [three-process RTX co-residency check](benchmarks/ss68-precomp-tuning-2026-12-13/co-residency.json) armed SS-68 table-28, ECDLP-64 table-28 and all four small-curve tables together with 2.4 GB free, while BN-96 was also active. The December 14 workstation runner uses those two table sizes; site timing still includes fresh beacon delivery and proof submission.'.format(setup=seconds(ecdlp64_table28['preparation_seconds']), median=ecdlp64_table28['median_online_ms'], slow=Decimal(str(ecdlp64_table28['slowest_online_ms'])).quantize(Decimal('0.001'), rounding=ROUND_HALF_UP)), '',
        'The [December 12 live sprint](benchmarks/record-sprint-2026-12-12/audited-results.json) completed five independently verified original daily proofs, saved without submission under the previous deadline policy. The [December 13 live sprint](benchmarks/record-sprint-2026-12-13/audited-results.json) completed five more at 269–299 ms local proof-ready time; all were independently verified and accepted by the site as #3238–#3242 after the sprint, with no all-time records. These clock-adjusted ready times include fresh-beacon delivery and are not directly comparable to the prepared local intervals above. The later site receipt times include manual submission delay.', '',
        '## 48-bit CUDA checkpointed solve', '',
        f'One original signed `ecdlp-96` target completed on the RTX 4090 with the tagged v0.7.13 CUDA executable: **{cuda96["cumulative_solver_elapsed_ms"] / 3_600_000:.3f} hours cumulative solver elapsed**, {cuda96["search_ops"]:,} group operations, 131,072 GPU threads and 28 distinguished-point bits. The [saved proof and audited result](benchmarks/cuda96-2026-12-11/audited-result.json) bind the target, exact executable hash, operation count and timing. The proof passed native verification on the workstation and again locally, plus an independent ECDSA/curve audit.', '',
        'The elapsed value comes from the proof’s `compute_ms` across resumed checkpoint sessions; it includes solver setup and checkpoint work. It is one observed target, not a median, a fresh-process wall time or the site’s midnight-to-submission time. The historical proof was not submitted: the site already had a December 11 solve and its all-time record was 32.084 seconds.', '',
        '## Repeated active SS-68 CPU solves, v0.7.20', '',
        'The published v0.7.20 binary ran seven fresh CPU process pairs on the **same active December 13 signed target**, alternating `auto` (then native rho) and explicit `mov`, with 20 threads. These are fourteen complete proofs, each checked by the release verifier and an independent Python curve/ECDSA audit. Wall time includes process startup, target derivation, solving, signing and proof output; a BN-96 CUDA search continued on the same workstation. The [individual proofs, process records and audited summary](benchmarks/ss68-cpu-repeated-2026-12-13/results.json) retain executable, beacon and proof hashes. Repeating one target measures random-start variation; it does not supply seven distinct site challenges.', '',
        '| v0.7.20 CPU route | Median fresh complete proof | Median reported search rate | Paired wins |',
        '| --- | ---: | ---: | ---: |',
        f'| `auto` (native at v0.7.20) | {seconds(ss68_cpu_repeat["methods"]["auto"]["median_wall_seconds"])} | {ss68_cpu_repeat["methods"]["auto"]["median_reported_ops_per_second"] / 1e6:.1f} M ops/s | {7 - ss68_cpu_repeat["mov_faster_on_paired_repeats"]}/7 |',
        f'| `mov` | {seconds(ss68_cpu_repeat["methods"]["mov"]["median_wall_seconds"])} | {ss68_cpu_repeat["methods"]["mov"]["median_reported_ops_per_second"] / 1e6:.1f} M ops/s | {ss68_cpu_repeat["mov_faster_on_paired_repeats"]}/7 |', '',
        'The faster repeated MOV route is now the default for fresh SS-68 CPU `auto` runs. Existing native and MOV checkpoints keep their recorded engine; explicit `--backend native` and `--backend mov` remain available. The search rates count each engine’s own operations, so the complete-proof wall comparison is the practical result.', '',
        '## SS-68 CPU and CUDA single-target solves', '',
        'All four methods completed the same original signed December 13 SS-68 target on the RTX 4090 workstation. The CPU runs used the published v0.7.18 Windows CPU binary with 20 threads; CUDA rho used 131,072 GPU threads and the prepared route used 32,768. Fresh-process wall includes startup and proof output. The prepared route built a public table before reading the beacon file, so its separate online interval excludes {setup} of setup. A BN-96 GPU search was active in the background.'.format(setup=seconds(ss68_prepared['public_preparation_seconds'])), '',
        '| Method | Fresh-process wall | Solver/online interval | Group operations | Evidence |',
        '| --- | ---: | ---: | ---: | --- |',
        f'| CPU `native` | {seconds(ss68_cpu["native"]["fresh_process_wall_seconds"])} | {seconds(ss68_cpu["native"]["solver_elapsed_ms"] / 1000)} | {ss68_cpu["native"]["search_ops"]:,} | [Proof and process record](benchmarks/ss68-2026-12-13/cpu-comparison.json) |',
        f'| CPU `mov` (Tate/Fp² rho) | {seconds(ss68_cpu["mov"]["fresh_process_wall_seconds"])} | {seconds(ss68_cpu["mov"]["solver_elapsed_ms"] / 1000)} | {ss68_cpu["mov"]["search_ops"]:,} | [Proof and process record](benchmarks/ss68-2026-12-13/cpu-comparison.json) |',
        f'| CUDA L2 rho | {seconds(ss68["fresh_process_wall_seconds"])} | {seconds(ss68["solver_elapsed_ms"] / 1000)} | {ss68["search_ops"]:,} | [Proof and site receipt](benchmarks/ss68-2026-12-13/audited-result.json) |',
        f'| CUDA fixed-generator, prepared | {seconds(ss68_prepared["fresh_process_wall_seconds"])} including setup | {ss68_prepared["online_complete_seconds"] * 1000:.3f} ms after setup | Not reported | [Proof, process and sprint outcome](benchmarks/ss68-2026-12-13/prepared-audited-result.json) |', '',
        'All four proofs passed the native verifier and an independent curve/ECDSA audit. The site accepted the CUDA rho [proof #3251](https://ecdlp.live/proof/3251), daily rank 2 at receipt; the later CPU and prepared CUDA proofs were saved locally because they reproduce the same signed target and handle. The all-time record remained 0.322 seconds. These are randomized single-target solves, not method medians. The prepared online time excludes public setup, beacon download and site submission; it cannot be read as an official record time.', '',
        '## 40-bit CPU single-target solve', '',
        'Five complete solves of three original signed `ecdlp-80` targets ran on the i9-14900K using 20 CPU threads. Each result has its own proof, exact executable hash and independent ECDSA/curve audit:', '',
        '| UTC target | CPU method | Solver elapsed | Group operations | Submission |',
        '| --- | --- | ---: | ---: | --- |',
        f'| December 11 | `word-negation` | {seconds(cpu80["proof_compute_ms"] / 1000)} | {cpu80["search_ops"]:,} | Saved locally |',
        f'| December 12 | `word-seeded` | {seconds(cpu80_seeded["proof_compute_ms"] / 1000)} | {cpu80_seeded["search_ops"]:,} | [Accepted #3215](https://ecdlp.live/proof/{cpu80_seeded["submission_id"]}); daily rank {cpu80_seeded["daily_rank_at_submission"]} at receipt |',
        f'| December 12 | `word-seeded-negation` | {seconds(cpu80_seeded_negation["proof_compute_ms"] / 1000)} | {cpu80_seeded_negation["search_ops"]:,} | Saved locally; same handle and target as #3215 |',
        f'| December 12 | `word-negation` | {seconds(cpu80_word_negation_matched["proof_compute_ms"] / 1000)} | {cpu80_word_negation_matched["search_ops"]:,} | Saved locally; same handle and target as #3215 |',
        f'| December 14 | `auto` (`crandall-word-v2`) | {seconds(cpu80_auto["proof_compute_ms"] / 1000)} | {cpu80_auto["search_ops"]:,} | Saved locally; same handle and target as [CUDA #3304](https://ecdlp.live/proof/3304) |', '',
        'The [December 11 word-negation evidence](benchmarks/cpu80-negation-2026-12-11/audited-result.json), [word-seeded evidence and site receipt](benchmarks/cpu80-seeded-2026-12-12/audited-result.json), [combined-method evidence](benchmarks/cpu80-seeded-negation-2026-12-12/audited-result.json), [matched word-negation evidence](benchmarks/cpu80-word-negation-matched-2026-12-12/audited-result.json), and [December 14 auto proof](benchmarks/cpu80-auto-2026-12-14/audited-result.json) passed native and independent verification. The three December 12 runs used the same original signed target, handle and signature. Both negation methods finished in about 4,400 seconds, versus 10,927 seconds for `word-seeded` without negation. The combined method used 4.5% fewer operations than `word-negation` while their solver times differed by just 0.2%. On the December 14 target, a separate `word-seeded-negation` attempt reached its 14,400-second budget without a proof, while `auto` solved in 11,921.334 seconds. An unfinished run is not a solve-time benchmark. These are single random-walk outcomes, so they do not establish expected method speed or rank. The table uses each proof\'s monotonic solver timer because host-clock adjustment affected some file timestamps. A CUDA search shared the GPU during the CPU solves. The site\'s midnight-to-arrival clock for #3215 was 67,643.124 seconds and is a different metric.', '',
        '## All 42 daily curves and live-site records', '',
        'This table includes the 34 main-ladder curves and eight auxiliary challenges. “Workstation proof” means a completed local solve in the evidence above. Other rows have **no verified complete workstation solve-time measurement**; this does not imply that the curve cannot be solved. The [solver catalog](solvers.md#current-curve-catalog) explains implemented routes and missing large-curve algorithms.', '',
        f'The site column is the **all-time official leaderboard record**, as captured from the [ecdlp.live overview API](https://ecdlp.live/api/overview) on **{site_date.strftime("%B")} {site_date.day}, {site_date.year} at {site["snapshot_utc_timestamp"][11:19]} UTC** ([archived snapshot](benchmarks/{SITE.name})). Its clock runs from the midnight UTC drand anchor to submission arrival. It is **not the same metric** as our local fresh-process solve time and may reflect a different machine, method and submission latency. Click a record to view its proof; `—` means the site reported no all-time verified record in this snapshot.', '',
    ]
    for track, title in (('prime', 'Prime-field curves'), ('pairing', 'Pairing-friendly curves')):
        intro += [f'### {title}', '']
        if track == 'pairing':
            intro += ['The work-bit column below uses the project\'s best-known algorithm estimates, which are **not** estimates for every method implemented here. SS-128 and SS-192 are listed at about 34 and 42 bits for finite-field NFS. The client has two complete signed SS-128 solves with the same certified precomputation and bounded smooth-lift search, but no general large-field descent and no complete SS-192 solve. Native curve and MOV rho on SS-128 instead have roughly 63-bit work exponents, as reported by `ecdlp curves`. A dash in the proof column means no completed signed workstation solve.', '']
        intro += ['| Curve | Effective work bits | Workstation proof | Site all-time record |', '| --- | ---: | --- | --- |']
        for c in site['curves']:
            if c['track'] != track:
                continue
            curve = c['id']
            label = f'`{curve}`' + (' (aux)' if c['auxiliary'] else '')
            local = 'CPU + CUDA' if curve in THREADS or curve in ('ecdlp-80', 'ss-68') else 'CPU (prepared NFS)' if curve == 'ss-128' else 'CUDA' if curve == 'ecdlp-96' else '—'
            intro.append(f'| {label} | {c["effective_security_bits"]} | {local} | {site_record(c)} |')
        intro.append('')
    intro += [
        '## Reading and updating this record', '',
        'Only full solves of original, signed daily targets earn a time. Kernel rates, known-key tests, timed-out searches and extrapolations stay out of these tables. A sample median describes these three targets and this machine; it is not a guaranteed future solve time. The three SS-128 prepared NFS results reuse one factor-base-log campaign; general large-field descent and competitive solvers for the remaining large pairing-friendly curves are incomplete.', '',
        'The 48-bit-effective ECDLP-96 CUDA campaign used the tagged v0.7.13 Windows CUDA binary and [`scripts/run-cuda-96.ps1`](../scripts/run-cuda-96.ps1) on the RTX workstation. The runner kept a fixed UTC date and handle, checkpointed every five minutes, recovered across sessions, and natively verified the completed proof. `status.json`, per-attempt logs, the [audited result](benchmarks/cuda96-2026-12-11/audited-result.json) and the signed proof distinguish this completed solve from a timed-out search. The runner did not submit.', '',
        'Keep the dated signed-proof evidence and leaderboard snapshot, then run `python scripts/render_workstation_benchmarks.py` to regenerate this page and the README headline. Earlier [laptop method comparisons and solve history](benchmarks-laptop-history.md) are background information. The [technical guide](technical.md) explains the engines and validation in detail.', '',
        'For further actual CPU method comparisons, `scripts/benchmark_cpu.py` accepts the 30 Weierstrass curves with an independent Python ECDSA/group auditor, including SS-68 and SS-224. It skips methods that do not apply to a selected curve. The other 12 catalog curves remain in the all-curve table but require their own independent proof auditor before this collector can publish a result for them.', '',
    ]
    (DOCS / 'benchmarks.md').write_text('\n'.join(intro), encoding='utf-8')

    headline = [
        '## Current benchmarks', '',
        '**Reference: Windows 11 x64 workstation, Intel Core i9-14900K and RTX 4090.** Complete, independently verified signed beacon-derived solves. The original five-curve CPU and baseline CUDA rho comparisons use published v0.7.9; the current matched ECDLP-64 CPU comparison uses v0.7.20 and the SS-68 single-target CPU result uses v0.7.18; the repeated CPU comparison uses v0.7.20. L2 rho, BSGS, the earlier fixed-generator runs, SS-68 CUDA rho and CPU word-negation/word-seeded/word-seeded-negation use development builds; ECDLP-96 uses tagged v0.7.13, and the latest SS-68 prepared result uses tagged v0.7.19. The original CPU and L2 rho values are three-day medians; ECDLP-64 CPU uses seven active signed targets. The SS-68 prepared series uses six retrospective pre-launch targets and the active December 13 target. Other marked results are individual solves or checkpoint totals. These sample sizes and clocks differ.', '',
        '| Curve | CPU complete solve | CUDA complete solve | CUDA prepared* | Site all-time record* |',
        '| --- | ---: | ---: | ---: | ---: |',
    ]
    for curve in CURVES:
        if curve in THREADS:
            if curve == 'ecdlp-64':
                cpu = seconds(cpu64['methods']['auto']['median_wall_seconds']) + ' (`auto`, 12 threads; 7 solves)'
            else:
                best_method = min((method for method in ('auto', 'native', 'crandall', 'mov')
                                   if (curve, method) in method_times),
                                  key=lambda method: method_times[(curve, method)])
                cpu = seconds(method_times[(curve, best_method)]) + f' (`{best_method}`, {THREADS[curve]} threads)'
        else:
            cpu = seconds(cpu80_seeded_negation['proof_compute_ms'] / 1000) + ' (`word-seeded-negation`, 20 threads; single solve)' if curve == 'ecdlp-80' else '—'
        fresh = [(gpu_by_curve[curve]['solve_wall_seconds'], 'rho v0.7.9'),
                 (cuda_l2_times[curve], 'rho L2, dev')]
        if curve in bsgs_fresh:
            fresh.append((bsgs_fresh[curve], 'BSGS, dev'))
        best_fresh, fresh_method = min(fresh)
        cuda = seconds(best_fresh) + f' ({fresh_method})'
        if curve in bsgs_online:
            if bsgs_online[curve] <= precomp_small_online[curve]:
                prepared = f'{bsgs_online[curve] * 1000:.3f} ms (BSGS)'
            else:
                prepared = f'{precomp_small_online[curve] * 1000:.3f} ms (fixed generator)'
        else:
            if curve == 'ecdlp-64':
                prepared = f'{precomp_online * 1000:.3f} ms (fixed generator)'
            elif curve == 'ecdlp-80':
                prepared = f'{extra["online_complete_seconds"]:.3f} s (fixed generator; one live solve)'
            else:
                prepared = '—'
        record = site_record(site_by_id[curve])
        headline.append(f'| `{curve}` | {cpu} | {cuda} | {prepared} | {record} |')
        if curve == 'ecdlp-80':
            headline.append(f'| `ecdlp-96` | — | {cuda96["cumulative_solver_elapsed_ms"] / 3_600_000:.3f} h (rho, resumed) | — | {site_record(site_by_id["ecdlp-96"])} |')
    headline.append(f'| `ss-68` | {seconds(ss68_cpu_repeat["methods"]["mov"]["median_wall_seconds"])} (`mov`, 20 threads; 7 same-target solves) | {seconds(ss68["fresh_process_wall_seconds"])} (rho L2, single solve) | {ss68_t29["median_online_ms"]:.3f} ms (fixed generator; 7 solves) | {site_record(site_by_id["ss-68"])} |')
    headline.append(f'| `ss-128` | [{ss128_nfs["proof_compute_ms"] / 1000:.3f} s](docs/benchmarks/ss128-nfs-2026-12-14/audited-result.json) (prepared native NFS, {ss128_nfs["threads"]} threads; fastest of 3 signed targets) | — | — | {site_record(site_by_id["ss-128"])} |')
    headline += ['',
        '*Prepared CUDA excludes one-time public setup but includes the full local signed-beacon-to-proof workflow. Earlier comparisons used a beacon file; the live ECDLP-80 run fetched the signed beacon after preparation. The ECDLP-80 combined CPU value is monotonic solver time; other fresh values are wall times. These clocks, builds and sample sizes differ. The [matched ECDLP-64 CPU comparison](docs/benchmarks/cpu64-matched-2026-12-13/results.json) favors `auto` on six of seven original signed targets, retaining the current default. The December 12 word-seeded CPU proof was [submitted as #3215](https://ecdlp.live/proof/3215); same-target `word-seeded-negation` and `word-negation` proofs took 4,399.556 s and 4,407.713 s and were saved locally. A [December 14 `auto` CPU proof](docs/benchmarks/cpu80-auto-2026-12-14/audited-result.json) took 11,921.334 s on another signed target; the same-target negation attempt did not finish within 14,400 s. The [full algorithm comparison, setup costs and all 42 curves](docs/benchmarks.md) retain the evidence and dated leaderboard snapshot. [Laptop history](docs/benchmarks-laptop-history.md) is background.', '',
        f'The [seven paired SS-68 CPU repeats](docs/benchmarks/ss68-cpu-repeated-2026-12-13/results.json) each solved the same active signed December 13 target in fresh v0.7.20 processes. `mov` took {seconds(ss68_cpu_repeat["methods"]["mov"]["median_wall_seconds"])} median versus {seconds(ss68_cpu_repeat["methods"]["auto"]["median_wall_seconds"])} for v0.7.20 `auto` (then native), and won {ss68_cpu_repeat["mov_faster_on_paired_repeats"]} pairs. All fourteen proofs passed native and independent checks. Fresh SS-68 CPU `auto` now selects MOV while existing native checkpoints still resume with native rho. The repeated target and random collision times limit how far this result generalizes.', '',
        'On the same signed SS-68 target, [earlier CPU native and MOV proofs](docs/benchmarks/ss68-2026-12-13/cpu-comparison.json) took 11.815 s and 7.688 s fresh-process wall time. The independently audited CUDA rho proof took 2.128 s and was [accepted as #3251](https://ecdlp.live/proof/3251). A [prepared CUDA sprint rehearsal](docs/benchmarks/ss68-2026-12-13/prepared-audited-result.json) took 11.879 s public setup and 61.977 ms signed-beacon-file-to-proof time. A [v0.7.19 public-table comparison](docs/benchmarks/ss68-precomp-tuning-2026-12-13/tuning.json) improved the seven-target median to {baseline:.3f} ms with 2²⁸ endpoints; a subsequent [thread-count sweep](docs/benchmarks/ss68-thread-sweep-2026-12-13/results.json) measured {median:.3f} ms median with 65,536 threads. An [audited 2²⁹-endpoint run](docs/benchmarks/ss68-table29-2026-12-13/results.json) measured {larger:.3f} ms median and {slow:.3f} ms slowest on the same seven signed targets, with {setup} public setup. The December 14 concurrent sprint retains the smaller table to fit its other prepared CUDA processes. These local proofs were saved without another same-target submission. The small sample does not guarantee a future speedup; the site’s midnight-to-arrival clock also includes beacon delivery and submission.'.format(baseline=ss68_table28['median_online_ms'], median=ss68_t65536['median_online_ms'], larger=ss68_t29['median_online_ms'], slow=ss68_t29['slowest_online_ms'], setup=seconds(ss68_t29['public_setup_seconds'])), '',
        'An opt-in [CUDA negation-quotient ECDLP-80 solve](docs/benchmarks/cuda-negation-2026-12-13/audited-result.json) completed the signed December 13 target in 3,849.593 s across three checkpointed processes. It passed the published verifier and an independent ECDSA audit. BN-96 was searching on the same GPU throughout, and this was one long random collision search. It is not a matched speed comparison with the faster L2 results in the table.', '',
        'The [December 13 live sprint](docs/benchmarks/record-sprint-2026-12-13/audited-results.json) solved five original signed targets on the RTX 4090. Local proof-ready times were 269–299 ms, including fresh-beacon delivery. All five proofs passed native and independent verification and were accepted by the site as [#3238](https://ecdlp.live/proof/3238)–[#3242](https://ecdlp.live/proof/3242) after the sprint; none set an all-time record. The site receipt times include the delay before manual submission and are distinct from local proof-ready times.', '',
        f'The [December 14 live sprint](docs/benchmarks/record-sprint-2026-12-14/audited-results.json) solved and directly submitted six original signed targets: ECDLP-36/52/64 and SS-36/52/68. All six proofs passed the released client, an independent ECDSA audit and site verification. Local proof-ready times were 300–345 ms after the signed beacon; the site\'s separate midnight-to-arrival times were 328–597 ms. A seventh [live ECDLP-80 proof](https://ecdlp.live/proof/{extra["site_proof_id"]}) used tagged {extra["client_version"]}, with {seconds(extra["preparation_seconds"])} public preparation and {seconds(extra["online_complete_seconds"])} signed-beacon-to-proof online time. The site accepted it at {extra["site_solve_ms"] / 1000:,.3f} s after midnight. None displaced the all-time records or their credited holders in the table above.', '',
        'A later [SS-128 CPU solve](docs/benchmarks/ss128-nfs-2026-12-14/audited-result.json) used certified native NFS factor-base logs and a smooth-lift target search. Its signed proof took 287.416 s for the target run, including precomputation replay; the earlier relation, matrix and log construction took additional unmeasured time. The tagged v0.7.31 verifier and an independent ECDSA audit passed, and the site accepted [proof #3314](https://ecdlp.live/proof/3314). The site\'s separate midnight-to-arrival time was 79,448.464 s. This first successful target was not an all-time record.', '',
        f'The [December 15 live sprint](docs/benchmarks/record-sprint-2026-12-15/audited-results.json) prepared five CUDA challenges before midnight and directly submitted all five signed proofs: ECDLP-36/52 and SS-36/52/68. The released v0.7.31 verifier, an independent ECDSA audit and site receipts agree for every proof. Local proof-ready times were 303–320 ms; the site\'s midnight-to-arrival times were 323–626 ms. The verified-beacon-to-durable-proof interval was {min(post_beacon_ms):.1f}–{max(post_beacon_ms):.1f} ms, versus {beacon_ms:.1f} ms spent acquiring the signed beacon. The accepted proofs are [#3315](https://ecdlp.live/proof/3315), [#3317](https://ecdlp.live/proof/3317), [#3322](https://ecdlp.live/proof/3322), [#3325](https://ecdlp.live/proof/3325) and [#3330](https://ecdlp.live/proof/3330). The extra signed site feed in v0.7.34 has not yet been measured at midnight.', '',
        'The [persistent daily runner](docs/benchmarks/daily-extra-2026-12-15/audited-results.json) added two verified CUDA rho solves from the same round: [ECDLP-64 #3351](https://ecdlp.live/proof/3351) and [ECDLP-80 #3353](https://ecdlp.live/proof/3353). Native solve timers were 2.849 s and 189.413 s; the later site midnight-to-arrival times were 172.540 s and 456.696 s. These are additional single-target results, not matched comparisons with the prepared sprint.', '',
        f'A second [SS-128 CPU solve](docs/benchmarks/ss128-nfs-2026-12-15/audited-result.json) reused the certified logs on the December 15 signed target. Its native target-run timer was {seconds(ss128_nfs15["proof_compute_ms"] / 1000)}, versus {seconds(ss128_nfs15["site_solve_ms"] / 1000)} from midnight to site arrival; the earlier log-building campaign is excluded. The proof passed the released verifier and independent ECDSA audit, and the site accepted [#{ss128_nfs15["site_proof_id"]}](https://ecdlp.live/proof/{ss128_nfs15["site_proof_id"]}). A third [signed December 13 target](docs/benchmarks/ss128-nfs-2026-12-13/audited-result.json) finished in {seconds(ss128_nfs13["proof_compute_ms"] / 1000)} with tagged v0.7.35 and was accepted after the round as [#{ss128_nfs13["site_proof_id"]}](https://ecdlp.live/proof/{ss128_nfs13["site_proof_id"]}). All three runs exclude the earlier log-building work; they do not establish a general descent route or a representative latency.', '',
        f'An experimental [certified generator cache](docs/benchmarks/ss128-cache-only-2026-12-15/audited-result.json) completed the same signed December 13 target in {seconds(ss128_cache_by_day["2026-12-13"]["compute_ms"] / 1000)} after the generator was saved on a separate December 14 solve. The uncached December 13 run took {seconds(ss128_cache_by_day["2026-12-13"]["baseline_compute_ms"] / 1000)}; the cached run used zero generator trials and similar target trials. An offline daily run with both answers cached still took {seconds(ss128_cache["daily_offline"]["compute_ms"] / 1000)} for certified-log replay and proof creation. These are individual repeated-target results, excluding the earlier precomputation, and do not predict a daily solve time.', '',
        f'An opt-in [pre-beacon validation](docs/benchmarks/ss128-preload-2026-12-15/audited-result.json) moved {seconds(ss128_preload["certified_replay_ms"] / 1000)} of certified SS-128 replay before reading the archived signed December 14 beacon. The same fully cached target then took {seconds(ss128_preload["post_beacon_compute_ms"] / 1000)} after beacon delivery, versus {seconds(ss128_preload["wall_ms"] / 1000)} total wall time. The released verifier and independent audit passed. This is one repeated historical target, not a live midnight result or a reduction in total CPU work.', '',
        f'A [six-run SS-128 CPU thread sweep](docs/benchmarks/ss128-threads-2026-12-15/audited-results.json) replayed those certified logs and completed the same signed historical target at 8, 12, 16, 20, 24 and 32 threads on the RTX workstation. Complete wall times were {", ".join(seconds(ss128_threads_by_count[t]["wall_ms"] / 1000) for t in (8, 12, 16, 20, 24, 32))}, respectively; every proof passed native and independent ECDSA checks. The next live preloader uses the fastest observed 16-thread setting, though its margin over 20 threads is only {seconds((ss128_threads_by_count[20]["wall_ms"] - ss128_threads_by_count[16]["wall_ms"]) / 1000)} in this sample. This is one repeated target, excluding earlier log construction, rather than a representative daily solve-time distribution.', '',
        f'A [separate fresh-target SS-128 comparison](docs/benchmarks/ss128-fresh-target-2026-12-15/audited-results.json) used independent generator-only forests on the signed December 15 target. At 16 and 20 CPU threads, complete process times were {seconds(ss128_fresh_by_count[16]["wall_ms"] / 1000)} and {seconds(ss128_fresh_by_count[20]["wall_ms"] / 1000)}; both proofs passed native and independent checks. Their target searches needed {ss128_fresh_by_count[16]["smooth_lift_trials"][1]:,} and {ss128_fresh_by_count[20]["smooth_lift_trials"][1]:,} trials, so this one pair does not isolate a throughput difference. These retrospective proofs were not resubmitted.', '',
        f'An [eight-node SS-128 recursive-descent pilot](docs/benchmarks/ss128-recursive-pilot-2026-12-15/audited-result.json) completed the same signed target in {seconds(ss128_recursive["solve_wall_ms"] / 1000)} with 16 CPU threads, versus {seconds(ss128_recursive["baseline_solve_wall_ms"] / 1000)} for the zero-node parallel baseline. It registered eight ideal jobs but produced no new certified extension; the proof passed native and independent audits. The separate {seconds(ss128_recursive["preparation_wall_ms"] / 1000)} forest preparation and earlier field-log construction are excluded. The current daily setting remains zero-node.', '',
        'A [three-target SS-128 paired comparison](docs/benchmarks/ss128-batch-smoothness-2026-12-15/audited-results.json) found that batching the norm smoothness screen raised CPU candidate throughput by 2.06%, 2.45% and 2.37% on the signed December 13–15 targets. All six complete solves passed native and independent proof checks. Total solve times varied with each parallel search path; earlier certified-log construction and network submission are excluded.', '',
    ]
    readme_path = ROOT / 'README.md'
    readme = readme_path.read_text(encoding='utf-8')
    start = readme.index('## Current benchmarks\n')
    end = readme.index('## What are we trying to solve?\n', start)
    readme_path.write_text(readme[:start] + '\n'.join(headline) + '\n' + readme[end:], encoding='utf-8')
    print('Updated docs/benchmarks.md and README.md from complete signed-proof records')


if __name__ == '__main__':
    main()
