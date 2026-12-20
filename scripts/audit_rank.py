"""Replay exact full-column-rank certificates using ordinary Python integers.

Large witnesses require a full sequence of sparse products, not a quick hash check.
This proves coefficient rank; it does not prove consistency or field logarithms.
"""
from collections import deque
import hashlib
import json
from pathlib import Path
import sys

from audit_polynomial import CURVES as SS, hex_value, require
from audit_ecdsa import CURVES as SMALL

MAX_LOG_BYTES = 256 * 1024 * 1024
MAX_LOG_ROWS = 200_000
MAX_LOG_COLUMNS = 200_000
MAX_LOG_TERMS = 4_000_000

# Published subgroup orders, pinned independently of the native verifier.
ORDERS = {name: values[3] for name, values in SMALL.items()}
ORDERS.update({name: values[1] for name, values in SS.items()})
ORDERS.update({name: int(value, 16) for name, value in {
    'ecdlp-96': 'ffffffffffffc9e15e67db59',
    'secp112r1': 'db7c2abf62e35e7628dfac6561c5',
    'p160': '100000000000000000001f4c8f927aed3ca752257',
    'p192': 'ffffffffffffffffffffffff99def836146bc9b1b4d22831',
    'secp256k1': 'fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141',
    'p256': 'ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551',
    'ed25519': '1000000000000000000000000000000014def9dea2f79cd65812631a5cf5d3ed',
    'ed448': '3fffffffffffffffffffffffffffffffffffffffffffffffffffffff7cca23e9c44edb49aed63690216cc2728dc58f552378c292ab5844f3',
    'fourq': '0029cbc14e5e0a72f05397829cbc14e5dfbd004dfe0f79992fb2540ec7768ce7',
    'p384': 'ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973',
    'bn-128': '800035859fb80c8fb88fe477193955c1',
    'bn254': '30644e72e131a029b85045b68181585d2833e84879b9709143e1f593f0000001',
    'bls12-381': '73eda753299d7d483339d80809a1d80553bda402fffe5bfeffffffff00000001',
    'mnt6-124': '0e9a93c834234c246e64e13b4e5969b7',
    'bls12-184': '0a7e999cce302f6ff19cd85de7627b71',
    'ss-512': '2cdec3d99e473b332ac07de80ce6e07bc1a1c2c42bd2b4e6ff1cbb19aea0f85633077b867da46929c0eb83045ffd1cabb626cb5ce33d00e67098842bba772d77',
    'ss-512-trapdoor': '110500d62f8b146394371ae2312a1a9498b6ec51946d4435843ad65310345b4d3e5491ac66931d5ef80831c6b7b01cbc668b23212e21311c49887d14121',
    'mnt4-298': '03bcf7bcd473a266249da7b0548ecaeec9635cf44194fb494c07925d6ad3bb4334a400000001',
    'bls12-256': '0c3527c06dcef95cfe3619d6fd4794b9933905316431',
    'bls24-509': '1126e414a831633d70af7cd00e285569ef5e4e2c86f03f25ae6c7e77eb5cf329b0f3a2b9dc60598af7558000020478000000001',
    'char3-97': '7a46e0901f72546f8d3eba717e08644135de41',
    'char3-163': '51824e66e76a1e71d84f88487f6c97632ff0fdd30a54ed1df8d81266f6adaebe5',
}.items()})


def fields(value, expected):
    require(isinstance(value, dict) and set(value) == set(expected), 'unknown or missing fields')


def prepare(system):
    require(isinstance(system, dict), 'expected system object')
    require(set(system) <= {'schema', 'curve', 'columns', 'rows', 'rhs'} and
            {'schema', 'curve', 'columns', 'rows'} <= set(system), 'invalid system fields')
    require(system['schema'] in ('ecdlp-participant/sieve-linear-system/v1',
                                 'ecdlp-participant/sieve-linear-system/v2'), 'invalid system schema')
    ell = ORDERS[system['curve']]
    n, source = system['columns'], system['rows']
    require(type(n) is int and 1 <= n <= MAX_LOG_COLUMNS and isinstance(source, list) and
            1 <= len(source) <= MAX_LOG_ROWS, 'invalid system dimensions')
    rows, terms = [], 0
    for entries in source:
        require(isinstance(entries, list), 'expected sparse row')
        terms += len(entries)
        require(terms <= MAX_LOG_TERMS, 'too many matrix terms')
        row = {}
        for entry in entries:
            require(isinstance(entry, list) and len(entry) == 2, 'invalid sparse entry')
            column, coefficient = entry
            require(type(column) is int and 0 <= column < n, 'invalid column')
            if isinstance(coefficient, str):
                require(system['schema'].endswith('/v2'), 'hex coefficient in legacy schema')
                value = hex_value(coefficient, ell)
            else:
                require(type(coefficient) is int and -2**63 <= coefficient < 2**63, 'invalid signed coefficient')
                value = coefficient % ell
            row[column] = (row.get(column, 0)+value) % ell
        rows.append({c: v for c, v in sorted(row.items()) if v})
    rhs = system.get('rhs')
    require(rhs is None or isinstance(rhs, list) and len(rhs) == len(source), 'invalid RHS')
    if rhs is not None:
        for value in rhs:
            hex_value(value, ell)
    canonical = {k: system[k] for k in ('schema', 'curve', 'columns', 'rows')}
    canonical['rhs'] = rhs
    digest = hashlib.sha256(json.dumps(canonical, separators=(',', ':')).encode()).hexdigest()
    return ell, n, rows, digest


def reduce(rows, n, ell, max_degree):
    rows = [dict(row) if row else None for row in rows]
    live_nonzeros = sum(len(row) for row in rows if row)
    fill_limit = 2 * live_nonzeros
    incidence = [set() for _ in range(n)]
    for r, row in enumerate(rows):
        for c in row or {}:
            incidence[c].add(r)
    queue, queued, eliminated = deque(range(n)), set(range(n)), set()
    pivots = trace = 0
    while queue:
        c = queue.popleft()
        queued.remove(c)
        if c in eliminated or not 0 < len(incidence[c]) <= max_degree:
            continue
        affected = sorted(incidence[c], key=lambda r: (len(rows[r]), r))
        pivot_id = affected[0]
        pivot = rows[pivot_id]
        if trace+len(pivot)-1 > 4000000:
            continue
        replacements = []
        next_nonzeros = live_nonzeros - len(pivot)
        if len(affected) > 1 and len(pivot) > 4096:
            continue
        too_wide = False
        for other_id in affected[1:]:
            other = rows[other_id]
            if len(other) > 4096:
                too_wide = True
                break
            a, b = pivot[c], other[c]
            merged = {j: (a*other.get(j, 0)-b*pivot.get(j, 0)) % ell for j in sorted(pivot.keys() | other.keys())}
            merged = {j: v for j, v in merged.items() if v}
            if len(merged) > 4096:
                too_wide = True
                break
            next_nonzeros += len(merged) - len(other)
            replacements.append((other_id, merged))
        if too_wide or next_nonzeros > fill_limit:
            continue
        touched = list(pivot)
        for j in pivot:
            incidence[j].remove(pivot_id)
        rows[pivot_id] = None
        for other_id, merged in replacements:
            for j in rows[other_id]:
                incidence[j].remove(other_id)
                touched.append(j)
            for j in merged:
                incidence[j].add(other_id)
                touched.append(j)
            rows[other_id] = merged or None
        live_nonzeros = next_nonzeros
        pivots += 1
        trace += len(pivot)-1
        eliminated.add(c)
        for j in touched:
            if j not in eliminated and j not in queued and len(incidence[j]) <= max_degree:
                queued.add(j)
                queue.append(j)
    free = [c for c in range(n) if c not in eliminated and not incidence[c]]
    require(not free, 'free columns preclude full rank')
    columns = [c for c in range(n) if c not in eliminated and incidence[c]]
    remap = {c: i for i, c in enumerate(columns)}
    rows = [{remap[c]: v for c, v in sorted(row.items())} for row in rows if row is not None]
    return rows, len(columns), pivots


def core_digest(rows, n):
    h = hashlib.sha256(b'ecdlp/sparse-rank-core/v1\n')
    h.update(f'{len(rows)} {n}\n'.encode())
    for r, row in enumerate(rows):
        for c, value in sorted(row.items()):
            h.update(f'{r} {c} {value:x}\n'.encode())
    return h.hexdigest()


def audit(system, proof):
    ell, original_n, rows, system_digest = prepare(system)
    fields(proof, ('schema', 'method', 'system_sha256', 'curve', 'columns', 'filter',
                   'pivots', 'core_rows', 'core_columns', 'core_sha256', 'witness'))
    require(proof['schema'] == 'ecdlp-participant/sieve-rank-certificate/v1' and
            proof['method'] in ('filtered-normal-cg-replay/v1', 'filtered-normal-cg-replay/v2'),
            'unsupported rank method')
    require(proof['system_sha256'] == system_digest and proof['curve'] == system['curve'], 'wrong system identity')
    require(type(proof['filter']) is bool, 'invalid filter flag')
    require(proof['method'] != 'filtered-normal-cg-replay/v2' or proof['filter'],
            'v2 rank method requires filtering')
    for key in ('columns', 'pivots', 'core_rows', 'core_columns'):
        require(type(proof[key]) is int, 'invalid dimension type')
    n, pivots = original_n, 0
    if proof['filter']:
        degree = 2 if proof['method'].endswith('/v1') else 3
        rows, n, pivots = reduce(rows, n, ell, degree)
    require((proof['columns'], proof['pivots'], proof['core_rows'], proof['core_columns']) ==
            (original_n, pivots, len(rows), n) and n+pivots == original_n, 'wrong reduction metadata')
    require(proof['core_sha256'] == core_digest(rows, n), 'wrong core hash')
    witness = proof['witness']
    require(isinstance(witness, dict), 'expected witness object')
    if n == 0:
        require(witness == {'kind': 'elimination'}, 'zero core needs elimination witness')
    else:
        fields(witness, ('kind', 'diagonal', 'start', 'gram'))
        require(witness['kind'] == 'conjugate' and len(rows) >= n, 'invalid conjugate witness')
        for key, count in (('diagonal', len(rows)), ('start', n), ('gram', n)):
            require(isinstance(witness[key], list) and len(witness[key]) == count, 'wrong witness dimensions')
        diagonal = [hex_value(v, ell) for v in witness['diagonal']]
        residual = [hex_value(v, ell) for v in witness['start']]
        gram = [hex_value(v, ell) for v in witness['gram']]
        require(all(diagonal) and all(gram), 'zero diagonal or Gram entry')
        direction = residual[:]
        norm = sum(v*v for v in residual) % ell
        # For small proofs also check all cross-Gram entries explicitly. The
        # large case uses the same exact CG orthogonality induction as native.
        basis = []
        for step in range(n):
            require(norm != 0, 'isotropic or early zero residual')
            weighted = [d*sum(v*direction[c] for c, v in row.items()) % ell for d, row in zip(diagonal, rows)]
            product = [0]*n
            for value, row in zip(weighted, rows):
                for c, v in row.items():
                    product[c] += value*v
            product = [v % ell for v in product]
            denominator = sum(a*b for a, b in zip(direction, product)) % ell
            require(denominator == gram[step] and denominator != 0, 'incorrect Gram replay')
            if n <= 32:
                require(all(sum(a*b for a, b in zip(previous, product)) % ell == 0 for previous in basis), 'directions are not conjugate')
                basis.append(direction[:])
            alpha = norm*pow(denominator, -1, ell) % ell
            residual = [(r-alpha*q) % ell for r, q in zip(residual, product)]
            if step+1 == n:
                require(not any(residual), 'incomplete final rank recurrence')
                break
            next_norm = sum(r*r for r in residual) % ell
            beta = next_norm*pow(norm, -1, ell) % ell
            direction = [(r+beta*d) % ell for r, d in zip(residual, direction)]
            norm = next_norm
    return dict(valid=True, full_column_rank=True, rank=original_n, pivots=pivots, core_columns=n,
                consistency_certified=False, field_logs_certified=False)


def read(path):
    with Path(path).open('rb') as stream:
        data = stream.read(MAX_LOG_BYTES+1)
    require(len(data) <= MAX_LOG_BYTES, 'rank input exceeds 256 MiB')
    return json.loads(data)


if __name__ == '__main__':
    try:
        print(json.dumps(audit(read(sys.argv[1]), read(sys.argv[2])), indent=2))
    except (ValueError, TypeError, OSError, IndexError, KeyError) as error:
        sys.exit(f'Invalid rank certificate: {error}')
