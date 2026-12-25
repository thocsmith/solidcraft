"""python3 compare_orders.py REL BRANCH [N]: sews sheets that close spaces, and stars on a line, in N random orders with both CLIs.
Prints each order that REL builds and the branch refuses (NEWLY REFUSED) or builds otherwise (CHANGED). Exit 1 if there is one,
2 if REL gives none of a set the body it should (a wrong or broken CLI would otherwise pass).
python3 compare_orders.py REL: what REL makes of each set.
python3 compare_orders.py REL --record FILE [N]: keeps REL's results in FILE; FILE (.json) can then stand for REL on another machine."""
import sys,json,random,itertools,subprocess,tempfile,collections
from concurrent.futures import ThreadPoolExecutor
P=lambda o,x,y,w,h:(o,x,y,w,h)
X,Y,Z=[1,0,0],[0,1,0],[0,0,1]
def sheet(n,o,x,y,w,h): return [("sketch.create",dict(name="S"+n,plane=dict(origin=o,x_dir=x,y_dir=y))),("sketch.line",dict(points=[[0,0],[w,0],[w,h],[0,h]],closed=True)),("sketch.finish",{}),("surface.patch",dict(sketch="S"+n,body_name=n))]
def box(x,ends): # the four sides of a box from x to x+20, 20 x 20, and its ends asked for
    s=[([x,0,0],X,Y,20,20),([x,0,20],X,Y,20,20),([x,0,0],X,Z,20,20),([x,20,0],X,Z,20,20)]
    return s+[([x+20*e,0,0],Y,Z,20,20) for e in ends]
star=lambda x,hs:[([x,50,0],d,Z,15,h) for d,h in zip(([1,0,0],[0,1,0],[-1,0,0],[0,-1,0]),hs)]
two=box(0,(0,1))+box(20,(1,))
SETS={ # name: sheets, then the faces of what 0.72.0 builds in most orders and whether it is closed
 "two boxes that share a wall":(two,10,True),
 "three boxes in a row":(two+box(40,(1,)),14,True),
 "a box, a sheet on an edge":(box(0,(0,1))+[([0,0,20],X,Z,20,10)],7,False),
 "two boxes, four sheets of different heights beside them":(two+star(80,(20,14,24,11)),15,False),
 "four sheets, 20 14 24 11":(star(0,(20,14,24,11)),4,False),
}
def run(cli,sheets,order):
    cm=[c for i,s in enumerate(sheets) for c in sheet(f"A{i}",*s)]+[("surface.stitch",dict(bodies=[f"A{i}" for i in order],allow_open=True,body_name="S")),("inspect.measure",{})]
    with tempfile.TemporaryDirectory() as d:
        json.dump(dict(commands=[dict(command=a,params=b) for a,b in cm]),open(d+"/s.json","w"))
        p=subprocess.run(["nice",cli,"run",d+"/s.json","--param-check","strict","--results","--json-out",d+"/o.json"],capture_output=True,text=True)
        try: r=json.load(open(d+"/o.json"))
        except Exception: return "refused: "+" ".join(p.stderr.split())[-90:]
    if isinstance(r,dict): return "refused: "+" ".join(str(r["error"]["error"]).split())[:90]
    b=r[-1]["bodies"]; return json.dumps([(x["kernel"],x["closed"],round(x["area_mm2"],3),round(x["volume_mm3"] or 0,3)) for x in b])
def main():
    rel=sys.argv[1]; rec=sys.argv.pop(3) if len(sys.argv)>3 and sys.argv[2]=='--record' else None
    if rec: sys.argv.pop(2)
    kept=json.load(open(rel)) if rel.endswith('.json') else None; keep={}
    new=sys.argv[2] if len(sys.argv)>2 and not rec else None; none=[]; N=int(sys.argv[2 if rec else 3]) if len(sys.argv)>(2 if rec else 3) else 500; bad=0
    for name,(sh,faces,closed) in SETS.items():
        r=random.Random(1); n=len(sh); al=list(itertools.permutations(range(n))) if n<6 else [tuple(r.sample(range(n),n)) for _ in range(N)]
        if kept: al=[tuple(o) for o in kept[name][0]]
        with ThreadPoolExecutor(4 if rec else 8) as ex: A=kept[name][1] if kept else list(ex.map(lambda o:run(rel,sh,o),al)); B=list(ex.map(lambda o:run(new,sh,o),al)) if new else None
        keep[name]=[al,A]
        print(f"== {name}: {len(al)} orders"); 
        for k,v in collections.Counter(A).most_common(): print("  release",v,k,"e.g.",al[A.index(k)])
        built=[json.loads(a) for a in A if not a.startswith("refused")]
        if not any(sum(k["faces"] for k,*_ in b)==faces and any(c for _,c,*_ in b)==closed for b in built): none.append(name)
        if B:
            for k,v in collections.Counter(B).most_common(): print("  branch ",v,k)
            for o,a,b in zip(al,A,B):
                if a!=b and not a.startswith("refused"): bad+=1; print("  NEWLY REFUSED" if b.startswith("refused") else "  CHANGED",o,a,"->",b)
    if rec: json.dump(keep,open(rec,'w'))
    if none: print("the release never gives the expected body:",none); sys.exit(2)
    if new: print("newly refused or changed:",bad); sys.exit(bad>0)
if __name__=="__main__": main()
