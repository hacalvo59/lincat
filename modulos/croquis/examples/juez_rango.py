# Juez independiente del rango (2026-12-06): el jacobiano analítico de las relaciones oblicuas
# del diferencial del resolutor, y sus valores singulares (Jacobi). Uso:
#   python3 juez_rango.py <carpeta con viejo.txt y nuevo.txt> <casos separados por coma>
import sys,math
M=(1<<64)-1
class Azar:
    def __init__(s,x): s.x=x
    def u(s):
        s.x=(s.x*6364136223846793005+1442695040888963407)&M; return s.x>>33
    def e(s,a,b): return a+(s.u()%(b-a+1))
    def d(s,a,b): return s.e(a*1000,b*1000)/1000
    def si(s,n): return s.u()%n==0
def relaciones(k):
    z=Azar(0x5EED0000+k*7919)
    for n in "abcdefgh": z.d(10,300); z.d(10,300)
    z.d(10,300); z.d(10,300)
    rect=[("a","b"),("c","d"),("e","f"),("g","h")]; rel=[]; fijos=set()
    for i in range(z.e(2,6)):
        a,b=z.e(0,3),z.e(0,3)
        if a==b: continue
        r1,r2=rect[a],rect[b]; q=z.e(0,4)
        if q==0: rel.append(("PAR",r1+r2))
        elif q==1: rel.append(("PERP",r1+r2))
        elif q==2: rel.append(("ANG",r1+r2,z.e(-170,170)/2))
        elif q==3: rel.append(("D",r1,z.e(10,250)))
        else: rel.append(("MEDIO",("m",)+r1))
        if i==0: fijos.add(r1[0])
    if z.si(2): fijos|={"a","c"}
    return rel,fijos
def leer(f):
    out={};cur=None
    for l in open(f):
        if l.startswith('caso '):
            k,rest=l[5:].split(' ',1); cur=int(k); out[cur]=[rest.strip(),[]]
        else:
            p=l.split(); out[cur][1].append((int(p[1])/2**32,int(p[2])/2**32))
    return out
def jacobi_eig(A):
    n=len(A); A=[r[:] for r in A]
    for _ in range(100):
        off=sum(A[i][j]**2 for i in range(n) for j in range(n) if i!=j)
        if off<1e-30: break
        for p in range(n):
            for q in range(p+1,n):
                if abs(A[p][q])<1e-300: continue
                th=(A[q][q]-A[p][p])/(2*A[p][q]); t=(1 if th>=0 else -1)/(abs(th)+math.sqrt(th*th+1)); c=1/math.sqrt(t*t+1); s=t*c
                for k in range(n):
                    akp,akq=A[k][p],A[k][q]; A[k][p]=c*akp-s*akq; A[k][q]=s*akp+c*akq
                for k in range(n):
                    apk,aqk=A[p][k],A[q][k]; A[p][k]=c*apk-s*aqk; A[q][k]=s*apk+c*aqk
    return sorted((max(A[i][i],0.0) for i in range(n)),reverse=True)
def rango(k,pts):
    rel,fijos=relaciones(k)
    nombres="abcdefghm"; P={nombres[i]:pts[i] for i in range(9)}
    nombrados=set()
    for r in rel: nombrados|=set(r[1])
    libres=sorted(n for n in nombrados if n not in fijos)
    col={}
    for n in libres: col[n]=len(col)*2
    nv=2*len(libres); filas=[]
    def g(row,n,dx,dy):
        if n in col: row[col[n]]+=dx; row[col[n]+1]+=dy
    for r in rel:
        if r[0] in("PAR","PERP","ANG"):
            a,b,c,d=r[1]; u=(P[b][0]-P[a][0],P[b][1]-P[a][1]); v=(P[d][0]-P[c][0],P[d][1]-P[c][1])
            if r[0]=="PAR": wc,wd=1,0
            elif r[0]=="PERP": wc,wd=0,1
            else: th=math.radians(r[2]); wc,wd=math.cos(th),-math.sin(th)
            # f = wc*cross(u,v) + wd*dot(u,v); d/du = wc*(v_y,-v_x)+wd*v ; d/dv = wc*(-u_y,u_x)+wd*u
            du=(wc*v[1]+wd*v[0], -wc*v[0]+wd*v[1]); dv=(-wc*u[1]+wd*u[0], wc*u[0]+wd*u[1])
            row=[0.0]*nv; g(row,b,*du); g(row,a,-du[0],-du[1]); g(row,d,*dv); g(row,c,-dv[0],-dv[1]); filas.append(row)
        elif r[0]=="D":
            a,b=r[1]; u=(P[b][0]-P[a][0],P[b][1]-P[a][1]); row=[0.0]*nv; g(row,b,2*u[0],2*u[1]); g(row,a,-2*u[0],-2*u[1]); filas.append(row)
        else:
            m,a,b=r[1]
            for e in (0,1):
                row=[0.0]*nv
                if m in col: row[col[m]+e]+=1
                if a in col: row[col[a]+e]-=0.5
                if b in col: row[col[b]+e]-=0.5
                filas.append(row)
    if nv==0: return 0,nv,[]
    # normalizar filas (la escala de cada ecuación no cambia el rango)
    F=[]
    for row in filas:
        nr=math.sqrt(sum(x*x for x in row))
        if nr>0: F.append([x/nr for x in row])
    JtJ=[[sum(F[i][a]*F[i][b] for i in range(len(F))) for b in range(nv)] for a in range(nv)]
    ev=jacobi_eig(JtJ); sv=[math.sqrt(x) for x in ev]
    r=sum(1 for s in sv if s>1e-6*max(sv[0],1e-300))
    return r,nv,sv
v=leer(sys.argv[1]+'/viejo.txt'); n=leer(sys.argv[1]+'/nuevo.txt')
casos=[int(x) for x in sys.argv[2].split(',')]
for k in casos:
    if k%3!=1: print(k,"no es oblicuo"); continue
    for nom,src in (("vieja",v),("nueva",n)):
        h=src[k][0]; r,nv,sv=rango(k,src[k][1])
        lib=int(h.split()[-1]) if 'libres' in h else None
        gap=[f"{s:.1e}" for s in sv[max(0,r-2):r+2]]
        print(f"caso {k} {nom}: dice {h:40s} | juez: rango {r} de {nv} → libres {nv-r if nv else 0}+(no nombrados)  σ alrededor del corte {gap}")

def resumen(nombre, src):
    bien=mal=noconv=0
    for k in src:
        if k%3!=1: continue
        h=src[k][0]
        if not h.startswith('Resuelto'): noconv+=1; continue
        r,nv,sv=rango(k,src[k][1]); lib=int(h.split()[-1])
        if lib==nv-r: bien+=1
        else: mal+=1
    print(f"{nombre:28s} oblicuos resueltos {bien+mal}: libres bien {bien}, mal {mal}; en conflicto {noconv}")
