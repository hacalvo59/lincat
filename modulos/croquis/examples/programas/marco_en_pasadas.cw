CW 1
# Un marco hondo en pasadas: tablero de 400 x 180 x 18 (mm)
BLOQUE 400 180 18
MAYA 0 9

CARA arriba
PROF 8                    # el marco: 8 mm, en pasadas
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
PROF 1                    # la palabra
P t 147 80
T t 20 "ROBLE"

CARA frente               # el canto
PROF 3.5
P g0 0 9
P g1 400 9
R g0 g1
