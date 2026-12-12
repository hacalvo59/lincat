CW 1
# Frente de cajón: tablero de 400 x 180 x 18 (mm)
BLOQUE 400 180 18
MAYA 0 9                  # la cruz, celdas de 512 mm

CARA arriba
CAPA grabado
PROF 2                    # la ranura del marco
P b0 35 20
P b1 365 20
P r0 380 35
P r1 380 145
P t0 365 160
P t1 35 160
P l0 20 145
P l1 20 35
P c1 365 35
P c2 365 145
P c3 35 145
P c4 35 35
R b0 b1
A c1 b1 r0
R r0 r1
A c2 r1 t0
R t0 t1
A c3 t1 l0
R l0 l1
A c4 l1 b0
# la intención del marco: en escuadra, tangente en las esquinas, R15, 360 x 140, anclado en c4
H b0 b1
H t0 t1
V r0 r1
V l0 l1
V c1 b1
H c1 r0
H c2 r1
V c2 t0
V c3 t1
H c3 l0
H c4 l1
V c4 b0
IGUAL c1 c2
IGUAL c2 c3
IGUAL c3 c4
RADIO c4 15
DH l1 r0 360
DV b0 t1 140
FIJO c4
PROF 1                    # la palabra
P t 147 80
T t 20 "ROBLE"
CAPA perforado
PROF 18                   # la manija: dos agujeros pasantes
P m1 110 135
P m2 290 135
AGUJERO m1
AGUJERO m2
CAPA vaciado
PROF 1.5                  # y un círculo rebajado entre los dos
P o 200 135
C o 15

CARA frente               # el canto: 400 x 18
CAPA grabado
PROF 3.5
P g0 0 9
P g1 400 9
R g0 g1
