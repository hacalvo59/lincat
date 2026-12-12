#!/usr/bin/env python3
"""Referencia independiente del Q64 (2026-12-06): enteros exactos y 80 cifras decimales.
Escribe src/q64/vectores.rs con los resultados correctos que comparan las pruebas.
Uso: python3 herramientas/vectores_q64.py > src/q64/vectores.rs"""
import random, math
from decimal import Decimal as D, getcontext
from fractions import Fraction as F
getcontext().prec = 90
random.seed(20261206)
M128 = (1 << 128) - 1
IMAX, IMIN = (1 << 127) - 1, -(1 << 127)

def red(fr):  # redondeo al más cercano, las mitades se alejan del cero
    s = -1 if fr < 0 else 1
    a = abs(fr); q = a.numerator // a.denominator; r = a - q
    if r * 2 >= 1: q += 1
    return s * q
def sat(v): return max(IMIN, min(IMAX, v))

def atan_inv(n):
    x = D(1) / n; x2 = x * x; s = D(0); t = x; k = 1; sg = 1
    while True:
        term = t / k
        if term < D(10) ** -85: break
        s += term if sg > 0 else -term
        t *= x2; k += 2; sg = -sg
    return s
PI = 4 * (4 * atan_inv(5) - atan_inv(239))
def sin_d(x):
    x = x % (2 * PI); s = D(0); t = x; k = 1
    while abs(t) > D(10) ** -85:
        s += t; t = -t * x * x / ((k + 1) * (k + 2)); k += 2
    return s
def cos_d(x):
    x = x % (2 * PI); s = D(0); t = D(1); k = 0
    while abs(t) > D(10) ** -85:
        s += t; t = -t * x * x / ((k + 1) * (k + 2)); k += 2
    return s
def atan_d(t):  # t en [0,1]
    if t > D(2).sqrt() - 1:
        return PI / 4 + atan_d_serie((t - 1) / (t + 1))
    return atan_d_serie(t)
def atan_d_serie(u):
    s = D(0); p = u; k = 1; sg = 1
    while abs(p) > D(10) ** -85:
        s += p / k if sg > 0 else -p / k
        p *= u * u; k += 2; sg = -sg
    return s
def atan2_d(y, x):
    if x == 0 and y == 0: return D(0)
    ax, ay = abs(x), abs(y)
    a = atan_d(ay / ax) if ay <= ax else PI / 2 - atan_d(ax / ay)
    if x < 0: a = PI - a
    if y < 0: a = -a
    return a
def q64d(v):  # Decimal → Q64 crudo, al más cercano
    return int((v * (D(2) ** 64)).to_integral_value(rounding='ROUND_HALF_EVEN'))

def rnd128(): 
    return random.choice([random.getrandbits(128), random.getrandbits(random.randint(1, 128)), (1 << random.randint(0, 127)) + random.randint(-3, 3)]) & M128
out = ["//! Vectores de referencia del Q64, generados por `herramientas/vectores_q64.py` (enteros",
       "//! exactos y 80 cifras decimales). No editar a mano.", "",]
# 1. producto u128 x u128
filas = []
for _ in range(300):
    a, b = rnd128(), rnd128(); p = a * b
    filas.append(f"({a}, {b}, {p >> 128}, {p & M128})")
out.append("pub const MUL_U128: &[(u128, u128, u128, u128)] = &[" + ", ".join(filas) + "];")
# 2. división U256 / u128
filas = []
for _ in range(600):
    d = random.choice([random.getrandbits(random.randint(1, 64)), random.getrandbits(random.randint(65, 128)), M128 - random.randint(0, 5), (1 << 64) + random.randint(0, 9)]) or 1
    q = random.getrandbits(random.randint(1, 128)); r = random.randint(0, d - 1); n = q * d + r
    if n >> 128 >= d: continue
    filas.append(f"({n >> 128}, {n & M128}, {d}, {q}, {r})")
out.append("pub const DIV_U256: &[(u128, u128, u128, u128, u128)] = &[" + ", ".join(filas) + "];")
# 3. raíz entera de U256
filas = []
for _ in range(300):
    n = random.getrandbits(random.randint(1, 256)); filas.append(f"({n >> 128}, {n & M128}, {math.isqrt(n)})")
out.append("pub const RAIZ_U256: &[(u128, u128, u128)] = &[" + ", ".join(filas) + "];")
# 4. Q64: producto, cociente, raíz
def rq64():
    b = random.randint(1, 126); v = random.getrandbits(b); return -v if random.random() < 0.5 else v
filas = []
for _ in range(400):
    a, b = rq64(), rq64(); filas.append(f"({a}, {b}, {sat(red(F(a * b, 1 << 64)))})")
out.append("pub const MUL_Q64: &[(i128, i128, i128)] = &[" + ", ".join(filas) + "];")
filas = []
for _ in range(400):
    a, b = rq64(), rq64() or 1; filas.append(f"({a}, {b}, {sat(red(F(a << 64, b)))})")
out.append("pub const DIV_Q64: &[(i128, i128, i128)] = &[" + ", ".join(filas) + "];")
filas = []
for _ in range(300):
    a = abs(rq64()); filas.append(f"({a}, {math.isqrt(a << 64)})")
out.append("pub const RAIZ_Q64: &[(i128, i128)] = &[" + ", ".join(filas) + "];")
filas = []
for _ in range(200):
    n, d = random.randint(-(1 << 62), 1 << 62), random.choice([random.randint(1, 1000), random.randint(1, 1 << 62)]) * random.choice([1, -1])
    filas.append(f"({n}, {d}, {sat(red(F(n << 64, d)))})")
out.append("pub const FRACCION: &[(i64, i64, i128)] = &[" + ", ".join(filas) + "];")
# 5. seno, coseno, atan2
angs = [D(0), PI / 4, PI / 2, PI, -PI / 2, PI / 4 + D(10) ** -15, D(1), D(-1)]
angs += [D(random.uniform(-7, 7)) for _ in range(200)] + [D(random.uniform(-1e6, 1e6)) for _ in range(40)] + [D(random.uniform(-1e-6, 1e-6)) for _ in range(20)]
filas = []
for x in angs:
    xq = q64d(x); xv = D(xq) / (D(2) ** 64)  # el ángulo exacto que representa el Q64
    filas.append(f"({xq}, {q64d(sin_d(xv))}, {q64d(cos_d(xv))})")
out.append("pub const SIN_COS: &[(i128, i128, i128)] = &[" + ", ".join(filas) + "];")
filas = []
pares = [(0, 1), (1, 0), (0, -1), (-1, 0), (1, 1), (-1, -1), (3, 4)] + [(random.uniform(-500, 500), random.uniform(-500, 500)) for _ in range(250)] + [(random.uniform(-1e-9, 1e-9), random.uniform(-1, 1)) for _ in range(20)]
for (y, x) in pares:
    yq, xq = q64d(D(y)), q64d(D(x))
    filas.append(f"({yq}, {xq}, {q64d(atan2_d(D(yq), D(xq)))})")
out.append("pub const ATAN2: &[(i128, i128, i128)] = &[" + ", ".join(filas) + "];")
# 6. decimales: leer
filas = []
for _ in range(200):
    ent = random.randint(0, 10 ** random.randint(0, 15)); dec = random.randint(0, 20)
    frac = random.randint(0, 10 ** dec - 1) if dec else 0
    txt = f"{ent}" + (f".{frac:0{dec}d}" if dec else ""); neg = random.random() < 0.4
    v = red(F(ent) * (1 << 64) + F(frac * (1 << 64), 10 ** dec)) if dec else ent << 64
    filas.append(f"(\"{'-' if neg else ''}{txt}\", {-v if neg else v})")
out.append("pub const LEER: &[(&str, i128)] = &[" + ", ".join(filas) + "];")
# escribir
filas = []
for _ in range(200):
    v = rq64() >> random.randint(0, 60); dec = random.randint(0, 20)
    r = red(F(v * 10 ** dec, 1 << 64)); neg = r < 0; r = abs(r)
    s = str(r).rjust(dec + 1, "0"); s = (s[:-dec] + "." + s[-dec:]) if dec else s
    filas.append(f"({v}, {dec}, \"{'-' if neg else ''}{s}\")")
out.append("pub const ESCRIBIR: &[(i128, u32, &str)] = &[" + ", ".join(filas) + "];")
print("\n".join(out))
