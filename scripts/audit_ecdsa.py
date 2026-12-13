"""Independent Python integer-arithmetic check of participant ECDSA proofs.

Checks curve/subgroup membership, P1363 low-s encoding and the canonical message.
This diagnostic does NOT verify BLS or rederive Q with hash-to-curve; run the
Rust `verify` command as well. No dependencies beyond Python 3.10+.
"""
import hashlib
import json
import re
import sys
from pathlib import Path

# p, a, b, n, Gx, Gy, coordinate bytes, from the published curve parameters.
CURVES = {
    'mnt6-124': (0x0e9a93c834234c2431400a30c6eb34c5, 0x073d4d36b842b49dd347b163ba234c45, 0x04d388cf2581cdbe8cda76427c17882e, 0x0e9a93c834234c246e64e13b4e5969b7, 5, 0x0648a382f6f3d6663018f19f0a027c24, 16),
    'bls12-184': (0xb551a9c27acd335b8b8e94ab0bb5d9923dd44d82589c4f, 0, 4, 0x0a7e999cce302f6ff19cd85de7627b71, 0x94a6a017efa689d2f46948f928a1cfa6492077c843f6ea, 0x0fe45b7f3727ef4a4529787e7520947fcd77cc6a37c0b2, 23),
    'ss-512': (0xb37b0f66791cecccab01f7a0339b81ef06870b10af4ad39bfc72ec66ba83e158cc1dee19f691a4a703ae0c117ff472aed89b2d738cf40399c26210aee9dcb5db, 1, 0, 0x2cdec3d99e473b332ac07de80ce6e07bc1a1c2c42bd2b4e6ff1cbb19aea0f85633077b867da46929c0eb83045ffd1cabb626cb5ce33d00e67098842bba772d77, 9, 0x0024213b934383fa702f5693c9bf645702d72c4e1e2f67ae112c36e72cdb42cdd644ea31e57a9f3624eccd5f936e25b6ab426976a0b32571bfd59ba6c1c95498, 64),
    'mnt4-298': (0x03bcf7bcd473a266249da7b0548ecaeec9635d1330ea41a9e35e51200e12c90cd65a71660001, 2, 0x03545a27639415585ea4d523234fc3edd2a2070a085c7b980f4e9cd21a515d4b0ef528ec0fd5, 0x03bcf7bcd473a266249da7b0548ecaeec9635cf44194fb494c07925d6ad3bb4334a400000001, 0x007a2caf82a1ba85213fe6ca3875aee86aba8f73d69060c4079492b948dea216b5b9c8d2af46, 0x02db619461cc82672f7f159fec2e89d0148dcc9862d36778c1afd96a71e29cba48e710a48ab2, 38),
    'bls12-256': (0xe37b46f4f7d348d1dd4c71fc5b0f54ed7e62ce5f08bf6aa9341bb2dbc44ee2d3, 0, 4, 0x0c3527c06dcef95cfe3619d6fd4794b9933905316431, 0x64d3dc3ead5f79cc6e02e79c06fe658eb4b85e0c0f5c2f1f30fbd76d542e14ce, 0x09fd73484e8bbd18651dd896f06524e38b2a47de4d204f59a6788592cc394eb0c, 32),
    'bls24-509': (0x17452a017cbdd682a502a1e13a9d671d27958eecd2c33c3a36c2ade221d9b956bea4f49b2b5ee7d7d72ad20065dcb2b8e9ca0015b5152c00000811e000000001, 0, 1, 0x1126e414a831633d70af7cd00e285569ef5e4e2c86f03f25ae6c7e77eb5cf329b0f3a2b9dc60598af7558000020478000000001, 0x95b9e9feb9f982b4ca0ca585bfa9520f5221bb84b5d8912c723a10ea287128232a41ed47f17bb8c479a7b41cdd082b7b18e522f4c4bb4bbf80ecd0121e42f19, 0x137272dfe54a45bdc9e39fba20a1a786e0b072d7fa05da45cf93d0e03e81043f7cd047ba14871aafdab4b910f33e917f0085f5679d11e2e3b5acfa2e350305db, 64),
    'bn-96': (0x800edc33324abaad30caa07b, 0, 3, 0x800edc33324a059dbcf2a185, 1, 2, 12),
    'curve125': (0x1ffffffffffffffffffffffffffffff7, 0x15555555555555555555555341571e0f, 0xf684bda12f684bda1308f79f3c0fd9b, 0x7fffffffffffffff86372349fbba0eb, 0x15555555555555555555555555562a79, 0xb976324a6df18ef4c6bca2f90249a7e, 16),
    'eccp-131': (0x48e1d43f293469e33194c43186b3abc0b, 0x41cb121ce2b31f608a76fc8f23d73cb66, 0x2f74f717e8dec90991e5ea9b2ff03da58, 0x48e1d43f293469e317f7ed728f6b8e6f1, 0x3df84a96b5688ef574fa91a32e197198a, 0x14721161917a44fb7b4626f36f0942e71, 17),
    'secp144k1': (0xfffffffffffffffffffffffffffffffff8b3, 0x0, 0x7, 0xfffffffffffffffffe75f6f0f0c72fe841d1, 0xb33f4f69a88768a79d3f029c3928d61ff18d, 0x29c5fdf724157d6b1bcca8a783ff6d7676c3, 18),
    'brainpoolp256r1': (0xa9fb57dba1eea9bc3e660a909d838d726e3bf623d52620282013481d1f6e5377, 0x7d5a0975fc2c3057eef67530417affe7fb8055c126dc5c6ce94a4b44f330b5d9, 0x26dc5c6ce94a4b44f330b5d9bbd77cbf958416295cf7e1ce6bccdc18ff8c07b6, 0xa9fb57dba1eea9bc3e660a909d838d718c397aa3b561a6f7901e0e82974856a7, 0x8bd2aeb9cb7e57cb2c4b482ffc81b7afb9de27e1e3bd23c23a4453bd9ace3262, 0x547ef835c3dac4fd97f8461a14611dc9c27745132ded8e545c1d54c72f046997, 32),
    'p521': (0x1ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff, 0x1fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffc, 0x51953eb9618e1c9a1f929a21a0b68540eea2da725b99b315f3b8b489918ef109e156193951ec7e937b1652c0bd3bb1bf073573df883d2c34f1ef451fd46b503f00, 0x1fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffa51868783bf2f966b7fcc0148f709a5d03bb5c9b8899c47aebb6fb71e91386409, 0xc6858e06b70404e9cd9e3ecb662395b4429c648139053fb521f828af606b4d3dbaa14b5e77efe75928fe1dc127a2ffa8de3348b3c1856a429bf97e7e31c2e5bd66, 0x11839296a789a3bc0045c8a5fb42c7d1bd998f54449579b446817afbd17273e662c97ee72995ef42640c550b9013fad0761353c7086a272c24088be94769fd16650, 66),
    'ss-320': (0xe2af2849c7f34136bc504ee7c6df83c25199bc51672ef7e662e8a69d24194c40ffa0eb2faa743df3, 0x1, 0x0, 0x38abca1271fcd04daf1413b9f1b7e0f094666f1459cbbdf998ba29a7490653103fe83acbea9d0f7d, 0x6, 0x5af0f2681583b15ffdb56ef4a3aff97c00702e698634cc9caa05c19026c34df4bdca77ae3fab4676, 40),
    'ss-384': (0xbaec132c88743609ff6b1efa5bd37a5e2db0d1668e9e29d1cacaa4b0db95460c0de5ca65547e047d5a7c7ebb7431238b, 0x1, 0x0, 0x2ebb04cb221d0d827fdac7be96f4de978b6c3459a3a78a7472b2a92c36e5518303797299551f811f569f1faedd0c48e3, 0x4, 0x27cc58d0b2b6f0ef1e7b37ca08eb4b342d81f3f2cf9670736e87ce747e8c9a547382ab5d6e82546290e932ebcb5b2e7f, 48),
    'cp3-240': (0xbaca1639f4241c52b76306849f4c38f5fdc91c3ca837de60c77b984ce283, 0xbaca1639f4241c52b76306849f4c38f5fdc91c3ca837de60c77b984ce260, 0x62, 0x2f785d58139ba7a7da292704123d69, 0xacc83d8fc322df37f2ed02576a3c04c0a00bc8e343a9f371d1ac982ec78e, 0xb257e05e4f87387b8ac1f9f91605c4f4c1d89d87d2382263b1c64304793, 30),
    'mnt6-159': (0x6da035d6c365b49575d31c38205468fcfd6a65c5, 0x4d435d10b8eab42c337b0a012a9ad2d823d4c2e8, 0x4279bf796017095e72b303eed8b24b7685f83749, 0x248abc9cebcc918727469694bc7f6b835b34c6fd, 0x28c5dff9f2eae5a3128e58ef8bce65919c57ca03, 0x4c9eceef2b7dda7dea5633be072f7c39673cb8ac, 20),
    "eccp-109": (0x1bd579792b380b5b521e6d9fb599, 0x0fd4c926fd178e9805e663021744, 0x153d3cbb508ffe3a7f31ff4faffd, 0x1bd579792b380b049c4d13a75ae5, 0x04cc974ebbcbfdc3636feb9f11c7, 0x07611b0eb1229c0bfc5f35521692, 14),
    "ss-192": (0xa51058bcd34160fc58257cbb0a1d6caa51175124e9fb106b, 1, 0, 0x2944162f34d0583f16095f2ec2875b2a9445d4493a7ec41b, 10, 0x1166767a3f18f3918c41770a3011b094e97ad0fbd9bb6bae, 24),
    "ss-68": (0xc9a5eb21bf1ad0167, 1, 0, 0x0eefd8873d903557, 0x19, 0x5ff68a210bab86a18, 9),
    "ss-224": (0xb58d5eb90ae6ae40242a7206f06e0fc53ed251897ca7a10c8a91a81b, 1, 0, 0x2d6357ae42b9ab90090a9c81bc1b83f14fb494625f29e84322a46a07, 0x05, 0x5161daf40de37b5bb1827faa1c7fffd6a9bab585ad352e172d33e5f3, 28),
    "ss-256": (0xaf3284467eae6496fafdf4d5083dd823803c95d4be09905c5002cfd9e54d458b, 1, 0, 0x2bcca1119fab9925bebf7d35420f7608e00f25752f8264171400b3f679535163, 5, 0x64929ddd8aad8db897b103b93d1ce2142f4d012a7dbafa78d193b0728d79df3e, 32),
    "mnt4-126": (0x33596ba8606bb014d1f9f66e65d97751, 0x33596ba8606bb014d1f9f66e65d9774e, 0x229a572ee5271aecdb2b04ac17a13bb9, 0x33596ba8606bb01544a140ea0926d901, 4, 0x19e86a464e2088c96dec50506c955514, 16),
    "ecdlp-36": (2**36-5, 2**36-8, 33, 0xffff911cb, 2, 0x3f3f2025c, 5),
    "ecdlp-52": (2**52-173, 2**52-176, 124, 0xffffff93b7551, 2, 0xbaa6a51ea47ae, 7),
    "ecdlp-64": (2**64-189, 2**64-192, 147, 0xfffffffff4110c1d, 4, 0xc8ff979844ad4580, 8),
    "ecdlp-80": (2**80-65, 2**80-68, 5, 0xfffffffffe820ef79bab, 7, 0x1112b53010172edf2664, 10),
    "ecdlp-96": (2**96-17, 2**96-20, 73, 0xffffffffffffc9e15e67db59, 2, 0x6eaad194bd901851b2f6cfaa, 12),
    "ss-36": (2**38-3213, 1, 0, 0xffffffcdd, 5, 0x12ef4e02f8, 5),
    "ss-52": (2**54-1341, 1, 0, 0x000f_ffff_ffff_feb1, 6, 0x12bd3ad70c8a42, 7),
    "ss-128": (0x91e871f6ce770231df3fcc62d6ef8a9b, 1, 0, 0x247a1c7db39dc08c77cff318b5bbe2a7, 11, 0x144770100b24a018c5569eb310504222, 16),
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def modular_sqrt(a, p):
    a %= p
    if a == 0:
        return 0
    require(pow(a, (p-1)//2, p) == 1, "nonsquare point ordinate")
    if p % 4 == 3:
        return pow(a, (p+1)//4, p)
    q, m = p-1, 0
    while q % 2 == 0:
        q //= 2
        m += 1
    z = 2
    while pow(z, (p-1)//2, p) != p-1:
        z += 1
    c, t, r = pow(z, q, p), pow(a, q, p), pow(a, (q+1)//2, p)
    while t != 1:
        i, v = 0, t
        while v != 1 and i < m:
            v = v*v % p
            i += 1
        require(i < m, "invalid Tonelli-Shanks state")
        b = pow(c, 1 << (m-i-1), p)
        r, c, t, m = r*b % p, b*b % p, t*b*b % p, i
    require(r*r % p == a, "invalid square root")
    return r


def audit(proof):
    p, a, b, n, gx, gy, width = CURVES[proof["curve_id"]]

    def on_curve(point):
        return point is None or (0 <= point[0] < p and 0 <= point[1] < p and
                                 (point[1]**2-point[0]**3-a*point[0]-b) % p == 0)

    def add(left, right):
        if left is None:
            return right
        if right is None:
            return left
        x, y = left
        u, v = right
        if x == u:
            if (y+v) % p == 0:
                return None
            slope = (3*x*x+a)*pow(2*y, -1, p) % p
        else:
            slope = (v-y)*pow(u-x, -1, p) % p
        xx = (slope*slope-x-u) % p
        return xx, (slope*(x-xx)-y) % p

    def mul(k, point):
        result = None
        while k:
            if k & 1:
                result = add(result, point)
            point = add(point, point)
            k >>= 1
        return result

    raw = bytes.fromhex(proof["public_key_compressed"])
    require(len(raw) == width+1 and raw[0] in (2, 3), "invalid compressed key")
    x = int.from_bytes(raw[1:])
    require(x < p, "x out of range")
    y = modular_sqrt((x*x*x+a*x+b) % p, p)
    if y % 2 != raw[0] % 2:
        y = (-y) % p
    q, g = (x, y), (gx, gy)
    require(on_curve(q) and on_curve(g), "point off curve")
    require(mul(n, q) is None and mul(n, g) is None, "point outside subgroup")
    require(re.fullmatch(r"[A-Za-z0-9_]{1,15}", proof["handle"]), "invalid handle")
    message = f"ecdlp.live|v1|{proof['curve_id']}|{proof['beacon']['round']}|{proof['handle']}"
    require(message == proof["message"], "message mismatch")
    sig = bytes.fromhex(proof["signature_hex"])
    scalar_width = {'ss-68': 8, 'cp3-240': 15, 'bls12-184': 16, 'bls12-256': 22,
                    'bls24-509': 52}.get(proof['curve_id'], width)
    require(len(sig) == 2*scalar_width, "invalid P1363 width")
    r, s = int.from_bytes(sig[:scalar_width]), int.from_bytes(sig[scalar_width:])
    require(1 <= r < n and 1 <= s <= n//2, "invalid r or noncanonical s")
    digest = (hashlib.sha512 if proof["curve_id"] in ('p521', 'ss-512', 'bls24-509')
              else hashlib.sha256)(message.encode()).digest()
    z = int.from_bytes(digest, "big") >> max(0, len(digest)*8-n.bit_length())
    inv_s = pow(s, -1, n)
    point = add(mul(z*inv_s % n, g), mul(r*inv_s % n, q))
    require(point is not None and point[0] % n == r, "invalid ECDSA signature")


if __name__ == "__main__":
    try:
        require(len(sys.argv) > 1, "usage: python scripts/audit_ecdsa.py PROOF.json [...]")
        for name in sys.argv[1:]:
            audit(json.loads(Path(name).read_text(encoding="utf-8")))
            print(f"Independent ECDSA check passed: {name}")
    except (ValueError, KeyError, OSError) as error:
        sys.exit(f"Audit failed: {error}")
