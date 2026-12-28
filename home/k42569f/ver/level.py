"""Each case turned so that its lower loop's own normal is z (0.75.0, Mac): how far the patch leaves the loop's heights along it."""
import sys,os,json,math,copy
sys.path[:0]=[os.path.dirname(os.path.abspath(__file__))]
import verify
from concurrent.futures import ThreadPoolExecutor
def cross(a,b): return [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]
def loop(c,name="P"):
    out,on=[],False
    for x in c["commands"]:
        p=x.get("params") or {}
        if x["command"]=="sketch.create3d": on=p["name"]==name
        elif on and x["command"] in("sketch.line3d","sketch.spline3d"): out+=[list(map(float,q)) for q in p["points"][:-1]]
    return out
def normal(L):
    n=len(L);o=[sum(p[i] for p in L)/n for i in range(3)];A=[0]*3
    for k in range(n): A=[x+y for x,y in zip(A,cross([a-b for a,b in zip(L[k],o)],[a-b for a,b in zip(L[(k+1)%n],o)]))]
    l=math.sqrt(sum(a*a for a in A));A=[a/l for a in A]
    return A if max(A,key=abs)>0 else [-a for a in A]
def turn(n):  # the least turn that takes n to z
    x,y,z=n;k=1/(1+z)
    return [[1-k*x*x,-k*x*y,-x],[-k*x*y,1-k*y*y,-y],[x,y,z]]
def level(c):
    M=turn(normal(loop(c)));c=copy.deepcopy(c);r=lambda q:[sum(a*b for a,b in zip(w,q)) for w in M]
    for x in c["commands"]:
        p=x.get("params") or {}
        for key in("points","edges"):
            if key in p: p[key]=[r(q) for q in p[key]]
    c["name"]+=" level";c["vary"]=[];return c
def least(c):
    L=loop(c);m=[sum(p[i] for p in L)/len(L) for i in range(3)];n=normal(L);h=[sum(a*b for a,b in zip(p,n)) for p in L];H=max(h)-min(h)
    return H,max(.1*H,max(math.dist(p,m) for p in L)*math.tan(math.radians(.05)))
def past(c,r):  # c level
    z=lambda n:[p[2] for p in loop(c,n)]
    P,Q=z("P"),z("Q");up=min(Q)-min(P);E=r["bodies"].get("E");b=(E or next(iter(r["bodies"].values())))["box"]
    return max(min(P)-b[2],b[5]-max(P)-(0 if E else up))
if __name__=="__main__":  # level.py CASES.json: every case whose loop leans gets a twin turned level
    d=json.load(open(sys.argv[1]));d["cases"]=[c for c in d["cases"] if not c["name"].endswith(" level")]
    d["cases"]+=[level(c) for c in d["cases"] if math.degrees(math.acos(min(1,normal(loop(c))[2])))>.01]
    json.dump(d,open(sys.argv[1],"w"));print(len(d["cases"]),"cases")
