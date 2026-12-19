"""Independent replay of bounded native polynomial quality search.

The score is a heuristic, not Murphy E, a relation-yield guarantee, or a DLP.
"""
import copy
from fractions import Fraction
import hashlib
import json
import math
from pathlib import Path
import sys
from audit_polynomial import audit as audit_polynomial, require, FIELDS
from audit_cofactor import prime64

MASK=(1<<64)-1
def samples(radius,count,seed):
    state=seed
    def next_word():
        nonlocal state
        state=(state+0x9e3779b97f4a7c15)&MASK
        z=state
        z=((z^(z>>30))*0xbf58476d1ce4e5b9)&MASK
        z=((z^(z>>27))*0x94d049bb133111eb)&MASK
        return z^(z>>31)
    out=[]
    while len(out)<count:
        a=next_word()%(2*radius+1)-radius
        b=1+next_word()%radius
        if math.gcd(a,b)==1:out.append((a,b))
    return out

def expected_candidates(baseline,radius):
    p=int(baseline['characteristic'],16);c=baseline['quadratic_constant']
    a,b=[list(map(int,row)) for row in baseline['lattice_basis']]
    seen=set();out=[]
    for i in range(-radius,radius+1):
        for j in range(-radius,radius+1):
            u,v=[i*x+j*y for x,y in zip(a,b)]
            if v<0:u,v=-u,-v
            if v<=0 or max(abs(u).bit_length(),v.bit_length())>256 or math.gcd(u,v)!=1 or (u,v) in seen:continue
            seen.add((u,v))
            n=abs(u*u-2*c*v*v)
            if n%p or n//p>65536:continue
            candidate=copy.deepcopy(baseline)
            g=list(map(str,[c*v,u,v]))
            if g!=baseline['g']:
                wide=max(abs(int(x)).bit_length() for x in g)>128
                candidate['schema']=f'ecdlp-participant/sieve-fp2-polynomial/v{3 if wide else 2}'
                candidate['method']=f'cyclotomic8-conjugation-lattice-v{3 if wide else 2}'
                candidate['g']=g
            candidate['resultant']=str(n*n)
            out.append(candidate)
    return out

def expectation(g,p,cap):
    # Exhaustive residues at the first level, independent of native Tonelli.
    a,b,c=[x%p for x in g]
    roots=[x for x in range(p) if (a+b*x+c*x*x)%p==0]
    regular=[x for x in roots if (b+2*c*x)%p]
    singular=[x for x in roots if not (b+2*c*x)%p]
    infinity=int(c==0)
    require(not infinity or b!=0,'nonprimitive infinity chart')
    out=Fraction((len(regular)+infinity)*p,p*p-1)
    q=p
    while singular:
        out+=Fraction(len(singular),(q//p)*(p+1))
        if q*p>cap:break
        qnext=q*p
        a,b,c=[x%qnext for x in g]
        singular=[x+k*q for x in singular for k in range(p)
                  if (a+b*(x+k*q)+c*(x+k*q)**2)%qnext==0]
        q=qnext
    return out

def bounded_int(value,lower,upper):
    require(type(value) is int and lower<=value<=upper,'invalid bounded search parameter')
    return value

def audit(report,selected=None):
    require(isinstance(report,dict) and set(report)=={'schema','model','parameters','baseline','candidates','selected_sha256','complete_nfs'},'unknown/missing search fields')
    require(report['schema']=='ecdlp-participant/sieve-polynomial-search/v1' and
            report['model']=='mean-log-quadratic-norm-plus-projective-alpha/v1' and report['complete_nfs'] is False,'unsupported search model')
    params=report['parameters']
    require(isinstance(params,dict) and set(params)=={'search_radius','prime_bound','singular_power_bound','sample_radius','samples','seed'},'unknown search parameters')
    radius=bounded_int(params['search_radius'],1,16)
    bound=bounded_int(params['prime_bound'],2,10000)
    require(params['singular_power_bound']==65536,'wrong singular lift limit')
    extent=bounded_int(params['sample_radius'],1,1000000)
    count=bounded_int(params['samples'],64,16384)
    seed=bounded_int(params['seed'],0,MASK)
    baseline=report['baseline'];audit_polynomial(baseline)
    require(baseline['schema']=='ecdlp-participant/sieve-fp2-polynomial/v1','baseline must be the reduced v1 pair')
    expected=expected_candidates(baseline,radius)
    candidates=report['candidates']
    require(isinstance(candidates,list) and len(candidates)==len(expected) and 1<=len(candidates)<=1089,'incomplete candidate coverage')
    points=samples(extent,count,seed)
    primes=[p for p in range(2,bound+1) if prime64(p)]
    checked=[]
    for candidate,polynomial in zip(candidates,expected):
        require(isinstance(candidate,dict) and set(candidate)=={'polynomial','polynomial_sha256','alpha','mean_log_norm','score'},'unknown candidate fields')
        require(candidate['polynomial']==polynomial,'wrong candidate or enumeration order')
        audit_polynomial(polynomial)
        canonical={k:polynomial[k] for k in FIELDS}
        identity=hashlib.sha256(json.dumps(canonical,separators=(',',':')).encode()).hexdigest()
        require(candidate['polynomial_sha256']==identity,'wrong candidate digest')
        g=list(map(int,polynomial['g']))
        alpha=sum(math.log(p)*(1/(p-1)-float(expectation(g,p,65536))) for p in primes)
        mean=sum(math.log(abs(g[2]*a*a-g[1]*a*b+g[0]*b*b)) for a,b in points)/count
        score=alpha+mean
        for name,wanted in [('alpha',alpha),('mean_log_norm',mean),('score',score)]:
            actual=candidate[name]
            require(type(actual) in [float,int] and math.isfinite(actual) and abs(actual-wanted)<=1e-9,'incorrect quality score')
        checked.append((score,identity,polynomial))
    # Tolerance verifies scores, but selection uses saved native scores to avoid
    # turning harmless cross-library last-bit differences into a different tie.
    best=min(candidates,key=lambda c:(c['score'],c['polynomial_sha256']))
    require(report['selected_sha256']==best['polynomial_sha256'],'incorrect selected candidate')
    if selected is not None:require(selected==best['polynomial'],'output polynomial differs from selection')
    return dict(valid=True,curve=baseline['curve'],candidates=len(candidates),selected_sha256=report['selected_sha256'],
                heuristic=True,complete_nfs=False)

if __name__=='__main__':
    try:
        with Path(sys.argv[1]).open('rb') as source:raw=source.read(64*1024*1024+1)
        require(len(raw)<=64*1024*1024,'search report exceeds 64 MiB')
        selected=None
        if len(sys.argv)>2:
            with Path(sys.argv[2]).open('rb') as source:selected_raw=source.read(65537)
            require(len(selected_raw)<=65536,'selected polynomial exceeds 64 KiB')
            selected=json.loads(selected_raw)
        print(json.dumps(audit(json.loads(raw),selected),indent=2))
    except (ValueError,TypeError,OSError,IndexError,KeyError) as error:
        sys.exit(f'Invalid polynomial search: {error}')
