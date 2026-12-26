"""Old and new CLI on the same parts, one after the other: rounds that cannot come off (9 posts, k arms): are the volume, the note and
every warning the same, to the letter; and the time where all come off, three turns each. stuck.py OLD NEW"""
import json, math, os, random, re, subprocess, sys, tempfile
OLD,NEW=sys.argv[1:3]; bad=0
def cmd(c,**p): return {"command":c,"params":p}
def part(n,k,s=1.0,order=None):
    m=math.isqrt(n); W=40*m; at=[(20+40*i,20+40*j) for i in range(m) for j in range(m)]; z=lambda v:[s*x for x in v]
    c=[cmd("solid.box",corner=[0,0,0],length=W*s,width=W*s,height=10*s,operation="new",body_name="P")]
    c+=[cmd("solid.cylinder",base=z([x,y,10]),radius=6*s,height=24*s,operation="join") for x,y in at]
    arms=at[:k]
    if order: random.Random(order).shuffle(arms)
    c+=[cmd("solid.cylinder",base=z([x,y,22]),axis=[1,0,0],radius=3.6*s,height=16*s,operation="join") for x,y in arms]
    c+=[cmd("solid.fillet",body="P",edges=[z([x,y+6,10]) for x,y in at],radius=s)]
    if k: c+=[cmd("solid.fillet",body="P",edges=[z([x+6,y,25.6]) for x,y in arms],radius=.5*s)]
    return c+[cmd("face.delete",body="P",rounds_up_to=s)]
def run(cli,c):
    f=tempfile.mktemp(suffix=".json"); json.dump({"commands":c+[cmd("inspect.measure",bodies=["P"])]},open(f,"w"))
    r=subprocess.run([cli,"run",f,"--param-check","strict","--results"],capture_output=True,text=True); os.remove(f)
    ms=re.findall(r'"ms": ([\d.]+)',r.stdout)
    said=re.findall(r'"(?:note|warning|volume_mm3|area_mm2|message)": *("[^"]*"|[\d.]+)',r.stdout)+re.findall(r'"warnings": *\[[^\]]*\]',r.stdout)
    return r.returncode,said,r.stderr.strip(),(float(ms[-1])/1000 if ms else -1)
for name,a in (("1 stuck",(9,1)),("3 stuck",(9,3)),("3 stuck, arms made in another order",(9,3,1.0,7)),("1 stuck, 10 times larger",(9,1,10.0)),("only stuck ones",(1,1))):
    o,n=run(OLD,part(*a)),run(NEW,part(*a)); same=o[:3]==n[:3]; bad+=not same
    print(f"{name}: {'the same to the letter' if same else 'DIFFERENT'}, step old {o[3]:.2f} s, new {n[3]:.2f} s",flush=True)
    print("   new:",json.dumps(n[:3])[:1500],flush=True)
    if not same: print("   old:",json.dumps(o[:3])[:1500],flush=True)
for n in (36,144,400):
    t={OLD:[],NEW:[]}
    for i in range(3):
        for cli in ((OLD,NEW) if i%2 else (NEW,OLD)): t[cli].append(run(cli,part(n,0))[3])
    print(f"{n} posts, all come off: old {sorted(t[OLD])}, new {sorted(t[NEW])} s",flush=True)
sys.exit(bad>0)
