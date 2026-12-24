"""Normalize a saved ecdlp.live overview into an auditable leaderboard snapshot.

Fetch the overview separately and keep its original bytes as the adjacent
``-source.json`` file. The derived summary is what the benchmark renderer reads.
"""

import argparse
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path


def archive(source: Path, output: Path) -> None:
    raw = source.read_bytes()
    overview = json.loads(raw)
    date = overview['beacon']['utcDate']
    if output.name != f'leaderboard-{date}.json':
        raise ValueError('output filename must match the beacon UTC date')
    observed = datetime.fromtimestamp(overview['serverNowMs'] / 1000, timezone.utc)
    if observed.date().isoformat() != date:
        raise ValueError('overview server time does not match the beacon UTC date')
    curves = overview['curves']
    if not curves or len({curve['id'] for curve in curves}) != len(curves):
        raise ValueError('empty or duplicate curve catalog')
    rows = []
    for curve in curves:
        record = curve['allTimeRecord']
        rows.append({
            'id': curve['id'],
            'track': curve['track'],
            'effective_security_bits': curve['effectiveSecurityBits'],
            'auxiliary': curve.get('auxiliary', False),
            'record': None if record is None else {
                'proof_id': record['id'],
                'handle': record['handle'],
                'solve_ms': record['solveMs'],
                'utc_date': record['utcDate'],
            },
        })
    summary = {
        'source': 'https://ecdlp.live/api/overview',
        'source_sha256': hashlib.sha256(raw).hexdigest(),
        'snapshot_utc_date': date,
        'snapshot_utc_timestamp': observed.isoformat(timespec='milliseconds').replace('+00:00', 'Z'),
        'round': overview['beacon']['round'],
        'metric': 'allTimeRecord.solveMs: milliseconds from 00:00 UTC beacon to submission receipt, not local compute time',
        'curves': rows,
    }
    output.write_text(json.dumps(summary, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path, help='raw overview saved as leaderboard-YYYY-MM-DD-source.json')
    args = parser.parse_args()
    if not args.source.name.endswith('-source.json'):
        parser.error('source filename must end in -source.json')
    output = args.source.with_name(args.source.name.removesuffix('-source.json') + '.json')
    archive(args.source, output)
    print(f'Archived {output}')


if __name__ == '__main__':
    main()
