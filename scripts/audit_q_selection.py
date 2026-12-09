"""Independently check the first ordinary ideals selected from a prime interval.

Uses Python integers and a separate square-root implementation. Quartic roots
use two successive square roots, rather than the native primitive-root method.
Checks the saved polynomial/base, prime/root order, lattice and geometry; does
not certify collector effort, matrix rank or a complete NFS solution.
"""
import argparse
import hashlib
import json
import math
from pathlib import Path
from audit_cofactor import prime64
from audit_ecdsa import modular_sqrt
from audit_relations import prepare, ordered, uint, canonical_manifest, audit_storage
from audit_polynomial import require
from audit_field_logs import canonical_context
from audit_log_system import digest


def roots(poly, side, q):
    if poly[-1] % q == 0:
        return []
    if side == 0:
        require(poly == [1,0,0,0,1], 'unsupported quartic')
        if q % 8 != 1:
            return []
        i = modular_sqrt(q-1, q)
        a, b = modular_sqrt(i, q), modular_sqrt(-i, q)
        return sorted([a, -a % q, b, -b % q])
    a,b,c = poly[2],poly[1],poly[0]
    d = (b*b-4*a*c) % q
    if not d or pow(d, (q-1)//2, q) != 1:
        return []
    square = modular_sqrt(d, q)
    inv = pow(2*a, -1, q)
    return sorted([(-b+square)*inv % q, (-b-square)*inv % q])


def reduced_basis(q, r):
    x, y = [q, 0], [-r, 1]
    while True:
        norm = lambda v: sum(a*a for a in v)
        if norm(y) < norm(x): x, y = y, x
        denominator = norm(x)
        product = sum(a*b for a,b in zip(x,y))
        quotient, remainder = divmod(product, denominator)
        if 2*remainder > denominator: quotient += 1
        if not quotient: return [x, y]
        y = [b-quotient*a for a,b in zip(x,y)]


def keep_frobenius(q, r):
    conjugate = -pow(r, -1, q) % q
    if r <= conjugate: return True
    actual, other = reduced_basis(q,r), reduced_basis(q,conjugate)
    return not all(v == [-b,a] or v == [b,-a] for v,(a,b) in zip(actual,other))


def adaptive_end(fields, basis, radius, first, last, physical_limit=1000000):
    """Invert each rational envelope directly (native code uses binary search)."""
    g = fields[1]
    def norm(i,j):
        a,b = (basis[0][k]*i+basis[1][k]*j for k in range(2))
        return g[2]*a*a-g[1]*a*b+g[0]*b*b
    a,c = norm(1,0),norm(0,1)
    b = norm(1,1)-a-c
    delta = b*b-4*a*c
    require(a and delta>0, 'adaptive q requires a real nondegenerate norm')
    scale = 2**32
    linear = -b*(1 if a>0 else -1)
    root = math.isqrt(delta*scale*scale)
    radical = root if linear<=0 else -root-int(root*root!=delta*scale*scale)
    slope = (linear*scale+radical)//(2*abs(a))
    lattice_room = 2**31-1-radius
    if slope>0:
        last = min(last, ((lattice_room+1)*scale-1)//slope)
    elif slope<0:
        last = min(last, lattice_room*scale//-slope)
    for x,y in zip(*basis):
        room = physical_limit-abs(x)*(radius+1)
        if room<0: return None
        coefficient = abs(x*slope+y*scale)
        if coefficient:
            last = min(last,room*scale//coefficient)
    return last if last>=first else None


def rectangular_end(fields, basis, radius, first, last, physical_limit=1000000):
    """Intersect the two exact signed rectangular endpoint inequalities."""
    for x,y in zip(*basis):
        room = physical_limit-abs(x)*radius
        if room<0: return None
        if y: last = min(last,room//abs(y))
    return last if last>=first else None


def audit(directory, minimum, maximum, limit, frobenius=False, missing_logs=None):
    require(type(minimum) is int and type(maximum) is int and 3 <= minimum <= maximum <= 10**12 and
            maximum-minimum < 1000000 and type(limit) is int and 1 <= limit <= 4096, 'invalid bounded selection request')
    with (Path(directory)/'batch.json').open('rb') as stream:
        raw = stream.read(64*1024*1024+1)
    require(len(raw) <= 64*1024*1024, 'batch plan exceeds 64 MiB')
    saved = json.loads(raw)
    shared = saved.get('share_base', False)
    if 'share_base' in saved: require(shared is True, 'noncanonical shared storage flag')
    adaptive = saved.get('schema')=='ecdlp-participant/sieve-batch/v3'
    physical = saved.get('schema')=='ecdlp-participant/sieve-batch/v4'
    fitted = adaptive or physical
    plan = ordered(saved, ('schema','template','ideals')+(('q_b_max',) if fitted else ())+
                   (('physical_bound',) if physical else ())+(('share_base',) if shared else ()))
    require(plan['schema'] in ('ecdlp-participant/sieve-batch/v1','ecdlp-participant/sieve-batch/v3',
                              'ecdlp-participant/sieve-batch/v4'), 'unsupported batch schema')
    physical_limit = uint(plan['physical_bound'],1,1000000) if physical else 1000000
    template = dict(plan['template'])
    if adaptive:
        require(template.get('quadratic_root') is True and not frobenius, 'invalid adaptive mode')
    if fitted:
        require(template.get('large_primes') is None or template.get('cofactor_seed')=='norm-v1', 'fitted cofactors require norm-based seeds')
        template['quadratic_root'] = False
    context = prepare(template)
    audit_storage(directory,template['factor_base'],shared)
    known = set()
    if missing_logs is not None:
        logs = Path(missing_logs)
        with (logs/'log-context.json').open('rb') as stream:
            raw = stream.read(64*1024*1024+1)
        require(len(raw)<=64*1024*1024, 'log context exceeds 64 MiB')
        log_context = json.loads(raw)
        with (logs/'field-logs.json').open('rb') as stream:
            raw = stream.read(64*1024*1024+1)
        require(len(raw)<=64*1024*1024, 'field-log record exceeds 64 MiB')
        record = json.loads(raw)
        require(record['context_sha256']==digest(canonical_context(log_context)),
                'field-log record does not bind the log context')
        unit_maps = log_context['unit_maps']
        log_polynomial = (unit_maps['polynomial_sha256'] if unit_maps['schema']=='ecdlp-participant/sieve-unit-maps/v1'
                          else unit_maps['source']['manifest']['factor_base']['polynomial_sha256'])
        require(log_polynomial==template['factor_base']['polynomial_sha256'],
                'missing-log bundle and batch use different polynomials')
        require(len(log_context['columns'])==len(record['values']),
                'field-log values do not cover the context columns')
        for column in log_context['columns']:
            if column['kind']=='ideal':
                q, r, ideal_side = column['prime'], column['root'], column['side']
                conjugate = pow(r,3,q) if ideal_side==0 else -pow(r,-1,q)%q
                require(r==min(r,conjugate), 'noncanonical logged ideal orbit')
                known.add((ideal_side,q,r))
    _, radius, b_max, fields, _, small_ideals, _, large, bound, quadratic_only, special, _ = context[:12]
    shaped=plan['template'].get('quadratic_root',False)
    if frobenius:
        require(not shaped,'Frobenius grid suppression is not proved for root strips')
        require(fields[0]==[1,0,0,0,1] and fields[1][0]==-fields[1][2], 'unsupported Frobenius family')
        require(large is None or plan['template'].get('cofactor_seed')=='norm-v1', 'Frobenius grid suppression requires norm-based cofactor seeds')
    require(not quadratic_only and special is None, 'expected two-sided batch template')
    require(isinstance(plan['ideals'],list) and 0 < len(plan['ideals']) <= limit, 'wrong selected ideal count')
    ends = plan.get('q_b_max')
    if fitted:
        require(isinstance(ends,list) and len(ends)==len(plan['ideals']), 'wrong adaptive end count')
    fit = adaptive_end if shaped else rectangular_end
    side = uint(plan['ideals'][0]['side'],0,1)
    chosen = []
    canonical_ideals = []
    for index,ideal in enumerate(plan['ideals']):
        canonical_ideals.append(ordered(ideal, ('side','prime','root','basis')))
        require(uint(ideal['side'],0,1)==side, 'selection changes polynomial side')
        q = uint(ideal['prime'],minimum,maximum)
        r = uint(ideal['root'],1,q-1)
        require(prime64(q), 'selected q is composite')
        if q <= bound:
            require((q,r) in small_ideals[side], 'q is absent from the ordinary factor base')
        else:
            require(large is not None and q <= large['bound'], 'q exceeds its large-prime allowance')
        poly = fields[side]
        require(sum(c*pow(r,i,q) for i,c in enumerate(poly)) % q == 0 and
                sum(i*c*pow(r,i-1,q) for i,c in enumerate(poly) if i) % q != 0, 'not a simple polynomial root')
        basis = ideal['basis']
        require(isinstance(basis,list) and len(basis)==2 and all(isinstance(v,list) and len(v)==2 for v in basis), 'wrong lattice dimension')
        for v in basis:
            for x in v: uint(x,-q,q)
            require((v[0]+r*v[1]) % q == 0, 'basis misses the ideal')
        x,y = basis
        xx,yy,xy = sum(v*v for v in x),sum(v*v for v in y),sum(a*b for a,b in zip(x,y))
        require(abs(x[0]*y[1]-x[1]*y[0])==q and 0 < xx <= yy and 2*abs(xy)<=xx, 'incorrect reduced lattice')
        end = uint(ends[index],context[13],b_max) if fitted else b_max
        if fitted:
            require(end==fit(fields,basis,radius,context[13],b_max,physical_limit), 'noncanonical fitted end')
        if shaped:
            from audit_relations import sampling_slope
            sampling_slope(fields,basis,radius,end,True)
        else:
            require(all(abs(x[k])*radius+abs(y[k])*end <= physical_limit for k in range(2)), 'transformed coordinates exceed the limit')
        if frobenius or fitted:
            require(basis == reduced_basis(q,r), 'unexpected canonical q grid for Frobenius selection')
        chosen.append((q,r))
    expected = []
    for q in range(minimum, maximum+1):
        if not prime64(q):
            continue
        candidates = roots(fields[side],side,q)
        if frobenius:
            require(all(-pow(r,-1,q) % q in candidates for r in candidates), 'root set is not Frobenius closed')
        for r in candidates:
            if frobenius and not keep_frobenius(q,r): continue
            conjugate = pow(r,3,q) if side==0 else -pow(r,-1,q)%q
            if (side,q,min(r,conjugate)) in known: continue
            if fitted and fit(fields,reduced_basis(q,r),radius,context[13],b_max,physical_limit) is None: continue
            expected.append((q,r))
            if len(expected)==limit:
                break
        if len(expected)==limit:
            break
    require(chosen==expected, 'generated ideals differ from the complete ordered prefix')
    canonical = dict(schema=plan['schema'], template=json.loads(canonical_manifest(plan['template'])), ideals=canonical_ideals)
    if fitted: canonical['q_b_max'] = ends
    if physical: canonical['physical_bound'] = physical_limit
    if shared: canonical['share_base'] = True
    result = dict(valid=True, curve=canonical['template']['factor_base']['polynomial']['curve'], side=side,
        minimum=minimum, maximum=maximum, maximum_ideals=limit, selected_ideals=len(chosen),
        plan_sha256=hashlib.sha256(json.dumps(canonical,separators=(',',':')).encode()).hexdigest(),
        complete_nfs=False, scope='Selection and ordinary ideal/lattice validation only; no relation coverage or rank claim.')
    if frobenius: result['frobenius_q'] = True
    if missing_logs is not None: result['missing_logs'] = True
    if fitted:
        result.update(trimmed_jobs=sum(end<b_max for end in ends),
                      planned_grid_points=(2*radius+1)*sum(end-context[13]+1 for end in ends))
    if adaptive: result['adaptive_q'] = True
    if physical: result['physical_bound'] = physical_limit
    if shared: result['share_base'] = True
    return result


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory',type=Path)
    parser.add_argument('--q-min',type=int,required=True)
    parser.add_argument('--q-max',type=int,required=True)
    parser.add_argument('--jobs',type=int,default=32)
    parser.add_argument('--frobenius-q',action='store_true')
    parser.add_argument('--missing-logs',type=Path)
    args=parser.parse_args()
    try:
        print(json.dumps(audit(args.directory,args.q_min,args.q_max,args.jobs,args.frobenius_q,args.missing_logs),indent=2))
    except (ValueError,TypeError,KeyError,OSError,IndexError) as error:
        parser.exit(1,f'Invalid q selection: {error}\n')
