"""Build or verify a dated all-time leaderboard snapshot from saved site bytes."""

import argparse
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path


def snapshot(source: bytes) -> dict:
    overview = json.loads(source)
    beacon = overview["beacon"]
    when = datetime.fromtimestamp(overview["serverNowMs"] / 1000, timezone.utc)
    if beacon["utcDate"] != when.date().isoformat() or not beacon["blsVerified"]:
        raise ValueError("overview date or signed-beacon flag mismatch")
    curves = overview["curves"]
    ids = [row["id"] for row in curves]
    if not curves or len(ids) != len(set(ids)):
        raise ValueError("empty or duplicated site curve catalog")
    rows = []
    for curve in curves:
        record = curve["allTimeRecord"]
        rows.append({
            "id": curve["id"],
            "track": curve["track"],
            "effective_security_bits": curve["effectiveSecurityBits"],
            "auxiliary": bool(curve.get("auxiliary")),
            "record": None if record is None else {
                "proof_id": record["id"],
                "handle": record["handle"],
                "solve_ms": record["solveMs"],
                "utc_date": record["utcDate"],
            },
        })
    return {
        "source": "https://ecdlp.live/api/overview",
        "source_sha256": hashlib.sha256(source).hexdigest(),
        "snapshot_utc_date": when.date().isoformat(),
        "snapshot_utc_timestamp": when.isoformat(timespec="milliseconds").replace("+00:00", "Z"),
        "round": beacon["round"],
        "metric": "allTimeRecord.solveMs: milliseconds from 00:00 UTC beacon to submission receipt, not local compute time",
        "curves": rows,
    }


def verify_table(result: dict, path: Path) -> None:
    rows = {row["id"]: row for row in result["curves"]}
    seen = set()
    section = None
    for line in path.read_text(encoding="utf-8").splitlines():
        if line == "### Prime-field curves":
            section = "prime"
        elif line == "### Pairing-friendly curves":
            section = "pairing"
        elif line.startswith("## Reading and updating"):
            section = None
        if section is None or not line.startswith("| `"):
            continue
        cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
        if len(cells) != 4:
            raise ValueError("invalid benchmark curve row")
        label, bits, _, record_cell = cells
        curve_id = label.split("`")[1]
        row = rows.get(curve_id)
        if row is None or curve_id in seen or row["track"] != section:
            raise ValueError(f"unexpected benchmark curve {curve_id}")
        seen.add(curve_id)
        expected_label = f"`{curve_id}`" + (" (aux)" if row["auxiliary"] else "")
        record = row["record"]
        expected_record = (
            "—" if record is None else
            f"[{record['solve_ms'] / 1000:,.3f} s](https://ecdlp.live/proof/{record['proof_id']}) · {record['handle']}"
        )
        if (label, bits, record_cell) != (
            expected_label, str(row["effective_security_bits"]), expected_record
        ):
            raise ValueError(f"benchmark site row differs for {curve_id}")
    if seen != set(rows):
        raise ValueError(f"benchmark table missing site curves: {sorted(set(rows) - seen)}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--table", type=Path)
    args = parser.parse_args()
    result = snapshot(args.source.read_bytes())
    data = (json.dumps(result, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
    if args.check:
        if args.out.read_bytes() != data:
            raise ValueError("leaderboard snapshot differs from saved site source")
    else:
        args.out.write_bytes(data)
    if args.table:
        verify_table(result, args.table)
    print(f"{result['snapshot_utc_date']}: {len(result['curves'])} site curves verified")
