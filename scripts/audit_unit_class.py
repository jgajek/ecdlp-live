"""Check a quadratic unit class modulo ell-th powers without a Pell witness.

All complete ordinary divisors and the denominator J must cancel modulo ell.
Class-number coprimality then makes the word a unit times an ell-th power.
This does not claim an explicit fundamental unit or a complete NFS solve.
"""
import json
from pathlib import Path
import sys
from audit_relations import ordered, prepare, audit_row, canonical_manifest
from audit_polynomial import hex_value, require
from audit_schirokauer import class_bound


def canonical(proof):
    value=ordered(proof,('schema','method','source','coefficients','quadratic_full_vector',
                         'quadratic_field_image','unit_rank_certified','complete_nfs'))
    rows=[]
    for row in proof['source']['rows']:
        row=ordered(row,('index','a','b','forms','powers','quartic_two_exponent',
                         'quadratic_denominator_exponent','full_maps'))
        row['powers']=[[ordered(p,('prime','root','exponent')) for p in side] for side in row['powers']]
        rows.append(row)
    ordered(proof['source'],('manifest','rows'))
    value['source']=dict(manifest=json.loads(canonical_manifest(proof['source']['manifest'])),rows=rows)
    return value


def audit(proof):
    ordered(proof, ('schema','method','source','coefficients','quadratic_full_vector',
                    'quadratic_field_image','unit_rank_certified','complete_nfs'))
    require(proof['schema']=='ecdlp-participant/sieve-unit-class/v1' and
            proof['method']=='quadratic-full-divisor-mod-ell/v1', 'unsupported unit-class method')
    require(proof['unit_rank_certified'] is True and proof['complete_nfs'] is False, 'invalid unit-class claims')
    source=ordered(proof['source'],('manifest','rows'))
    require(isinstance(source['rows'],list) and 0<len(source['rows'])<=100000, 'invalid relation count')
    require(sum(len(side) for row in source['rows'] for side in row['powers'])+2*len(source['rows'])<=1000000,
            'too many supplied relation terms')
    require(isinstance(proof['coefficients'],list) and len(proof['coefficients'])==len(source['rows']),
            'wrong word dimensions')
    plan=prepare(source['manifest'])
    require(not plan[12], 'full-divisor unit-class construction requires ordinary-only sources')
    _,_,_,fields,ell,*_=plan
    poly=source['manifest']['factor_base']['polynomial']
    p=int(poly['characteristic'],16)
    v,u=fields[1][2],fields[1][1]
    d=u*u-4*fields[1][0]*v
    require(d>0 and class_bound(d,2)<ell and class_bound(256,4)<ell,
            'missing unit-rank or class-number coprimality bound')
    alpha=[int(c,16) for c in poly['root_in_pairing_field']]
    def multiply(a,b):
        return [(a[0]*b[0]-a[1]*b[1])%p,(a[0]*b[1]+a[1]*b[0])%p]
    def power(a,n):
        out=[1,0]
        while n:
            if n&1: out=multiply(out,a)
            a=multiply(a,a);n>>=1
        return out
    divisors={('denominator',):0}
    full=[0,0]
    image=[1,0]
    previous=-1
    for row,coefficient in zip(source['rows'],proof['coefficients']):
        index=audit_row(row,plan)
        require(index>previous,'unordered source rows')
        previous=index
        c=hex_value(coefficient,ell)
        require(c!=0,'unused relation row')
        divisors[('denominator',)]+=c*row['quadratic_denominator_exponent']
        for factor in row['powers'][1]:
            key=(factor['prime'],factor['root'])
            divisors[key]=divisors.get(key,0)+c*factor['exponent']
        full=[(s+c*hex_value(a,ell))%ell for s,a in zip(full,row['full_maps'][1])]
        gamma=[(row['a']+row['b']*alpha[0])%p,row['b']*alpha[1]%p]
        require(any(gamma),'zero field-image factor')
        image=multiply(image,power(gamma,c))
    require(all(exponent%ell==0 for exponent in divisors.values()),'principal divisor is not divisible by ell')
    require(full[1]==1 and (2*v*full[0]-u)%ell==0,'incorrect unit-map rank or trace')
    require(proof['quadratic_full_vector']==[format(c,'x') for c in full],'incorrect full unit-class map')
    require(proof['quadratic_field_image']==[format(c,'x') for c in image],'incorrect field image')
    return dict(valid=True,curve=poly['curve'],terms=len(source['rows']),quadratic_unit_rank_certified=True,complete_nfs=False)


if __name__=='__main__':
    try:
        with Path(sys.argv[1]).open('rb') as stream:
            raw=stream.read(64*1024*1024+1)
        require(len(raw)<=64*1024*1024,'unit-class certificate exceeds 64 MiB')
        print(json.dumps(audit(json.loads(raw)),indent=2))
    except (ValueError,TypeError,OSError,IndexError,KeyError) as error:
        sys.exit(f'Invalid unit class: {error}')
