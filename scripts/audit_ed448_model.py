"""Independently check the Ed448 prime-field Weierstrass model fixture.

RFC 7748, section 4.2 supplies the Ed448 field, equation and base point:
https://www.rfc-editor.org/rfc/rfc7748.html#section-4.2
The Edwards/Montgomery birational map is Theorem 3.2 of Bernstein et al.:
https://cr.yp.to/newelliptic/twisted-20080313.pdf
"""
import argparse
import json
from pathlib import Path


P = 2**448 - 2**224 - 1
D = -39081 % P
GX = int(
    "224580040295924300187604334099896036246789641632564134246125461"
    "686950415467406032909029192869357953282578032075146446173674602635"
    "247710"
)
GY = int(
    "298819210078481492676017930443930673437544040154080242095928241"
    "372331506189835876003536878655418784733982303233503462500531545062"
    "832660"
)


def inverse(a):
    return pow(a % P, -1, P)


def edwards_double(point):
    x, y = point
    product = D * x * x * y * y % P
    return (
        2 * x * y * inverse(1 + product) % P,
        (y * y - x * x) * inverse(1 - product) % P,
    )


def model():
    assert (GX * GX + GY * GY - 1 - D * GX * GX * GY * GY) % P == 0
    montgomery_a = 2 * (1 + D) * inverse(1 - D) % P
    montgomery_b = 4 * inverse(1 - D) % P
    scale = inverse(montgomery_b)
    a = (1 - montgomery_a * montgomery_a * inverse(3)) * scale**2 % P
    b = (2 * montgomery_a**3 * inverse(27) - montgomery_a * inverse(3)) * scale**3 % P

    def convert(point):
        x, y = point
        u = (1 + y) * inverse(1 - y) % P
        v = u * inverse(x) % P
        result = ((u + montgomery_a * inverse(3)) * scale % P, v * scale % P)
        xx, yy = result
        assert (yy * yy - xx**3 - a * xx - b) % P == 0
        return result

    generator = convert((GX, GY))
    double = convert(edwards_double((GX, GY)))
    x, y = generator
    slope = (3 * x * x + a) * inverse(2 * y) % P
    xx = (slope * slope - 2 * x) % P
    yy = (slope * (x - xx) - y) % P
    assert double == (xx, yy)
    return {
        "schema": "ecdlp-participant/ed448-weierstrass-model/v1",
        "source": "RFC 7748 section 4.2",
        "p": format(P, "x"),
        "a": format(a, "x"),
        "b": format(b, "x"),
        "generator": [format(value, "x") for value in generator],
        "double": [format(value, "x") for value in double],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture", type=Path,
                        default=Path(__file__).resolve().parents[1] / "fixtures/ed448-model.json")
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    expected = model()
    if args.write:
        args.fixture.write_text(json.dumps(expected, indent=2) + "\n", encoding="utf-8")
    else:
        assert json.loads(args.fixture.read_text(encoding="utf-8")) == expected
    print("Ed448 published-point model and doubling verified")


if __name__ == "__main__":
    main()
