# Many closed 3D loops, split on the 0.76.0 release; each judged by its area and piece count, and by the proposed rule
# (a cut edge whose middle is off the curve, on a wall that turns away from the sweep somewhere along it).
import json,math,subprocess,glob,sys,os,concurrent.futures as cf
CLI=os.environ['CLI']
OUT=os.environ.get('OUT','out'); os.makedirs(OUT,exist_ok=True)
cyl=[{"command":"solid.cylinder","params":{"diameter":40,"height":60,"base":[0,0,0],"name":"C","body_name":"B"}}]
tube=[{"command":"solid.cylinder","params":{"diameter":80,"height":60,"base":[0,0,0],"name":"C","body_name":"B"}},{"command":"solid.cylinder","params":{"diameter":40,"height":60,"base":[0,0,0],"name":"D","operation":"cut","targets":["B"]}}]
cone=[{"command":"solid.cone","params":{"diameter":60,"top_diameter":20,"height":50,"base":[0,0,0],"name":"C","body_name":"B"}}]
def sheet(deg):
    a=math.radians(deg/2)
    return [{"command":"sketch.create","params":{"plane":"XY","name":"SH"}},{"command":"sketch.arc.three_point","params":{"start":[20*math.cos(-a),20*math.sin(-a)],"end":[20*math.cos(a),20*math.sin(a)],"through":[20,0]}},{"command":"sketch.finish","params":{}},{"command":"surface.extrude","params":{"sketch":"SH","curves":["a1"],"distance":60,"body_name":"B"}}]
# a wall round a closed spline: the outline x = 25 cos u, y = 16 sin u + 3 cos 2u read off 48 fit points; the loops are lifted
# from (u, z) onto that spline's own points, so they are dense enough to lie on it only where the outline is well fitted
def wavy(u): return [25*math.cos(u),16*math.sin(u)+3*math.cos(2*u)]
swall=[{"command":"sketch.create","params":{"plane":"XY","name":"SH"}},{"command":"sketch.spline.fit_point","params":{"points":[wavy(2*math.pi*i/96) for i in range(96)],"periodic":True}},{"command":"sketch.finish","params":{}},{"command":"solid.extrude","params":{"sketch":"SH","distance":60,"body_name":"B"}}]
def slen(z0,z1u):  # area on the wall of the loop (u(t), z(t)): the integral of z ds round it
    tot=0
    for (u0,za),(u1,zb) in zip(z1u,z1u[1:]+z1u[:1]):
        m=20
        for i in range(m):
            a=u0+(u1-u0)*i/m;b=u0+(u1-u0)*(i+1)/m; p,q=wavy(a),wavy(b); tot+=math.dist(p,q)*(za+(zb-za)*(i+.5)/m)*(1 if b>a else -1)
    return abs(tot)
def on(s,z,c): u=s/20+c; return [20*math.cos(u),20*math.sin(u),z]
S=math.sin(math.atan(.4)); K=math.cos(math.atan(.4))
def onc(x,y,c):
    r=math.hypot(x,y); u=math.atan2(y,x)/S+c
    return [r*S*math.cos(u),r*S*math.sin(u),75-r*K]
def poly(p): return abs(sum(p[i][0]*p[i-1][1]-p[i-1][0]*p[i][1] for i in range(len(p))))/2
def dist(p,poly3):
    best=1e9
    for a,b in zip(poly3,poly3[1:]):
        d=[b[i]-a[i] for i in range(3)]; l=sum(x*x for x in d); t=max(0,min(1,sum((p[i]-a[i])*d[i] for i in range(3))/l)) if l else 0
        best=min(best,math.dist(p,[a[i]+t*d[i] for i in range(3)]))
    return best
def script(base,pts,face): return {"commands":base+[{"command":"model.edges","params":{"body":"B"}},{"command":"sketch.create","params":{"plane":"XY","name":"W"}},{"command":"sketch.options","params":{"sketch_3d":True}},{"command":"sketch.spline3d","params":{"points":pts+[pts[0]]}},{"command":"sketch.finish","params":{}},{"command":"solid.split_face","params":{"faces":[face],"body":"B","sketch":"W"}},{"command":"model.faces","params":{"body":"B"}},{"command":"model.edges","params":{"body":"B"}}]}
def jobs():
    J=[]
    def ell(h,N,b=12,seed=0): return [(math.radians(h)*20*math.cos(2*math.pi*i/N+seed),30+b*math.sin(2*math.pi*i/N+seed)) for i in range(N)]
    for h in (10,30,45,60,75,80,85,88,89,90,91,92,95,100,110,120,135,150,170):
        for c in (0,90,180):
            for N in (72,) if h not in (60,85,95) else (24,72,160):
                q=ell(h,N); J.append((f"cyl_{h}_{c}_{N}",cyl,[on(s,z,math.radians(c)) for s,z in q],on(0,30,math.radians(c)),poly(q),h))
        q=ell(h,72); J.append((f"hole_{h}",tube,[on(s,z,math.pi) for s,z in q],on(0,30,math.pi),poly(q),h))
        if h<=170:
            rho=20/S;a=math.radians(h)*S;q=[]
            for i in range(120):
                t=2*math.pi*i/120; r=rho+9*math.sin(t); q.append((r*math.cos(a*math.cos(t)),r*math.sin(a*math.cos(t))))
            J.append((f"cone_{h}",cone,[onc(x,y,math.pi) for x,y in q],onc(rho,0,math.pi),poly(q),h))
        if h<=100: q=ell(h,72); J.append((f"sheet270_{h}",sheet(270),[on(s,z,0) for s,z in q],on(0,30,0),poly(q),h))
        if h<=85: q=ell(h,72); J.append((f"sheet180_{h}",sheet(180),[on(s,z,0) for s,z in q],on(0,30,0),poly(q),h))
        if h in (30,60,75,85,95,110,135,150):
            q=[(math.radians(h)*math.cos(2*math.pi*i/96),30+12*math.sin(2*math.pi*i/96)) for i in range(96)]
            J.append((f"spline_{h}",swall,[wavy(u)+[z] for u,z in q],wavy(0)+[30],slen(0,q),h))
    for T in (60,90,120,150):
        for dense in (12,160):
            c=math.pi;L=20*math.radians(T);n=22
            q=[(L*i/n,42) for i in range(n+1)]+[(L+3*math.cos(t),30+12*math.sin(t)) for t in [math.pi/2-math.pi*i/12 for i in range(1,12)]]+[(L*(1-i/n),18) for i in range(n+1)]+[(-3*math.cos(t),30+12*math.sin(t)) for t in [-math.pi/2+math.pi*i/dense for i in range(1,dense)]]
            J.append((f"band_{T}_{dense}",cyl,[on(s,z,c) for s,z in q],on(-2,30,c),poly(q),T))
    # loops right round the wall: the part below the curve
    for name,f in (("flat",lambda u:30),("tilt",lambda u:30+10*math.cos(u)),("tilt90",lambda u:30+10*math.sin(u)),("wave",lambda u:30+5*math.cos(3*u)),("wave2",lambda u:30+5*math.sin(2*u))):
        N=72; q=[(20*2*math.pi*i/N,f(2*math.pi*i/N)) for i in range(N)]
        J.append((f"ring_{name}",cyl,[on(s,z,0) for s,z in q],on(0,58,0),sum(z for _,z in q)*20*2*math.pi/N,180))
    return J
def last(d,k): return [x for x in d if isinstance(x,dict) and isinstance(x.get(k),list)]
def run(j):
    name,b,pts,face,area,h=j; fn=f"{OUT}/{name}.json"; json.dump(script(b,pts,face),open(fn,'w'))
    p=subprocess.run([CLI,'run',fn,'--param-check','strict','--results'],capture_output=True,text=True,timeout=300)
    open(fn+'.out','w').write(p.stdout+p.stderr)
    try: d=json.JSONDecoder().raw_decode(p.stdout[p.stdout.find('['):])[0]; F=last(d,'faces')[-1]['faces']; E0=last(d,'edges')[0]['edges']; E=last(d,'edges')[-1]['edges']
    except Exception: return name,area,None,(p.stderr+p.stdout)[-200:],None,None
    kinds=max(sorted({f['surface_type'] for f in F}-{'plane'}),key=lambda k:sum(1 for f in F if f.get(k) or f['surface_type']==k))
    w=[f['area'] for f in F if f['surface_type']==kinds and (not name.startswith('hole') or f['area']<7600)]
    if name.startswith('hole'): w=[a for a in w if abs(a-2*math.pi*40*60)>1]
    tot=sum(w); n=len(w); sub=False
    for m in range(1,2**n-1):
        a=sum(w[i] for i in range(n) if m>>i&1)
        if abs(a-area)<=2e-3*area: sub=True;break
    c3=pts+[pts[0]]
    # cut edges: middle on no edge the body had (caps at the ends in z, straight seams/sides known from their ends and middle)
    def had(e):
        for o in E0:
            if o['start'] and o['end'] and math.dist(o['start'],o['end'])>1e-6 and abs(o['length']-math.dist(o['start'],o['end']))<1e-6 and dist(e['mid'],[o['start'],o['end']])<1e-6: return True
        return min(abs(e['mid'][2]-z) for z in (0,50 if name.startswith('cone') else 60))<1e-6 or (e['start'] and e['end'] and math.dist(e['start'][:2],e['end'][:2])<1e-6 and abs(e['length']-math.dist(e['start'],e['end']))<1e-6)
    off=max([dist(e['mid'],c3) for e in E if not had(e)] or [0])
    return name,area,n,[round(x,2) for x in w],sub,off
if __name__=='__main__':
    sel=sys.argv[1:]; J=[j for j in jobs() if not sel or any(j[0].startswith(s) for s in sel)]
    with cf.ThreadPoolExecutor(4) as ex:
        for r in ex.map(run,J):
            n,a,k,w,s,o=r
            print(f"{n:16s} true {a:8.2f} "+(f"ERR {w[-150:]!r}" if k is None else f"pieces {k} {'AREA-OK ' if s else 'area-BAD'} off {o:.4f} {w}"),flush=True)
