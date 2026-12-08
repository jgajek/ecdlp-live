"""Check quadratic target-log vectors by independent maps and field powers.

The vector logs are test assumptions from a separately certified database.
This checks the implication for every listed lift, not a full-rank database.
"""
import json
from pathlib import Path

from audit_curve_target import field_power
from audit_log_system import generator, orbit, prepare_witness
from audit_polynomial import require
from audit_quadratic_exceptions import contribution_big
from audit_schirokauer import full_map


def audit(root):
    root=Path(root)
    fixture=json.loads((root/'fixtures/sieve-quadratic-log-vectors-ss36.json').read_text(encoding='utf-8'))
    require(fixture['schema']=='ecdlp-participant/quadratic-log-test-vectors/v1','wrong vector schema')
    unit=json.loads((root/'fixtures/sieve-unit-maps-ss-36.json').read_text(encoding='utf-8'))
    ell,fields,degrees,poly,vectors=prepare_witness(unit)
    p=int(poly['characteristic'],16)
    alpha=tuple(int(x,16) for x in poly['root_in_pairing_field'])
    G=tuple(int(x,16) for x in generator(poly,ell))
    source=json.loads((root/'fixtures/sieve-unit-class-ss36.json').read_text(encoding='utf-8'))
    primes={2}|{x['prime'] for x in source['source']['manifest']['factor_base']['sides'][1]['exceptional']}
    logs={}
    for row in fixture['known']:
        column=row['column'];kind=column['kind'];value=int(row['logarithm'],16)
        require(0 <= value < ell,'noncanonical logarithm')
        key=(1,column['prime'],column['root']) if kind=='ideal' else (2,column['prime'],0) if kind=='quadratic-exceptional' else (3,0,0)
        require(key not in logs,'duplicate vector column')
        logs[key]=value
        if kind!='quadratic-unit':primes.add(column['prime'])
    g=fields[1];kappa=logs[(3,0,0)];inverse=pow(vectors[1][1],-1,ell)
    exponent=ell**degrees[1]-1
    alpha_half=full_map([0,1],g,ell,exponent)[1]*inverse*pow(2,-1,ell)%ell
    h=(p*p-1)//ell;exceptional=0
    for a,b in fixture['lifts']:
        n=abs(g[2]*a*a-g[1]*a*b+g[0]*b*b);total=0;used=False
        require(n and b>0,'invalid target norm')
        for q in sorted(primes):
            e=0
            while n%q==0:n//=q;e+=1
            if not e:continue
            local=contribution_big(g,q,a,b,e)
            if local is not None:
                signed=local[1]
                if signed:
                    total+=signed*logs[(2,q,0)];used=True
            else:
                key,sign=orbit(1,q,-a*pow(b,-1,q)%q)
                total+=e*sign*logs[key]
        require(n==1,'unknown norm factor')
        lam=full_map([a,b],g,ell,exponent)[1]*inverse%ell
        value=(total+kappa*(lam-alpha_half))%ell
        image=((a+b*alpha[0])%p,b*alpha[1]%p)
        require(field_power(G,h*value,p)==field_power(image,h,p),f'wrong field image for {a},{b}')
        exceptional+=int(used)
    return dict(valid=True,curve=poly['curve'],lifts=len(fixture['lifts']),
                exceptional_lifts=exceptional,full_field_logs_certified=False,complete_nfs=False)


if __name__=='__main__':
    print(json.dumps(audit(Path(__file__).resolve().parents[1]),indent=2))
