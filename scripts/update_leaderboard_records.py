"""Refresh leaderboard columns without rebuilding curated solve benchmarks."""

import hashlib
import json
from datetime import date
from pathlib import Path
import re


ROOT = Path(__file__).resolve().parent.parent
SNAPSHOTS = ROOT / 'docs' / 'benchmarks'


def load_snapshot(path):
    snapshot = json.loads(path.read_text(encoding='utf-8-sig'))
    source_path = path.with_name(path.stem + '-source.json')
    source = source_path.read_bytes()
    if hashlib.sha256(source).hexdigest() != snapshot['source_sha256']:
        raise ValueError('leaderboard source hash mismatch')
    overview = json.loads(source)
    rows = snapshot['curves']
    original = {row['id']: row for row in overview['curves']}
    if (overview['beacon']['round'] != snapshot['round'] or
            len(rows) != len(original) or len(rows) != len(overview['curves'])):
        raise ValueError('leaderboard round or curve count mismatch')
    for row in rows:
        source_row = original.get(row['id'])
        if source_row is None or (source_row['track'], source_row['effectiveSecurityBits']) != (
                row['track'], row['effective_security_bits']):
            raise ValueError('leaderboard curve metadata mismatch')
        record = source_row['allTimeRecord']
        expected = None if record is None else {
            'proof_id': record['id'], 'handle': record['handle'],
            'solve_ms': record['solveMs'], 'utc_date': record['utcDate'],
        }
        if row['record'] != expected:
            raise ValueError('leaderboard source record mismatch')
    return snapshot


def site_record(curve):
    record = curve['record']
    if record is None:
        return '—'
    duration = f'{record["solve_ms"] / 1000:,.3f} s'
    return f'[{duration}](https://ecdlp.live/proof/{record["proof_id"]}) · {record["handle"]}'


def bounded(text, start, end):
    if text.count(start) != 1 or text.count(end) != 1:
        raise ValueError(f'expected exactly one benchmark boundary: {start!r}, {end!r}')
    before, rest = text.split(start, 1)
    middle, after = rest.split(end, 1)
    return before, middle, after


def update_catalog(document, snapshot, filename):
    rows = snapshot['curves']
    before, middle, after = bounded(document, '## All ', '## Reading and updating this record\n')
    if not middle.startswith(('44 daily curves and live-site records\n',
                              'daily curves and live-site records\n')):
        # Other counts are accepted below; unrelated headings are not.
        if not re.match(r'^\d+ daily curves and live-site records\n', middle):
            raise ValueError('unexpected all-curve benchmark heading')
    middle = re.sub(r'^.*?daily curves and live-site records\n',
                    f'{len(rows)} daily curves and live-site records\n', middle, count=1)
    main_count = sum(not row['auxiliary'] for row in rows)
    aux_count = len(rows) - main_count
    aux_label = ('zero', 'one', 'two', 'three', 'four', 'five', 'six', 'seven',
                 'eight', 'nine')[aux_count] if aux_count < 10 else str(aux_count)
    middle, count = re.subn(r'\d+ main-ladder curves and \w+ auxiliary challenges',
                            f'{main_count} main-ladder curves and {aux_label} auxiliary challenges',
                            middle, count=1)
    if count != 1:
        raise ValueError('catalog summary missing')
    stamp = snapshot['snapshot_utc_timestamp']
    day = date.fromisoformat(snapshot['snapshot_utc_date'])
    replacement = (f'on **{day.strftime("%B")} {day.day}, {day.year} at {stamp[11:19]} UTC** '
                   f'([archived snapshot](benchmarks/{filename}))')
    middle, count = re.subn(
        r'on \*\*[^\n]*? UTC\*\* \(\[archived snapshot\]\(benchmarks/leaderboard-20\d\d-\d\d-\d\d\.json\)\)',
        replacement, middle, count=1)
    if count != 1:
        raise ValueError('catalog snapshot citation missing')

    by_id = {row['id']: row for row in rows}
    if len(by_id) != len(rows):
        raise ValueError('duplicate catalog curve')
    for track, heading in (('prime', '### Prime-field curves\n'),
                           ('pairing', '### Pairing-friendly curves\n')):
        if middle.count(heading) != 1:
            raise ValueError(f'missing catalog track {track}')
        prefix, track_text = middle.split(heading, 1)
        if track == 'prime':
            body, suffix = track_text.split('### Pairing-friendly curves\n', 1)
        else:
            body, suffix = track_text, ''
        lines = body.splitlines(keepends=True)
        table_start = next((i for i, line in enumerate(lines) if line.startswith('| Curve | Effective work bits |')), None)
        if table_start is None or lines[table_start + 1].strip() != '| --- | ---: | --- | --- |':
            raise ValueError(f'missing catalog table for {track}')
        table_end = table_start + 2
        old_proofs = {}
        while table_end < len(lines) and lines[table_end].startswith('| '):
            match = re.fullmatch(r'\| `([^`]+)`(?: \(aux\))? \| \d+ \| (.*?) \| .* \|\n?', lines[table_end])
            if not match or match[1] in old_proofs:
                raise ValueError(f'malformed catalog row for {track}')
            old_proofs[match[1]] = match[2]
            table_end += 1
        if not old_proofs or any(by_id.get(curve, {}).get('track') != track for curve in old_proofs):
            raise ValueError(f'catalog track mismatch for {track}')
        fresh = []
        for row in rows:
            if row['track'] == track:
                label = f'`{row["id"]}`' + (' (aux)' if row['auxiliary'] else '')
                fresh.append(f'| {label} | {row["effective_security_bits"]} | '
                             f'{old_proofs.get(row["id"], "—")} | {site_record(row)} |\n')
        body = ''.join(lines[:table_start + 2] + fresh + lines[table_end:])
        middle = prefix + heading + body + ('### Pairing-friendly curves\n' + suffix if track == 'prime' else '')
    return before + '## All ' + middle + '## Reading and updating this record\n' + after


def update_headline(readme, snapshot):
    before, middle, after = bounded(readme, '## Current benchmarks\n', '## What are we trying to solve?\n')
    rows = {row['id']: row for row in snapshot['curves']}
    lines = middle.splitlines(keepends=True)
    start = next((i for i, line in enumerate(lines) if line.startswith('| Curve | CPU complete solve |')), None)
    if start is None or not lines[start + 1].startswith('| --- |'):
        raise ValueError('README headline table missing')
    updated = 0
    for i in range(start + 2, len(lines)):
        if not lines[i].startswith('| '):
            break
        match = re.fullmatch(r'(\| `([^`]+)` \| .* \| .* \| .* \|) .* (\|\n?)', lines[i])
        if not match or match[2] not in rows:
            raise ValueError('malformed README headline row')
        lines[i] = match[1] + ' ' + site_record(rows[match[2]]) + ' ' + match[3]
        updated += 1
    if updated < 1:
        raise ValueError('empty README headline table')
    return before + '## Current benchmarks\n' + ''.join(lines) + '## What are we trying to solve?\n' + after


def main():
    files = sorted(SNAPSHOTS.glob('leaderboard-20??-??-??.json'))
    if not files:
        raise ValueError('no archived leaderboard snapshot')
    snapshot_path = files[-1]
    snapshot = load_snapshot(snapshot_path)
    docs_path = ROOT / 'docs' / 'benchmarks.md'
    readme_path = ROOT / 'README.md'
    docs = update_catalog(docs_path.read_text(encoding='utf-8'), snapshot, snapshot_path.name)
    readme = update_headline(readme_path.read_text(encoding='utf-8'), snapshot)
    docs_path.write_text(docs, encoding='utf-8')
    readme_path.write_text(readme, encoding='utf-8')
    print(f'Updated leaderboard columns from {snapshot_path.name}; preserved curated solve results')


if __name__ == '__main__':
    main()
