"""Render one workstation-first benchmark view from audited solve evidence."""

import json
from pathlib import Path
import statistics


ROOT = Path(__file__).resolve().parent.parent
DOCS = ROOT / 'docs'
AUTO = DOCS / 'benchmarks/cpu-workstation-2026-12-11-v0.7.9-release/results.json'
METHODS = DOCS / 'benchmarks/cpu-methods-2026-12-11-v0.7.9-release/results.json'
GPU = DOCS / 'benchmarks/gpu-2026-12-11-v0.7.9-release/results.json'
SITE = DOCS / 'benchmarks/leaderboard-2026-12-11.json'
THREADS = {'ecdlp-36': 4, 'ecdlp-52': 16, 'ecdlp-64': 12,
           'ss-36': 4, 'ss-52': 12}
CURVES = ('ecdlp-36', 'ecdlp-52', 'ecdlp-64', 'ecdlp-80', 'ss-36', 'ss-52')
DATES = {'2026-12-09', '2026-12-10', '2026-12-11'}
EXPECTED_SHA256 = 'fb5ecf4495ea6f6812cad0be8aa98e488ad49dc73160337bdab1965ca2718477'


def load(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))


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


def main():
    auto = verified_rows(load(AUTO))
    methods = verified_rows(load(METHODS))
    gpu = verified_rows(load(GPU))
    site = load(SITE)
    if site['snapshot_utc_date'] != '2026-12-11' or len(site['curves']) != 40:
        raise ValueError('expected a 40-curve dated leaderboard snapshot')
    if len({c['id'] for c in site['curves']}) != 40:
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
    intro = [
        '# Current actual-curve benchmarks', '',
        '**Reference machine:** Windows 11 x64, Intel Core i9-14900K (32 logical CPUs), one NVIDIA RTX 4090 (24 GiB). All local timings use the exact published [v0.7.9 CUDA executable](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.9). Every timed case is a complete solve of an original signed daily challenge. The process wall timer starts before launch and ends after the proof is written; it includes beacon verification, target derivation, setup, search and signing. The native verifier and an independent Python curve/subgroup/signature audit checked every published proof. No benchmark proof was submitted.', '',
        '## CPU algorithm versus CUDA comparison', '',
        'CPU cells are **median complete wall times across the same three daily targets, December 9–11 UTC**, with the per-curve worker counts below. CUDA cells are **one complete December 11 UTC solve** at 32,768 GPU threads. The different sample sizes and random-walk luck limit the strength of a CPU/GPU ranking.', '',
        '| Curve | CPU `auto` | CPU `native` | CPU `crandall` | CPU `mov` | CUDA | CPU threads |',
        '| --- | ---: | ---: | ---: | ---: | ---: | ---: |',
    ]
    for curve in CURVES:
        values = [seconds(method_times[(curve, method)]) if (curve, method) in method_times else '—'
                  for method in ('auto', 'native', 'crandall', 'mov')]
        values.append(seconds(gpu_by_curve[curve]['solve_wall_seconds']))
        intro.append(f'| `{curve}` | ' + ' | '.join(values) + f' | {THREADS.get(curve, "—")} |')
    intro += ['',
        '`auto` is the existing specialized CPU route on these small curves; `native` is batched fixed-width curve rho; `crandall` uses specialized small-prime arithmetic; `mov` maps the supersingular problem into an extension field and runs rho there. A dash means **no published full workstation solve for that method**, not zero work. `auto` has the lowest observed CPU median on four curves; `native` leads ECDLP-64 in this three-target sample. The CPU completed the 36- and 52-bit cases faster than the fresh CUDA processes in this sample. ECDLP-80 has a verified CUDA solve but no comparable three-day CPU method sample.', '',
        'The [CPU thread sweep](benchmarks-2026-12-11-v0.7.9-workstation-cpu.md) retains 99 complete proofs and all worker counts. The [CPU method record](benchmarks-2026-12-11-v0.7.9-workstation-methods.md) retains 36 additional complete proofs. The [CUDA record](benchmarks-2026-12-11-v0.7.9-cuda.md) retains six complete proofs. Exact executable hashes, timings and individual signed proofs are in their linked raw records.', '',
        '## All 40 daily curves and live-site records', '',
        'This table includes the 34 main-ladder curves and six auxiliary challenges. “Workstation proof” means a completed local solve in the evidence above. Other rows have **no verified complete workstation solve-time measurement**; this does not imply that the curve cannot be solved. The [solver catalog](solvers.md#current-curve-catalog) explains implemented routes and missing large-curve algorithms.', '',
        'The site column is the **all-time official leaderboard record**, as captured from the [ecdlp.live overview API](https://ecdlp.live/api/overview) on **December 11, 2026 UTC** ([archived snapshot](benchmarks/leaderboard-2026-12-11.json)). Its clock runs from the midnight UTC drand anchor to submission arrival. It is **not the same metric** as our local fresh-process solve time and may reflect a different machine, method and submission latency. Click a record to view its proof; `—` means the site reported no all-time verified record in this snapshot.', '',
    ]
    for track, title in (('prime', 'Prime-field curves'), ('pairing', 'Pairing-friendly curves')):
        intro += [f'### {title}', '', '| Curve | Effective work bits | Workstation proof | Site all-time record |', '| --- | ---: | --- | --- |']
        for c in site['curves']:
            if c['track'] != track:
                continue
            curve = c['id']
            label = f'`{curve}`' + (' (aux)' if c['auxiliary'] else '')
            local = 'CPU + CUDA' if curve in THREADS else 'CUDA' if curve == 'ecdlp-80' else '—'
            intro.append(f'| {label} | {c["effective_security_bits"]} | {local} | {site_record(c)} |')
        intro.append('')
    intro += [
        '## Reading and updating this record', '',
        'Only full solves of original, signed daily targets earn a time. Kernel rates, known-key tests, timed-out searches and extrapolations stay out of these tables. A sample median describes these three targets and this machine; it is not a guaranteed future solve time. For large pairing-friendly curves, native rho support does not supply the NFS/TNFS machinery needed for competitive solves.', '',
        'Keep the dated signed-proof evidence and leaderboard snapshot, then run `python scripts/render_workstation_benchmarks.py` to regenerate this page and the README headline. Earlier [laptop method comparisons and solve history](benchmarks-laptop-history.md) are background information. The [technical guide](technical.md) explains the engines and validation in detail.', '',
    ]
    (DOCS / 'benchmarks.md').write_text('\n'.join(intro), encoding='utf-8')

    headline = [
        '## Current benchmarks', '',
        '**Reference: Windows 11 x64 workstation, Intel Core i9-14900K and RTX 4090; published v0.7.9 build.** These are complete, independently verified solves of signed daily challenges. CPU values are three-day medians; CUDA values are single December 11 solves.', '',
        '| Curve | Fastest measured CPU method | CUDA | Site all-time record* |',
        '| --- | ---: | ---: | ---: |',
    ]
    for curve in CURVES:
        if curve in THREADS:
            best_method = min((method for method in ('auto', 'native', 'crandall', 'mov')
                               if (curve, method) in method_times),
                              key=lambda method: method_times[(curve, method)])
            cpu = seconds(method_times[(curve, best_method)]) + f' (`{best_method}`, {THREADS[curve]} threads)'
        else:
            cpu = '—'
        cuda = seconds(gpu_by_curve[curve]['solve_wall_seconds'])
        record = site_record(site_by_id[curve])
        headline.append(f'| `{curve}` | {cpu} | {cuda} | {record} |')
    headline += ['',
        '*The site record measures midnight UTC to submission arrival, while our times measure a fresh local process through proof output. These clocks, hardware and sample sizes differ. The [full workstation algorithm comparison and all 40 curves](docs/benchmarks.md) include the complete evidence, unsolved rows and dated leaderboard snapshot. [Laptop history](docs/benchmarks-laptop-history.md) is background.', '',
    ]
    readme_path = ROOT / 'README.md'
    readme = readme_path.read_text(encoding='utf-8')
    start = readme.index('## Current benchmarks\n')
    end = readme.index('## What are we trying to solve?\n', start)
    readme_path.write_text(readme[:start] + '\n'.join(headline) + '\n' + readme[end:], encoding='utf-8')
    print('Updated docs/benchmarks.md and README.md from complete signed-proof records')


if __name__ == '__main__':
    main()
