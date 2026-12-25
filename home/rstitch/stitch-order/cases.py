"""python3 cases.py CLI: writes cases.json (hand values, all orders). python3 cases.py CLI check: runs them; also shells, edges, vertices."""
import sys,os; sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),"scratch"))
import orders as O, itertools, json, math
from concurrent.futures import ThreadPoolExecutor
O.CLI=sys.argv[1]; HERE=os.path.dirname(os.path.abspath(__file__))
def arc(n,R,a0,a1,kind,h):
    """a sheet whose edge is the arc of radius R from a0 to a1 (degrees) in z=0: wall up/down by h, or flat ring outward/inward by h"""
    p=lambda r,a:[round(r*math.cos(math.radians(a)),9),round(r*math.sin(math.radians(a)),9)]
    m=(a0+a1)/2
    s=[("sketch.create",dict(name="S"+n,plane="XY")),("sketch.arc.three_point",dict(start=p(R,a0),through=p(R,m),end=p(R,a1)))]
    if kind=="wall": return s+[("sketch.finish",{}),("surface.extrude",dict(sketch="S"+n,distance=h,body_name=n,curves=["a1"]))]
    r=R+h
    return s+[("sketch.line",dict(points=[p(R,a1),p(r,a1)])),("sketch.arc.three_point",dict(start=p(r,a1),through=p(r,m),end=p(r,a0))),("sketch.line",dict(points=[p(r,a0),p(R,a0)])),("sketch.finish",{}),("surface.patch",dict(sketch="S"+n,body_name=n))]
if __name__=="__main__":
    W=lambda hs,step=None:[O.wall(i,(step or 360/len(hs))*i,h) for i,h in enumerate(hs)]
    sets=[]
    def star(name,hs,want): sets.append((name,W(hs),30*sum(hs),want,None))
    star("tops 20 14 24 11",[20,14,24,11],(1,4,18,13)); star("tops 24 20 14 11",[24,20,14,11],(1,4,18,13)); star("tops 24 14 20 11",[24,14,20,11],(1,4,18,13))
    star("tops 20 14 11",[20,14,11],(1,3,13,10)); star("tops 20 14",[20,14],(1,2,8,7)); star("tops 20 20 14 14",[20,20,14,14],(1,4,15,11))
    sp=[(0,20),(10,30),(5,25),(0,30)]
    sets.append(("spans 0-20 10-30 5-25 0-30",[O.wall(i,90*i,h,lo=l) for i,(l,h) in enumerate(sp)],30*sum(h-l for l,h in sp),(1,4,20,14),None))
    R=40; k=[("wall",20),("ring",15),("wall",-20),("ring",-15)]
    for sp in ((100,70,120,55),(100,120,70,55),(55,70,120,100)):
        ar=sum(math.radians(b)*(R*abs(h) if t=="wall" else abs((R+h)**2-R**2)/2) for b,(t,h) in zip(sp,k))
        sets.append(("arc to %d %d %d %d"%sp,[arc(f"A{i}",R,0,b,t,h) for i,(b,(t,h)) in enumerate(zip(sp,k))],ar,(1,4,18,13),None))
    for name,sp,want in (("five sheets",[(1,6,.30),(1,6,.53),(0,6,.46),(1,4,.77),(2,6,.60)],(1,5,23,15)),("six sheets",[(2,9,.282),(0,6,.583),(2,11,.35),(0,9,.771),(2,9,.817),(0,5,.356)],(1,6,29,18))):
        sets.append((name,[O.wall(i,360*t,h,lo=l) for i,(l,h,t) in enumerate(sp)],30*sum(h-l for l,h,_ in sp),want,None))
    cases=[]
    for name,ws,area,want,_ in sets:
        n=len(ws); base=[c for w in ws for c in w]
        for p in list(itertools.permutations(range(n)))[::1 if n<6 else 11]:
            cases.append((f"{name}: order {''.join(str(i+1) for i in p)}",base+[("surface.stitch",dict(bodies=[f'A{i}' for i in p],allow_open=True,body_name="S"))],area,want))
    base=[c for w in W([20,14,24,11])+[O.wall(i,0,10,o=(30,100+40*i)) for i in range(4,12)] for c in w]
    for p in itertools.permutations(range(4)):
        s=base+[("surface.stitch",dict(bodies=[f"A{i}" for i in [*p,*range(4,12)]],allow_open=True,body_name="S"))]
        cases.append((f"eight more sheets: order {''.join(str(i+1) for i in p)}",s,30*69+8*300,(9,12,50,45)))
    with ThreadPoolExecutor(8) as ex: rs=list(ex.map(lambda c:O.run(c[1]),cases))
    out=[];bad=0
    for (name,cm,area,want),r in zip(cases,rs):
        if isinstance(r,str): m="refused "+" ".join(r.split())[:110]
        elif want is None: m=""
        else:
            m="" if len(r[1])==1 and r[1][0]==want and abs(r[2]-area)<1e-4*area else f"{r[1]} {r[2]} want {want} {area:.3f}"
        bad+=bool(m); print("BAD" if m else "ok ",name,m)
        w=None if want is None else dict(area=area,bodies=1,kernel=[want[0],want[1],want[3]])
        out.append(dict(name=name,commands=[dict(command=a,params=b) for a,b in cm],**({} if w is None else dict(want=w))))
    print(len(cases)-bad,"of",len(cases))
    if "check" not in sys.argv: json.dump(dict(cases=out),open(HERE+"/cases.json","w"))
