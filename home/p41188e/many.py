"""How long the last step takes on a plate with n posts, each with a round at its foot, and k arms whose round cannot come off:
listed (the n faces named) and by the rule. many.py CLI [listed|rule|both]"""
import json, math, os, re, subprocess, sys, tempfile, time
cli,which=sys.argv[1],(sys.argv[2:] or ["both"])[0]
def cmd(c,**p): return {"command":c,"params":p}
def part(n,k):
    m=math.isqrt(n); assert m*m==n; W=40*m
    c=[cmd("solid.box",corner=[0,0,0],length=W,width=W,height=10,operation="new",body_name="P")]
    at=[(20+40*i,20+40*j) for i in range(m) for j in range(m)]
    c+=[cmd("solid.cylinder",base=[x,y,10],radius=6,height=24,operation="join") for x,y in at]
    c+=[cmd("solid.cylinder",base=[x,y,22],axis=[1,0,0],radius=3.6,height=16,operation="join") for x,y in at[:k]]
    c+=[cmd("solid.fillet",body="P",edges=[[x,y+6,10] for x,y in at],radius=1)]
    if k: c+=[cmd("solid.fillet",body="P",edges=[[x+6,y,25.6] for x,y in at[:k]],radius=0.5)]
    q=1-math.sqrt(.5)
    return c,[[x,y+6+q,10+q] for x,y in at],W*W*10+n*math.pi*36*24
def run(c):
    f=tempfile.mktemp(suffix=".json"); json.dump({"commands":c},open(f,"w")); t=time.time()
    r=subprocess.run([cli,"run",f,"--param-check","strict","--results"],capture_output=True,text=True); os.remove(f); return r,time.time()-t
for n,k in ((36,0),(144,0),(400,0),(144,1),(144,5),(144,20)):
    c,faces,want=part(n,k); r,t0=run(c)
    if r.returncode: print(n,k,"not built:",r.stderr.strip()[-200:]); continue
    for how in ("listed","rule"):
        if which not in ("both",how) : continue
        d=cmd("face.delete",body="P",**({"faces":faces} if how=="listed" else {"rounds_up_to":1}))
        r,t=run(c+[d,cmd("inspect.measure",bodies=["P"])]); ms=re.findall(r'"ms": ([\d.]+)',r.stdout); v=re.findall(r'"volume_mm3": ([\d.]+)',r.stdout)
        note=re.findall(r'"note": "([^"]*)"',r.stdout)
        print(f"{n} posts, {k} that stay, {how}: step {float(ms[-1])/1000 if ms else -1:.2f} s, whole run {t:.1f} s (without it {t0:.1f}); volume {v[-1:]} {'want %.4f'%want if not k else ''} {note[-1:]} {r.stderr.strip()[-160:]}",flush=True)
