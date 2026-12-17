"""Audit archived workstation evidence and safely refresh leaderboard records."""

import json
import hashlib
import gzip
import math
from pathlib import Path
import statistics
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
    from update_leaderboard_records import main as refresh_records
    refresh_records()


if __name__ == '__main__':
    main()
