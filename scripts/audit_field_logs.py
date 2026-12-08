"""Independently certify the virtual ideal logs in a self-contained native bundle.

Rechecks all source equations, full rank, residuals, bindings and the actual
quadratic unit image. No participant proof or individual descent is supplied.
"""
import json
import math
from pathlib import Path
import sys
from audit_log_system import audit as audit_equations, digest, witness_polynomial
from audit_rank import audit as audit_rank, prepare as prepare_system, read
from audit_polynomial import FIELDS as POLYNOMIAL_FIELDS, hex_value, require
from audit_relations import ordered
from audit_unit_class import audit as audit_unit_class, canonical as canonical_unit_class


def canonical_context(meta):
    context = ordered(meta, ('schema', 'method', 'source_sha256', 'system_sha256', 'unit_maps',
                             'field_generator', 'columns', 'source_rows', 'zero_rows', 'duplicate_rows',
                             'full_field_logs_certified') + (('aggregation',) if meta.get('schema') ==
                             'ecdlp-participant/sieve-log-system/v2' else ()))
    if meta['unit_maps'].get('schema')=='ecdlp-participant/sieve-unit-class/v1':
        unit=canonical_unit_class(meta['unit_maps'])
    else:
        unit=canonical_pell(meta['unit_maps'])
    context['unit_maps'] = unit
    context['columns'] = [ordered(c, ('kind', 'side', 'prime', 'root')) if c['kind'] == 'ideal'
                          else ordered(c, ('kind', 'prime')) if c['kind'] == 'quadratic-exceptional'
                          else ordered(c, ('kind',)) for c in meta['columns']]
    if 'aggregation' in context:
        aggregation = ordered(context['aggregation'], ('source_sha256', 'equation_sources'))
        aggregation['equation_sources'] = [ordered(r, ('source', 'row')) for r in aggregation['equation_sources']]
        context['aggregation'] = aggregation
    return context


def canonical_pell(proof):
    unit = ordered(proof, ('schema', 'method', 'polynomial_sha256', 'polynomial', 'steps',
                                     'state', 'period_complete', 'quadratic_norm', 'quadratic_residue_coefficients',
                                     'quartic', 'quadratic', 'complete', 'stop_reason'))
    unit['polynomial'] = ordered(unit['polynomial'], POLYNOMIAL_FIELDS)
    unit['state'] = ordered(unit['state'], ('m', 'd', 'a', 'convergents'))
    for key in ('quartic', 'quadratic'):
        unit[key] = ordered(unit[key], ('full_vector', 'projection', 'inverse_image'))
    return unit


def canonical_rank(proof):
    rank = ordered(proof, ('schema', 'method', 'system_sha256', 'curve', 'columns', 'filter',
                           'pivots', 'core_rows', 'core_columns', 'core_sha256', 'witness'))
    keys = ('kind',) if proof['witness']['kind'] == 'elimination' else ('kind', 'diagonal', 'start', 'gram')
    rank['witness'] = ordered(proof['witness'], keys)
    return rank


def unit_image(unit):
    if unit.get('schema')=='ecdlp-participant/sieve-unit-class/v1':
        audit_unit_class(unit)
        p=int(witness_polynomial(unit)['characteristic'],16)
        return [hex_value(v,p) for v in unit['quadratic_field_image']]
    poly = unit['polynomial']
    p = int(poly['characteristic'], 16)
    g = list(map(int, poly['g']))
    D = g[1]*g[1]-4*g[0]*g[2]
    root = math.isqrt(D)
    m, denominator, a = 0, 1, root
    x, oldx, y, oldy = 1, 0, 0, 1
    for step in range(unit['steps']):
        require(step == 0 or denominator != 1, 'unit image passed the first period')
        previous = a
        m = denominator*a-m
        denominator, remainder = divmod(D-m*m, denominator)
        require(remainder == 0 and denominator > 0, 'invalid unit-image division')
        a = (root+m)//denominator
        x, oldx = (previous*x+oldx) % p, x
        y, oldy = (previous*y+oldy) % p, y
    require(denominator == 1 and m == root and a == 2*root, 'unit image has an incomplete period')
    alpha = [hex_value(v, p) for v in poly['root_in_pairing_field']]
    constant, linear = (x+g[1]*y) % p, 2*g[2]*y % p
    image = [(constant+linear*alpha[0]) % p, linear*alpha[1] % p]
    require((image[0]**2+image[1]**2-unit['quadratic_norm']) % p == 0, 'unit field norm mismatch')
    return image


def check_values(system, meta, solution, rank, record):
    ell, n, rows, system_digest = prepare_system(system)
    solution = ordered(solution, ('schema', 'system_sha256', 'curve', 'mode', 'vector', 'attempts',
                                  'matrix_applications', 'elapsed_ms'))
    require(solution['schema'] == 'ecdlp-participant/sieve-linear-certificate/v1' and
            solution['system_sha256'] == system_digest and solution['curve'] == system['curve'] and
            solution['mode'] == 'solve', 'invalid affine solution identity')
    for key, bits in (('attempts', 32), ('matrix_applications', 64), ('elapsed_ms', 64)):
        require(type(solution[key]) is int and 0 <= solution[key] < 2**bits, 'invalid telemetry encoding')
    require(isinstance(solution['vector'], list) and len(solution['vector']) == n, 'wrong affine dimension')
    vector = [hex_value(v, ell) for v in solution['vector']]
    require(isinstance(system['rhs'], list), 'field logs require an affine RHS')
    for row, b in zip(rows, system['rhs']):
        require((sum(v*vector[c] for c, v in row.items())-int(b, 16)) % ell == 0, 'incorrect original affine residual')
    context = canonical_context(meta)
    rank = canonical_rank(rank)
    p = int(witness_polynomial(meta['unit_maps'])['characteristic'], 16)
    unit = unit_image(meta['unit_maps'])
    kappa = vector[meta['columns'].index(dict(kind='quadratic-unit'))]
    G = [hex_value(v, p) for v in meta['field_generator']]
    def multiply(a, b):
        return [(a[0]*b[0]-a[1]*b[1]) % p, (a[0]*b[1]+a[1]*b[0]) % p]
    def power(a, n):
        result = [1, 0]
        while n:
            if n & 1:
                result = multiply(result, a)
            a = multiply(a, a)
            n >>= 1
        return result
    h, remainder = divmod(p*p-1, ell)
    require(remainder == 0 and h % ell != 0 and power(G, h*kappa) == power(unit, h),
            'quadratic unit logarithm disagrees with its actual finite-field image')
    expected = dict(schema='ecdlp-participant/sieve-field-logs/v1',
                    method='unique-phi8-frobenius-virtual-logs/v1', curve=system['curve'],
                    source_sha256=meta['source_sha256'], system_sha256=system_digest,
                    context_sha256=digest(context), solution_sha256=digest(solution), rank_sha256=digest(rank),
                    field_generator=meta['field_generator'], values=solution['vector'],
                    quartic_unit_log=format(pow(8, -1, ell), 'x'), quadratic_unit_log=format(kappa, 'x'),
                    quadratic_unit_image=[format(v, 'x') for v in unit],
                    factor_base_logs_certified=True, complete_nfs=False)
    require(type(record.get('factor_base_logs_certified')) is bool and type(record.get('complete_nfs')) is bool,
            'invalid certification flag type')
    require(record == expected, 'field-log record, normalization, binding or value mismatch')
    return dict(curve=system['curve'], virtual_ideal_logs=sum(c['kind'] in ('ideal', 'quadratic-exceptional') for c in meta['columns']))


def audit(directory):
    directory = Path(directory)
    audit_equations(directory)
    system, meta = read(directory/'system.json'), read(directory/'log-context.json')
    rank, solution = read(directory/'rank.json'), read(directory/'solution.json')
    record = read(directory/'field-logs.json')
    require(isinstance(record, dict), 'expected field-log record')
    audit_rank(system, rank)
    report = check_values(system, meta, solution, rank, record)
    return dict(valid=True, **report, factor_base_logs_certified=True, complete_nfs=False)


if __name__ == '__main__':
    try:
        print(json.dumps(audit(sys.argv[1]), indent=2))
    except (ValueError, TypeError, OSError, IndexError, KeyError) as error:
        sys.exit(f'Invalid field logarithms: {error}')
