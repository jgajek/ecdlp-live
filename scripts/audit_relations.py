"""Stream an independent exact-integer audit of native smooth ideal relations.

Run only while the collector is stopped. Does not alter or repair the journal.
This verifies saved rows, not a complete NFS system or exhaustive grid coverage.
"""
import hashlib
import json
import math
from pathlib import Path
import sys
from audit_factor_base import audit as audit_factor_base
from audit_polynomial import FIELDS, decimal, require, resultant
from audit_schirokauer import full_map
from audit_cofactor import prime64
from audit_quadratic_exceptions import contribution as exceptional_contribution

QUADRATIC_METHODS = ('primitive-ordinary-smooth-quadratic-unit/v1',
                     'primitive-large-prime-quadratic-unit/v1',
                     'primitive-special-q-smooth-quadratic-unit/v1',
                     'primitive-special-q-large-prime-quadratic-unit/v1')


def ordered(record, fields):
    require(isinstance(record, dict) and set(record) == set(fields), "unknown or missing fields")
    return {key: record[key] for key in fields}


def canonical_factor_base(value):
    base = ordered(value, ("schema", "coverage", "polynomial_sha256", "polynomial", "bound", "sides"))
    base["polynomial"] = ordered(base["polynomial"], FIELDS)
    base["sides"] = [dict(ordinary=[ordered(e, ("prime", "roots")) for e in ordered(side, ('ordinary','exceptional'))["ordinary"]],
                          exceptional=[ordered(e, ("prime", "divides_leading_coefficient", "divides_discriminant"))
                                       for e in side["exceptional"]]) for side in base["sides"]]
    return base


class VerifiedFactorBase:
    def __init__(self, value):
        audit_factor_base(value)
        self.value = canonical_factor_base(value)
        self.bytes = json.dumps(self.value, separators=(',', ':')).encode()

    def check(self, value):
        require(json.dumps(canonical_factor_base(value), separators=(',', ':')).encode() == self.bytes,
                'factor base changed after verification')


def canonical_manifest_object(job, base_override=None):
    fields = ("schema", "method", "factor_base", "radius", "b_max", "quadratic_denominator")
    job = ordered(job, fields + tuple(key for key in ('large_primes', 'special_q', 'cofactor_seed', 'quadratic_root', 'quadratic_exceptions', 'b_min') if key in job))
    if job.get('b_min') is None: job.pop('b_min', None)
    else: uint(job['b_min'], 1, job['b_max'])
    if job.get('quadratic_exceptions') is None:
        job.pop('quadratic_exceptions', None)
    else:
        require(job['quadratic_exceptions'] == 'maximal-order-anti-v1', 'unsupported exceptional arithmetic version')
    if 'quadratic_root' in job:
        require(type(job['quadratic_root']) is bool, 'invalid sampling rule')
        if not job['quadratic_root']: job.pop('quadratic_root')
    if job.get('cofactor_seed') is None:
        job.pop('cofactor_seed', None)
    else:
        require(job['cofactor_seed']=='norm-v1' and job.get('large_primes') is not None, 'unknown or inapplicable cofactor seed rule')
    if job.get("large_primes") is not None:
        job["large_primes"] = ordered(job["large_primes"], ("bound", "max_per_side", "cofactor_work"))
    else:
        job.pop("large_primes", None)
    if job.get('special_q') is not None:
        job['special_q'] = ordered(job['special_q'], ('side', 'prime', 'root', 'basis'))
    else:
        job.pop('special_q', None)
    job["factor_base"] = canonical_factor_base(job["factor_base"]) if base_override is None else base_override
    job["quadratic_denominator"] = ordered(job["quadratic_denominator"], ("norm", "theta_polynomial", "theta_shift"))
    return job


def canonical_manifest(job):
    return json.dumps(canonical_manifest_object(job), separators=(",", ":")).encode()


def bounded_json(path):
    with Path(path).open('rb') as stream:
        raw = stream.read(64*1024*1024+1)
    require(len(raw)<=64*1024*1024, 'manifest or factor base exceeds 64 MiB')
    return json.loads(raw)


def base_reference(root, digest):
    require(isinstance(digest,str) and len(digest)==64 and
            all(c in '0123456789abcdef' for c in digest), 'invalid shared factor-base digest')
    base = bounded_json(Path(root)/'bases'/(digest+'.json'))
    encoded = json.dumps(canonical_factor_base(base),separators=(',',':')).encode()
    require(hashlib.sha256(encoded).hexdigest()==digest, 'shared factor-base digest mismatch')
    return base


def audit_storage(root, expected_base, shared):
    root=Path(root)
    if not shared:
        require(not (root/'storage.json').exists() and not (root/'bases').exists(),
                'unexpected shared base pool or policy')
        return
    policy=ordered(bounded_json(root/'storage.json'),('schema','factor_base_sha256'))
    require(policy['schema']=='ecdlp-participant/sieve-batch-storage/v1', 'unsupported batch storage policy')
    saved=base_reference(root,policy['factor_base_sha256'])
    require(canonical_factor_base(saved)==canonical_factor_base(expected_base), 'shared base differs from batch')


def load_manifest(directory, shared=None):
    directory=Path(directory);saved=bounded_json(directory/'manifest.json')
    require(isinstance(saved,dict), 'expected a relation manifest object')
    is_shared=saved.get('schema')=='ecdlp-participant/sieve-relation-manifest/v1'
    if shared is not None:require(is_shared==shared, 'child storage mode differs from batch')
    if not is_shared:return saved
    saved=ordered(saved,('schema','manifest'));job=saved['manifest']
    require(directory.parent.name=='jobs' and len(directory.name)==6 and
            all(c in '0123456789' for c in directory.name) and int(directory.name)<4096,
            'shared child must remain in its batch jobs/NNNNNN directory')
    require(isinstance(job,dict) and 'factor_base' in job, 'missing shared manifest')
    return dict(job,factor_base=base_reference(directory.parent.parent,job['factor_base']))


def uint(n, low, high):
    require(type(n) is int and low <= n <= high, "integer outside its range")
    return n


def sampling_slope(fields, basis, radius, b_max, enabled):
    if not enabled: return None
    g=fields[1]
    def norm(i,j):
        a,b=(basis[0][k]*i+basis[1][k]*j for k in range(2))
        return g[2]*a*a-g[1]*a*b+g[0]*b*b
    aa,cc=norm(1,0),norm(0,1)
    bb=norm(1,1)-aa-cc
    delta=bb*bb-4*aa*cc
    require(aa and delta>0,'quadratic-root strip requires a real nondegenerate norm')
    scale=2**32
    linear=-bb*(1 if aa>0 else -1)
    radicand=delta*scale*scale
    root=math.isqrt(radicand)
    radical=root if linear<=0 else -root-int(root*root!=radicand)
    slope=(linear*scale+radical)//(2*abs(aa))
    require(abs(slope*b_max//scale)+radius<=2**31-1,'strip exceeds native lattice coordinates')
    for k in range(2):
        x,y=basis[0][k],basis[1][k]
        bound=(abs(x*slope+y*scale)*b_max+scale-1)//scale+abs(x)*(radius+1)
        require(bound<=1000000,'strip transformed coefficients exceed one million')
    return slope


def prepare(job, verified_base=None):
    raw = canonical_manifest(job)
    plan = job.get("large_primes")
    quadratic_only = job['method'] in QUADRATIC_METHODS
    special = job.get('special_q')
    method = (QUADRATIC_METHODS[int(plan is not None)] if quadratic_only else
              "primitive-large-prime-phi8-quadratic/v1" if plan is not None else "primitive-ordinary-smooth-phi8-quadratic/v1")
    if special is not None:
        method = (QUADRATIC_METHODS[2+int(plan is not None)] if quadratic_only else
                  'primitive-special-q-large-prime-phi8-quadratic/v1' if plan is not None else
                  'primitive-special-q-smooth-phi8-quadratic/v1')
    require(job["schema"] == "ecdlp-participant/sieve-relations/v1" and job["method"] == method, "unsupported collection")
    radius = uint(job["radius"], 1, 1000000)
    b_max = uint(job["b_max"], 1, 1000000)
    b_min = uint(job.get('b_min', 1), 1, b_max)
    base = job["factor_base"]
    if verified_base is None:
        audit_factor_base(base)
    else:
        require(isinstance(verified_base, VerifiedFactorBase), 'unproved factor-base cache')
        verified_base.check(base)
    poly = base["polynomial"]
    f, g = [list(map(decimal, poly[key])) for key in ("f", "g")]
    require(f == [1, 0, 0, 0, 1] and len(g) == 3, "unsupported polynomial family")
    v, u = g[2], g[1]
    exceptions = job.get('quadratic_exceptions') is not None
    require(not exceptions or g[0] == -v, 'unsupported exceptional polynomial')
    require(0 < v < 2**256 and abs(u) < 2**256 and g[0] in (-v, v), "unsupported coefficient range")
    d = u*u-4*g[0]*v
    require(math.gcd(u, v) == math.gcd(v, d) == 1, "unproved denominator ideal")
    require(job["quadratic_denominator"] == dict(norm=str(v), theta_polynomial=[str(g[0]*v), str(u), "1"],
                                                theta_shift=str(u)), "incorrect denominator ideal")
    order = int(poly["subgroup_order"], 16)
    require(base["bound"] < order, "factor-base primes must be below ell")
    if plan is not None:
        uint(plan["bound"], base["bound"]+1, min(10**12, order-1))
        uint(plan["max_per_side"], 1, 3)
        uint(plan["cofactor_work"], 1, 1000000000)
    require(v % order and d % order, "ramified or nonintegral ell-adic input")
    ideals = [{(e["prime"], r) for e in side["ordinary"] for r in e["roots"]} for side in base["sides"]]
    if special is not None:
        side = uint(special['side'], 0, 1)
        require(not quadratic_only or side == 1, 'quadratic-only special-q must use the quadratic side')
        q = uint(special['prime'], 2, 10**12)
        r = uint(special['root'], 0, q-1)
        if q <= base['bound']:
            require((q, r) in ideals[side], 'unrecognized special-q ideal')
        else:
            require(plan is not None and q <= plan['bound'], 'special-q is outside the large-prime plan')
            require(prime64(q), 'special-q is composite')
            chosen = (f, g)[side]
            require(chosen[-1] % q and sum(c*pow(r,i,q) for i,c in enumerate(chosen)) % q == 0 and
                    sum(i*c*pow(r,i-1,q) for i,c in enumerate(chosen) if i) % q != 0,
                    'special-q is not an ordinary simple root')
            require(side == 0 or math.gcd(q,v*d) == 1, 'exceptional quadratic special-q')
        basis = special['basis']
        require(isinstance(basis, list) and len(basis) == 2 and
                all(isinstance(v, list) and len(v) == 2 for v in basis), 'wrong lattice dimension')
        for vector in basis:
            for x in vector:
                uint(x, -q, q)
            require((vector[0]+r*vector[1]) % q == 0, 'basis misses special-q ideal')
        x, y = basis
        require(abs(x[0]*y[1]-x[1]*y[0]) == q, 'wrong special-q lattice determinant')
        xx, yy, xy = sum(t*t for t in x), sum(t*t for t in y), sum(a*b for a,b in zip(x,y))
        require(0 < xx <= yy and 2*abs(xy) <= xx, 'lattice basis is not Gauss reduced')
        if not job.get('quadratic_root',False):
            require(all(abs(x[k])*radius+abs(y[k])*b_max <= 1000000 for k in range(2)),
                    'transformed coefficient bound exceeds one million')
    slope=sampling_slope([f,g],special['basis'] if special else [[1,0],[0,1]],radius,b_max,job.get('quadratic_root',False))
    degrees = [1 if order % 8 == 1 else 2, 1 if pow(d % order, (order-1)//2, order) == 1 else 2]
    return raw, radius, b_max, [f, g], order, ideals, degrees, plan, base["bound"], quadratic_only, special, slope, exceptions, b_min


def audit_row(row, context):
    _, radius, b_max, fields, order, ideals, degrees, plan, bound, quadratic_only, special, slope, exceptions, b_min = context
    ordered(row, ("index", "a", "b", "forms", "powers", "quartic_two_exponent",
                  "quadratic_denominator_exponent", "full_maps"))
    index = uint(row["index"], 0, (2*radius+1)*(b_max-b_min+1)-1)
    i, j = index % (2*radius+1)-radius, index // (2*radius+1)+b_min
    if slope is not None: i+=slope*j//2**32
    a = uint(row['a'], -1000000 if special or slope is not None else -radius, 1000000 if special or slope is not None else radius)
    b = uint(row['b'], 1, 1000000 if special else b_max)
    if special is None:
        require((a, b) == (i, j), 'incorrect relation position')
    else:
        x, y = special['basis']
        expected_a, expected_b = x[0]*i+y[0]*j, x[1]*i+y[1]*j
        if expected_b < 0:
            expected_a, expected_b = -expected_a, -expected_b
        require((a, b) == (expected_a, expected_b), 'incorrect special-q relation position')
    v, u = fields[1][2], fields[1][1]
    d = u*u-4*fields[1][0]*v
    require(math.gcd(a, b) == 1 and (exceptions or math.gcd(b, v) == 1), "pair is not primitive or b meets denominator")
    forms = [resultant(poly, [a, b]) for poly in fields]
    require(row["forms"] == list(map(str, forms)) and all(forms), "wrong integer resultants")
    require(exceptions or math.gcd(forms[1], v*d) == 1, "unhandled quadratic exceptional prime")
    two = int(a % 2 and b % 2)
    require(type(row["quartic_two_exponent"]) is int and row["quartic_two_exponent"] == two,
            "wrong ramified-two valuation")
    require(type(row["quadratic_denominator_exponent"]) is int and row["quadratic_denominator_exponent"] == -1,
            "missing nonmonic denominator")
    require(isinstance(row["powers"], list) and len(row["powers"]) == 2, "wrong side dimensions")
    norm_bits = (128 if (abs(u) + 2*v)*10**12 <= 2**127-1 else
                 192 if max(v.bit_length(), abs(u).bit_length()) <= 128 else 320)
    for side, powers in enumerate(row["powers"]):
        require(isinstance(powers, list) and len(powers) <= norm_bits, "too many factors")
        if quadratic_only and side == 0:
            require(powers == [], 'quadratic-only row supplies quartic factors')
            continue
        previous, product, large_count = 0, (2**two if side == 0 else 1), 0
        for power in powers:
            ordered(power, ("prime", "root", "exponent"))
            q = uint(power["prime"], 2, plan["bound"] if plan else bound)
            root = uint(power["root"], 0, q if exceptions and side == 1 else q-1)
            exponent = uint(power["exponent"], 1, norm_bits)
            local = exceptional_contribution(fields[1], q, a, b, exponent) if exceptions and side == 1 else None
            require(q > previous and ((a+b*root) % q == 0 if local is None else root == local[0]), "duplicated or incorrect ideal")
            if q <= bound:
                require(local is not None or (q, root) in ideals[side], "unrecognized small ideal")
            else:
                require(plan is not None and prime64(q), "unproved large prime")
                large_count += exponent
                poly = fields[side]
                derivative = [i*x for i, x in enumerate(poly) if i]
                evaluate = lambda f: sum(x*pow(root, i, q) for i, x in enumerate(f)) % q
                require(large_count <= plan["max_per_side"] and (local is not None or (poly[-1] % q and
                        (256 if side == 0 else d) % q and evaluate(poly) == 0 and evaluate(derivative))),
                        "large-prime root, exception or multiplicity mismatch")
            product *= q**exponent
            require(product.bit_length() <= norm_bits, "factor product exceeds norm bound")
            previous = q
        require(product == abs(forms[side]), "incomplete norm factorization")
    expected = [[] if quadratic_only and side == 0 else
                [format(x, "x") for x in full_map([a, b], poly, order, order**degree-1)]
                for side, (poly, degree) in enumerate(zip(fields, degrees))]
    require(row["full_maps"] == expected, "incorrect Schirokauer vectors")
    return index


def frames(directory, context=None):
    """Yield verified frames without keeping earlier rows in memory."""
    directory = Path(directory)
    if context is None:
        context = prepare(load_manifest(directory))
    identity = hashlib.sha256(context[0]).digest()
    cursor = 0
    total = (2*context[1]+1)*(context[2]-context[13]+1)
    with (directory / "relations.bin").open("rb") as stream:
        require(stream.read(40) == b"ECDREL01"+identity, "wrong or truncated journal identity")
        while True:
            size = stream.read(4)
            if not size:
                return
            require(len(size) == 4, "torn final frame length")
            length = int.from_bytes(size, "little")
            require(0 < length <= 8*1024*1024, "frame exceeds limit")
            payload, digest = stream.read(length), stream.read(32)
            require(len(payload) == length and len(digest) == 32, "torn final frame")
            require(hashlib.sha256(identity+size+payload).digest() == digest, "bad frame checksum")
            frame = json.loads(payload)
            ordered(frame, ("from", "to", "rows"))
            require(type(frame["from"]) is int and frame["from"] == cursor, "discontinuous cursor")
            uint(frame["to"], cursor+1, total)
            require(isinstance(frame["rows"], list) and len(frame["rows"]) <= 128, "frame has too many rows")
            previous = cursor-1
            for row in frame["rows"]:
                index = audit_row(row, context)
                require(previous < index < frame["to"], "misplaced or repeated row")
                previous = index
            cursor = frame["to"]
            yield frame


def audit(directory):
    rows = cursor = 0
    for frame in frames(directory):
        rows += len(frame["rows"])
        cursor = frame["to"]
    return dict(valid=True, rows=rows, next_index=cursor, complete_nfs_logarithm_system=False)


if __name__ == "__main__":
    try:
        print(json.dumps(audit(Path(sys.argv[1])), indent=2))
    except (ValueError, TypeError, OSError, IndexError, KeyError) as error:
        sys.exit(f"Invalid relations: {error}")
