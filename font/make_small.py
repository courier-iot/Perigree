#!/usr/bin/env python3
"""Makes the letters in src/display.peri from two fonts of the X Window System, which are in the public
domain ("Public domain font. Share and enjoy."): 6x9 and 10x20 of the package xfonts-base.
  python3 font/make_small.py 6x9-ISO8859-1.pcf.gz 10x20-ISO8859-1.pcf.gz
Each row of a letter becomes one letter of text for 6x9, and two for 10x20."""
import gzip
import struct
import sys


def read(path):
    b = gzip.open(path).read()
    tables = {}
    for i in range(struct.unpack_from('<I', b, 4)[0]):
        kind, form, size, at = struct.unpack_from('<4I', b, 8 + 16 * i)
        tables[kind] = at
    def table(kind):
        at = tables[kind]
        form = struct.unpack_from('<I', b, at)[0]
        return at + 4, form, '>' if form & 4 else '<'
    at, form, e = table(4)  # how large each letter is
    sizes = []
    if form & 0x100:
        n = struct.unpack_from(e + 'H', b, at)[0]
        for i in range(n):
            left, right, width, up, down = (x - 128 for x in b[at + 2 + 5 * i:at + 7 + 5 * i])
            sizes.append((left, right, width, up, down))
    else:
        n = struct.unpack_from(e + 'I', b, at)[0]
        sizes = [struct.unpack_from(e + '5h', b, at + 4 + 12 * i) for i in range(n)]
    at, form, e = table(8)  # their dots
    n = struct.unpack_from(e + 'I', b, at)[0]
    places = struct.unpack_from(f'{e}{n}I', b, at + 4)
    dots = at + 4 + 4 * n + 16
    pad = 1 << (form & 3)
    last = bool(form & 8)
    at, form, e = table(32)  # which letter is which
    a, z, hi1, hi2, _ = struct.unpack_from(e + '5H', b, at)
    index = struct.unpack_from(f'{e}{z - a + 1}H', b, at + 10)
    at, form, e = table(2 if 2 in tables else 256)
    up = struct.unpack_from(e + 'i', b, at + 8)[0]
    out = {}
    for code in range(a, z + 1):
        g = index[code - a]
        if g == 0xFFFF:
            continue
        left, right, width, above, below = sizes[g]
        rows = {}
        line = (right - left + 7) // 8
        line = (line + pad - 1) // pad * pad
        for r in range(above + below):
            piece = b[dots + places[g] + r * line:dots + places[g] + (r + 1) * line]
            bits = 0
            for x in range(right - left):
                byte = piece[x // 8]
                if not last:
                    byte = int(f'{byte:08b}'[::-1], 2)
                if byte >> (7 - x % 8) & 1:
                    bits |= 1 << (left + x)
            rows[up - above + r] = bits
        out[code] = rows
    return out


def text(value):
    c = chr(40 + value)
    return '~' if c == '\\' else c


small, large = read(sys.argv[1]), read(sys.argv[2])
codes = [*range(32, 127), *range(160, 256)]
one = ''.join(text(small.get(c, {}).get(r, 0) & 63) for c in codes for r in range(9))
two = ''.join(text(large.get(c, {}).get(r, 0) >> s & 31) for c in codes for r in range(20) for s in (0, 5))
if len(sys.argv) > 3:
    for c in map(ord, sys.argv[3]):
        for r in range(9):
            print(''.join('#' if small[c].get(r, 0) >> x & 1 else '.' for x in range(6)), end='  ')
            print()
        for r in range(20):
            print(''.join('#' if large[c].get(r, 0) >> x & 1 else '.' for x in range(10)))
else:
    print(f'fn dp_small() -> whole {{\n  return raw_addr("{one}")\n}}\n\nfn dp_large() -> whole {{\n  return raw_addr("{two}")\n}}')
