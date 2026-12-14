"""Independently rebuild Frobenius-reduced NFS logarithm equations.

Valid equations are not a full-rank certificate or recovered field logarithms.
"""
import hashlib
import json
from pathlib import Path
import sys
from audit_polynomial import require, FIELDS as POLYNOMIAL_FIELDS, resultant
from audit_relations import prepare as prepare_relations, audit_row, canonical_manifest, ordered, canonical_manifest_object, VerifiedFactorBase
from audit_units import prepare as prepare_units
from audit_schirokauer import full_map
from audit_unit_class import audit as audit_unit_class
from audit_quadratic_exceptions import contribution as exceptional_contribution

MAX_LOG_BYTES = 256 * 1024 * 1024
MAX_RELATION_ROWS = 200_000
MAX_RELATION_TERMS = 4_000_000
MAX_LOG_COLUMNS = 200_000


def digest(value):
    return hashlib.sha256(json.dumps(value, separators=(",", ":")).encode()).hexdigest()


def witness_polynomial(unit):
    require(isinstance(unit,dict),'expected a unit witness object')
    if unit.get('schema')=='ecdlp-participant/sieve-unit-maps/v1':
        return unit['polynomial']
    require(unit.get('schema')=='ecdlp-participant/sieve-unit-class/v1','unsupported unit witness')
    return unit['source']['manifest']['factor_base']['polynomial']


def prepare_witness(unit):
    require(isinstance(unit,dict),'expected a unit witness object')
    if unit.get('schema')=='ecdlp-participant/sieve-unit-maps/v1':
        ell,fields,degrees,maps=prepare_units(unit)
        require(unit['complete'],'missing unit-map rank witness')
        vectors=[list(map(lambda v:int(v,16),m['full_vector'])) for m in maps]
    else:
        audit_unit_class(unit)
        plan=prepare_relations(unit['source']['manifest'])
        fields,ell,degrees=plan[3],plan[4],plan[6]
        epsilon=[1,1,0,-1]
        require(resultant(fields[0],epsilon)==1,'unproved quartic unit')
        vectors=[full_map(epsilon,fields[0],ell,ell**degrees[0]-1),
                 [int(v,16) for v in unit['quadratic_full_vector']]]
    return ell,fields,degrees,witness_polynomial(unit),vectors


def generator(polynomial, ell):
    p = int(polynomial["characteristic"], 16)
    alpha = list(map(lambda s: int(s, 16), polynomial["root_in_pairing_field"]))
    g = list(map(int, polynomial["g"]))
    require(p % 8 == 3 and p+1 == 4*ell and g[0] == -g[2], "unsupported normalization parameters")
    def multiply(x, y):
        return [(x[0]*y[0]-x[1]*y[1]) % p, (x[0]*y[1]+x[1]*y[0]) % p]
    def power(x, n):
        out = [1, 0]
        while n:
            if n & 1:
                out = multiply(out, x)
            x = multiply(x, x)
            n >>= 1
        return out
    cube = power(alpha, 3)
    conjugate = [(-g[1]*pow(g[2], -1, p)-alpha[0]) % p, -alpha[1] % p]
    require(power(alpha, 4) == [p-1, 0] and cube == power(alpha, p) == conjugate, "incorrect Frobenius embeddings")
    epsilon = [(1+alpha[0]-cube[0]) % p, (alpha[1]-cube[1]) % p]
    require(power(epsilon, p+1) == [p-1, 0], "wrong relative unit norm")
    value = power(epsilon, 8)
    require(value != [1, 0] and power(value, ell) == [1, 0], "wrong field-logarithm generator")
    return list(map(lambda n: format(n, "x"), value))


def orbit(side, prime, root):
    require(prime > 2 and 0 < root < prime, "incorrect ordinary ideal")
    other = pow(root, 3, prime) if side == 0 else -pow(root, -1, prime) % prime
    require(other != root, "unexpected fixed ordinary ideal")
    return (side, prime, min(root, other)), (1 if root < other else -1)


def power_contribution(fields, side, power, row):
    if side == 1:
        local = exceptional_contribution(fields[1], power['prime'], row['a'], row['b'], power['exponent'])
        if local is not None:
            tag, exponent = local
            require(tag == power['root'], 'wrong exceptional logarithm branch')
            return ((2, power['prime'], 0), exponent) if exponent else None
    column, sign = orbit(side, power['prime'], power['root'])
    return column, sign*power['exponent']


def audit(directory):
    directory = Path(directory)
    def read(name):
        with (directory / name).open("rb") as stream:
            raw = stream.read(MAX_LOG_BYTES+1)
        require(len(raw) <= MAX_LOG_BYTES, "logarithm artifact exceeds 256 MiB")
        return json.loads(raw)
    source, system, meta = read("source.json"), read("system.json"), read("log-context.json")
    require(isinstance(source, dict), 'expected a relation source object')
    shared = source.get('schema') == 'ecdlp-participant/sieve-relation-sources/v2'
    multiple = shared or source.get('schema') == 'ecdlp-participant/sieve-relation-sources/v1'
    tokens = None
    if shared:
        ordered(source, ('schema', 'factor_bases', 'sources'))
        pool, items = source['factor_bases'], source['sources']
        require(isinstance(items,list) and 1 <= len(items) <= 4096 and isinstance(pool,list) and 1 <= len(pool) <= len(items), 'invalid shared source dimensions')
        verified = [VerifiedFactorBase(base) for base in pool]
        require(len({v.bytes for v in verified}) == len(pool), 'duplicate shared factor-base value')
        sources, tokens, indices, seen = [], [], [], set()
        for item in items:
            ordered(item, ('manifest', 'rows'))
            require(isinstance(item['manifest'],dict), 'invalid shared manifest')
            index = item['manifest'].get('factor_base')
            require(type(index) is int and 0 <= index < len(pool), 'invalid shared factor-base index')
            if index not in seen:
                require(index == len(seen), 'factor-base pool is not in first-use order')
                seen.add(index)
            manifest = dict(item['manifest']); manifest['factor_base'] = pool[index]
            sources.append(dict(manifest=manifest, rows=item['rows']))
            tokens.append(verified[index]); indices.append(index)
        require(len(seen) == len(pool), 'unused shared factor base')
    elif multiple:
        ordered(source, ('schema', 'sources'))
        sources = source['sources']
        require(isinstance(sources, list) and 2 <= len(sources) <= 64, 'invalid aggregate source count')
    else:
        ordered(source, ('manifest', 'rows'))
        sources = [source]
    ordered(meta, ("schema", "method", "source_sha256", "system_sha256", "unit_maps", "field_generator", "columns",
                   "source_rows", "zero_rows", "duplicate_rows", "full_field_logs_certified") +
                   (('aggregation',) if multiple else ()))
    exceptional = any(s['manifest'].get('quadratic_exceptions') is not None for s in sources)
    require(meta["schema"] == f"ecdlp-participant/sieve-log-system/v{2 if multiple else 1}" and meta["method"] == f"phi8-frobenius-anti-log/v{2 if exceptional else 1}",
            "unsupported log-system method")
    require(meta["full_field_logs_certified"] is False, "unproved field logarithm claim")
    ell, polynomials, degrees, polynomial, unit_vectors = prepare_witness(meta["unit_maps"])
    require(all(isinstance(s, dict) and isinstance(s.get('rows'), list) and s['rows'] for s in sources), 'wrong snapshot dimensions')
    source_rows = sum(len(s['rows']) for s in sources)
    require(source_rows <= MAX_RELATION_ROWS, 'aggregate row limit exceeded')
    require(sum(len(side) for s in sources for r in s["rows"] for side in r["powers"])+2*source_rows <= MAX_RELATION_TERMS,
            "snapshot exceeds term limit")
    canonical_sources, names = [], set()
    for source_index, s in enumerate(sources):
        ordered(s, ('manifest', 'rows'))
        relation_plan = prepare_relations(s['manifest'], verified_base=None if tokens is None else tokens[source_index])
        require(not relation_plan[9], 'quadratic-only relations cannot supply two-sided logarithm equations')
        require(digest(ordered(polynomial,POLYNOMIAL_FIELDS)) == s['manifest']['factor_base']['polynomial_sha256'], 'different polynomial identities')
        previous, canonical_rows = -1, []
        for row in s["rows"]:
            index = audit_row(row, relation_plan)
            require(index > previous, "unordered or repeated source rows")
            previous = index
            canonical = ordered(row, ("index", "a", "b", "forms", "powers", "quartic_two_exponent", "quadratic_denominator_exponent", "full_maps"))
            canonical["powers"] = [[ordered(p, ("prime", "root", "exponent")) for p in side] for side in row["powers"]]
            canonical_rows.append(canonical)
            for side, powers in enumerate(row["powers"]):
                for p in powers:
                    contribution = power_contribution(polynomials, side, p, row)
                    if contribution is not None: names.add(contribution[0])
        canonical_sources.append(dict(manifest=canonical_manifest_object(s['manifest'], None if tokens is None else tokens[source_index].value), rows=canonical_rows))
    if shared:
        compact = []
        for index, item in zip(indices, canonical_sources):
            manifest = dict(item['manifest']); manifest['factor_base'] = index
            compact.append(dict(manifest=manifest, rows=item['rows']))
        canonical_source = dict(schema=source['schema'], factor_bases=[v.value for v in verified], sources=compact)
    else:
        canonical_source = (dict(schema=source['schema'], sources=canonical_sources) if multiple else canonical_sources[0])
    require(len(json.dumps(canonical_source, separators=(',', ':')).encode()) <= MAX_LOG_BYTES, 'source payload exceeds 256 MiB')
    require(meta["source_sha256"] == digest(canonical_source), "source identity mismatch")
    names = sorted(names)
    columns = [dict(kind="ideal", side=s, prime=p, root=r) if s < 2 else dict(kind='quadratic-exceptional', prime=p)
               for s, p, r in names]+[dict(kind="quadratic-unit")]
    require(isinstance(meta["columns"], list), "invalid column list")
    for column in meta["columns"]:
        require(isinstance(column, dict), "invalid column record")
        if column.get("kind") == "ideal":
            ordered(column, ("kind", "side", "prime", "root"))
            require(all(type(column[k]) is int for k in ("side", "prime", "root")), "invalid ideal column types")
        elif column.get('kind') == 'quadratic-exceptional':
            ordered(column, ('kind', 'prime'))
            require(type(column['prime']) is int, 'invalid exceptional column type')
        else:
            require(column == dict(kind="quadratic-unit"), "unknown logarithm column")
    require(meta["columns"] == columns and len(columns) <= MAX_LOG_COLUMNS, "wrong ideal orbit columns")
    indices = {name: i for i, name in enumerate(names)}
    unit_column = len(names)
    unit_f,unit_g = unit_vectors
    inverse_f, inverse_g = pow((unit_f[1]-unit_f[3]) % ell, -1, ell), pow(unit_g[1], -1, ell)
    alpha = full_map([0, 1], polynomials[1], ell, ell**degrees[1]-1)[1]*inverse_g % ell
    alpha_half, eighth = alpha*pow(2, -1, ell) % ell, pow(8, -1, ell)
    rows, right, seen, zero, duplicates, refs = [], [], set(), 0, 0, []
    for source_index, row_index, row in ((i, j, r) for i, s in enumerate(sources) for j, r in enumerate(s['rows'])):
        values = {}
        for side, powers in enumerate(row["powers"]):
            for power in powers:
                contribution = power_contribution(polynomials, side, power, row)
                if contribution is None: continue
                column, exponent = contribution
                i = indices[column]
                values[i] = (values.get(i, 0)+(1 if side == 0 else -1)*exponent) % ell
        vectors = [[int(s, 16) for s in side] for side in row["full_maps"]]
        first = (vectors[0][1]-vectors[0][3])*inverse_f % ell
        second = vectors[1][1]*inverse_g % ell
        values[unit_column] = (alpha_half-second) % ell
        values = {i: v for i, v in values.items() if v}
        b = -first*eighth % ell
        if not values:
            require(b == 0, "contradictory zero equation")
            zero += 1
            continue
        pivot = min(values)
        scale = pow(values[pivot], -1, ell)
        equation = [[i, format(values[i]*scale % ell, "x")] for i in sorted(values)]
        b = format(b*scale % ell, "x")
        key = (tuple((i, c) for i, c in equation), b)
        if key in seen:
            duplicates += 1
            continue
        seen.add(key)
        rows.append(equation)
        right.append(b)
        refs.append(dict(source=source_index, row=row_index))
    expected = dict(schema="ecdlp-participant/sieve-linear-system/v2", curve=polynomial["curve"],
                    columns=len(columns), rows=rows, rhs=right)
    ordered(system, ("schema", "curve", "columns", "rows", "rhs"))
    require(type(system["columns"]) is int and isinstance(system["rows"], list), "invalid system dimensions")
    require(all(type(i) is int and isinstance(c, str) for row in system["rows"] for i, c in row), "invalid modular entry types")
    require(system == expected and meta["system_sha256"] == digest(expected), "incorrect logarithm equations")
    require(meta["field_generator"] == generator(polynomial, ell), "wrong generator or scale")
    require(all(type(meta[k]) is int for k in ("source_rows", "zero_rows", "duplicate_rows")), "invalid statistics type")
    require((meta["source_rows"], meta["zero_rows"], meta["duplicate_rows"]) == (source_rows, zero, duplicates), "incorrect row accounting")
    if multiple:
        aggregation = ordered(meta['aggregation'], ('source_sha256', 'equation_sources'))
        require(isinstance(aggregation['equation_sources'], list), 'invalid equation provenance')
        for ref in aggregation['equation_sources']:
            ordered(ref, ('source', 'row'))
            require(type(ref['source']) is int and type(ref['row']) is int, 'invalid provenance types')
        require(aggregation == dict(source_sha256=[digest(s) for s in canonical_sources], equation_sources=refs), 'incorrect source bindings or equation provenance')
    return dict(valid=True, curve=expected["curve"], equations=len(rows), columns=len(columns), duplicate_rows=duplicates,
                full_field_logs_certified=False, complete_nfs=False)


if __name__ == "__main__":
    try:
        print(json.dumps(audit(sys.argv[1]), indent=2))
    except (ValueError, TypeError, OSError, IndexError, KeyError) as error:
        sys.exit(f"Invalid logarithm system: {error}")
