"""Reproduce wide target-lift vectors with the independent Hensel oracle."""
import argparse
import json
import math
import random
from pathlib import Path

from audit_quadratic_exceptions import classify, contribution_big, lift, valuation


def generate():
    rows = []

    def add(u, v, p, a, b):
        if b < 0:
            a, b = -a, -b
        if b <= 0 or math.gcd(a, b) != 1:
            return
        norm = v*(a*a-b*b)-u*a*b
        if not norm or norm % p:
            return
        e = valuation(norm, p)
        tag, signed = contribution_big([-v, u, v], p, a, b, e)
        rows.append(dict(u=str(u), v=str(v), prime=p, a=str(a), b=str(b),
                         exponent=e, tag=tag, signed=signed))

    # All local types, signed coefficients and both sides of conjugate pairs.
    rng = random.Random(20261208)
    for u, v, p in [(1, 3, 3), (2, 1, 2), (1, 1, 5), (8, 1, 2), (39, 1, 5)]:
        if classify(u, v, p) is None:
            raise ValueError('expected an exceptional prime')
        for bits in [65, 128, 256]:
            accepted = 0
            while accepted < 4:
                a = rng.getrandbits(bits) * (-1 if accepted % 2 else 1)
                b = rng.getrandbits(bits) | 1
                before = len(rows)
                add(u, v, p, a, b)
                if len(rows) != before:
                    add(u, v, p, -b, a)
                    accepted += 1

    # Nontrivial conductor cancellations with valuations beyond row widths.
    for levels in [97, 211, 263]:
        for root in [0]:
            r = lift(root, 3, lambda x: 3*x*x-x-3, lambda x: 6*x-1, levels)
            a = r + 3**levels
            add(1, 3, 3, a, 1)
            add(1, 3, 3, -1, a)
        for root in [0, 1]:
            r = lift(root, 2, lambda x: x*x-x-4, lambda x: 2*x-1, levels)
            a = 5-2*r+2**(levels+1)
            add(8, 1, 2, a, 1)
            add(8, 1, 2, -1, a)
        for root in [1, 4]:
            r = lift(root, 5, lambda x: x*x-61, lambda x: 2*x, levels)
            a = (39-5*r)//2 if (39-5*r) % 2 == 0 else (39-5*(r+5**levels))//2
            add(39, 1, 5, a, 1)
            add(39, 1, 5, -1, a)
    return dict(schema='ecdlp-participant/quadratic-target-vectors/v1',
                oracle='Independent Hensel branch valuations; not native cancellation formulas.',
                vectors=rows)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    parser.add_argument('--out', type=Path,
                        default=Path(__file__).resolve().parent.parent/'fixtures/quadratic-target-vectors.json')
    args = parser.parse_args()
    result = generate()
    if args.check:
        if json.loads(args.out.read_text(encoding='utf-8')) != result:
            raise ValueError('wide target vectors differ from independent oracle')
    else:
        args.out.write_text(json.dumps(result, indent=2)+'\n', encoding='utf-8')
    print(json.dumps(dict(valid=True, vectors=len(result['vectors']),
                          wide_valuations=sum(x['exponent'] > 192 for x in result['vectors']))))
