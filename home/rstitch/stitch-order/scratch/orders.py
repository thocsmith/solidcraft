import json,math,sys,subprocess,itertools,tempfile,os
from concurrent.futures import ThreadPoolExecutor
CLI=os.path.expanduser("~/solidcraft-releases/0.72.0/cli/solidcraft-cli-0.72.0-macos-aarch64/solidcraft-cli")
def wall(i,ang,h0,h1=None,lo=0,L=30,lean=0,o=(30,30)):
    h1=h0 if h1 is None else h1
    a=math.radians(ang); x=[round(math.cos(a),12),round(math.sin(a),12),0]
    n=f"A{i}"
    return [("sketch.create",dict(name="S"+n,plane=dict(origin=[*o,0],x_dir=x,y_dir=[0,0,1.0]))),
     ("sketch.line",dict(points=[[0,lo],[L,lo],[L,h1],[0,h0]],closed=True)),("sketch.finish",{}),
     ("surface.patch",dict(sketch="S"+n,body_name=n))]
def run(cmds,strict=True):
    with tempfile.TemporaryDirectory() as d:
        c=[dict(command=a,params=b) for a,b in cmds]
        json.dump(dict(commands=c+[dict(command="inspect.measure",params={})]),open(d+"/s.json","w"))
        p=subprocess.run(["nice",CLI,"run",d+"/s.json","--param-check","strict","--results","--json-out",d+"/o.json"],capture_output=True,text=True)
        try:r=json.load(open(d+"/o.json"))
        except Exception:return p.stderr[-300:]
        if isinstance(r,dict): return "REFUSED "+str(r["error"]["error"])[:200]
        m=r[-1];B=m["bodies"]
        return (len(B),[(b["kernel"]["shells"],b["kernel"]["faces"],b["kernel"]["edges"],b["kernel"]["vertices"]) for b in B],round(m["total"]["area_mm2"],4),(r[-2].get("warning")or"")[:100] if isinstance(r[-2],dict) else "")
def orders(walls,perms=None,**kw):
    base=[c for w in walls for c in w]; n=len(walls)
    perms=list(perms or itertools.permutations(range(n)))
    def f(p): return p,run(base+[("surface.stitch",dict(bodies=[f"A{i}" for i in p],allow_open=True,**kw))])
    with ThreadPoolExecutor(8) as ex: return list(ex.map(f,perms))
if __name__=="__main__":
    hs=[20,14,24,11]
    for p,r in orders([wall(i,90*i,h) for i,h in enumerate(hs)]): print([hs[i] for i in p],r)
