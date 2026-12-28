#!/usr/bin/env python3
"""Opens files that Perigree's vault locked, without Perigree. It needs Python 3.6 or later and nothing else.

    python3 open_vault.py <locked file> <where to>        asks for the password
    python3 open_vault.py --codes <code> <other code>     gives a forgotten password back

It knows files of vault.lock_file since v0.62.0, and those of the tool age with a password. For what vault.lock_twice made, run
it twice: first with the outer password, then with the inner one. It is written to be read, not to be quick: some seconds for
each MB. SPEC.md describes the format. Texts of vault.lock are the same in base64."""
import base64, getpass, hashlib, hmac, os, struct, sys


def chacha(key, count, once):
    s = list(struct.unpack('<16I', b'expand 32-byte k' + key + struct.pack('<I', count) + once))
    x = s[:]
    def quarter(a, b, c, d):
        for i, j, k, n in ((a, b, d, 16), (c, d, b, 12), (a, b, d, 8), (c, d, b, 7)):
            x[i] = (x[i] + x[j]) & 0xFFFFFFFF
            y = x[k] ^ x[i]
            x[k] = (y << n | y >> 32 - n) & 0xFFFFFFFF
    for _ in range(10):
        quarter(0, 4, 8, 12); quarter(1, 5, 9, 13); quarter(2, 6, 10, 14); quarter(3, 7, 11, 15)
        quarter(0, 5, 10, 15); quarter(1, 6, 11, 12); quarter(2, 7, 8, 13); quarter(3, 4, 9, 14)
    return struct.pack('<16I', *((a + b) & 0xFFFFFFFF for a, b in zip(x, s)))


def reveal(key, once, locked):
    """The hidden bytes, or None if the proof (Poly1305) at the end doesn't fit."""
    body, proof = locked[:-16], locked[-16:]
    secret = chacha(key, 0, once)
    r = int.from_bytes(secret[:16], 'little') & 0x0FFFFFFC0FFFFFFC0FFFFFFC0FFFFFFF
    data = body + bytes(-len(body) % 16) + struct.pack('<QQ', 0, len(body))
    n = 0
    for i in range(0, len(data), 16):
        n = (n + int.from_bytes(data[i:i + 16] + b'\1', 'little')) * r % (2 ** 130 - 5)
    n = (n + int.from_bytes(secret[16:32], 'little')) % 2 ** 128
    if not hmac.compare_digest(n.to_bytes(16, 'little'), proof):
        return None
    out = bytearray()
    for i in range(0, len(body), 64):
        out += bytes(a ^ b for a, b in zip(body[i:i + 64], chacha(key, i // 64 + 1, once)))
    return bytes(out)


def derive(secret, salt, purpose):
    first = hmac.new(salt or bytes(32), secret, hashlib.sha256).digest()
    return hmac.new(first, purpose + b'\1', hashlib.sha256).digest()


def slow(password, salt, power):
    return hashlib.scrypt(password, salt=salt, n=2 ** power, r=8, p=1, maxmem=2 ** (power + 11), dklen=32)


def word(w):
    return base64.b64decode(w + b'=' * (-len(w) % 4))


def pieces(f):
    piece = f.read(65552)
    while piece:
        after = f.read(65552)
        yield piece, not after
        piece = after


def unlock(f, out, password):
    first = f.readline()
    if first == b'age-encryption.org/v1\n':
        name, ours = b'', False
    elif first == b'perigree-vault/v2\n':
        name, ours = b'perigree-vault/v2 ', True
    else:
        sys.exit("this isn't a file that I know")
    way, body, end = f.readline(), f.readline(), f.readline()
    p = way.split()
    if ours and p[1] == b'password':
        lid = derive(slow(password, word(p[2]), int(p[3])), word(p[4]), name + b'password')
    elif ours and p[1] == b'key':
        lid = derive(password, word(p[2]), name + b'key')
    elif p[1] == b'scrypt':
        lid = slow(password, b'age-encryption.org/v1/scrypt' + word(p[2]), int(p[3]))
    else:
        sys.exit("this file was locked for someone's key, not with a password")
    key = reveal(lid, bytes(12), word(body.strip()))
    if key is None:
        sys.exit('the password is wrong')
    proof = hmac.new(derive(key, b'', name + b'header'), first + way + body + b'---', hashlib.sha256).digest()
    if not hmac.compare_digest(proof, word(end.strip()[4:])):
        sys.exit('the beginning of this file was changed')
    content = derive(key, f.read(16), name + b'payload')
    n, last = 0, False
    for piece, last in pieces(f):
        shown = reveal(content, n.to_bytes(11, 'big') + bytes([last]), piece)
        if shown is None or not shown and n:
            sys.exit(f'this file is damaged or was changed in piece {n + 1}')
        out.write(shown)
        n += 1
    if not last:
        sys.exit('the end of this file is missing')


def times(a, b):
    out = 0
    while b:
        if b & 1:
            out ^= a
        a = a << 1 ^ (283 if a & 128 else 0)
        b >>= 1
    return out


def read_code(t):
    signs = '0123456789ABCDEFGHJKMNPQRSTVWXYZ'
    t = t.upper().replace('-', '').replace(' ', '').replace('O', '0').replace('I', '1').replace('L', '1')
    bits = ''.join(format(signs.index(c), '05b') for c in t)
    p = bytes(int(bits[i:i + 8], 2) for i in range(0, len(bits) // 8 * 8, 8))
    if hashlib.sha256(p[:-3]).digest()[:3] != p[-3:]:
        sys.exit('there is a typing mistake in a code')
    return p[0], p[1:3], p[3:-3]


def recover(one, two):
    (x, set1, a), (y, set2, b) = read_code(one), read_code(two)
    if x == y or set1 != set2 or len(a) != len(b):
        sys.exit("these two codes don't belong together")
    over = next(n for n in range(1, 256) if times(x ^ y, n) == 1)
    d = bytes(times(times(p, y) ^ times(q, x), over) for p, q in zip(a, b))
    password = d[5:5 + d[0]]
    if hashlib.sha256(password).digest()[:4] != d[1:5]:
        sys.exit("these two codes don't belong together")
    return password.decode()


if __name__ == '__main__':
    if len(sys.argv) == 4 and sys.argv[1] == '--codes':
        print(recover(sys.argv[2], sys.argv[3]))
    elif len(sys.argv) == 3:
        secret = (os.environ.get('VAULT_PASSWORD') or getpass.getpass('Password: ')).encode()
        part = sys.argv[2] + '.part'
        try:
            with open(sys.argv[1], 'rb') as f, open(part, 'wb') as out:
                unlock(f, out, secret)
            os.replace(part, sys.argv[2])
            print('Unlocked')
        finally:
            if os.path.exists(part):
                os.remove(part)
    else:
        sys.exit(__doc__)
