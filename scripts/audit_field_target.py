"""Independent exact check of a recovered ell-primary Fp2 logarithm.

This checks the mathematical answer, not the search algorithm or its telemetry.
"""
import json
from pathlib import Path
import sys
from audit_polynomial import audit as audit_polynomial, hex_value, require
from audit_relations import ordered
from audit_log_system import generator


def audit(proof):
    ordered(proof, ('schema','polynomial','element','logarithm'))
    require(proof['schema']=='ecdlp-participant/sieve-field-logarithm/v1','unsupported individual-log schema')
    poly=proof['polynomial']
    audit_polynomial(poly)
    p,ell=int(poly['characteristic'],16),int(poly['subgroup_order'],16)
    require(isinstance(proof['element'],list) and len(proof['element'])==2,'invalid field element dimensions')
    z=[hex_value(v,p) for v in proof['element']]
    require(any(z),'zero has no multiplicative logarithm')
    value=hex_value(proof['logarithm'],ell)
    G=[int(v,16) for v in generator(poly,ell)]
    def multiply(a,b):
        return [(a[0]*b[0]-a[1]*b[1])%p,(a[0]*b[1]+a[1]*b[0])%p]
    def power(a,n):
        b=[1,0]
        while n:
            if n&1:
                b=multiply(b,a)
            a=multiply(a,a)
            n>>=1
        return b
    h,remainder=divmod(p*p-1,ell)
    require(remainder==0 and h%ell!=0,'invalid subgroup projection')
    require(power(G,h*value)==power(z,h),'incorrect ell-primary field logarithm')
    return dict(valid=True,curve=poly['curve'],logarithm=proof['logarithm'],complete_nfs=False)


if __name__=='__main__':
    try:
        with Path(sys.argv[1]).open('rb') as stream:
            raw=stream.read(65537)
        require(len(raw)<=65536,'individual-log proof exceeds 64 KiB')
        print(json.dumps(audit(json.loads(raw)),indent=2))
    except (ValueError,TypeError,OSError,IndexError,KeyError) as error:
        sys.exit(f'Invalid field logarithm: {error}')
