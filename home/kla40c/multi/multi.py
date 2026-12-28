# multi.py OLD NEW: the 22 lists with a sheet of several faces in every order against the hand values and 0.75.0,
# and h_far_y_-20 with and without Extend. Exits 1 where a list is refused, off its value or not the same in every order.
import json,re,subprocess,sys,os,itertools,tempfile
H=os.path.dirname(os.path.abspath(__file__)); D=tempfile.mkdtemp(); N=itertools.count()
C75=os.path.abspath(sys.argv[1])
def go(cli,f):
    try: r=subprocess.run([cli,"run",f,"--param-check","strict","--results"],capture_output=True,text=True,timeout=300,cwd=D)
    except subprocess.TimeoutExpired: return "TIMEOUT",""
    if r.returncode: return "ERR "+(re.findall(r"^error: (.*)$",r.stderr,re.M) or [r.stderr[-200:]])[-1][:250],""
    out=[]
    def find(v):
        if isinstance(v,dict):
            if "bodies" in v and "body_count" in v: out.append({b["name"]:round(b.get("area_mm2") or 0,4) for b in v["bodies"]})
            else: [find(x) for x in v.values()]
        elif isinstance(v,list): [find(x) for x in v]
    find(json.loads(r.stdout)); return (out[-1] if out else None)," | ".join(re.findall(r'"warning": "(.*?)"[,\n]',r.stdout))[:300]
def lst(cli,c,at,ext):
    p=dict(body=at[0][0],keep=at[0][1],**{"with":[a[0] for a in at[1:]]},keep_with=[a[1] for a in at[1:]],extend=ext,stitch=False)
    f=f"{D}/{next(N)}.json"; json.dump({"commands":c+[{"command":"surface.trim","params":p},{"command":"inspect.measure","params":{}}]},open(f,"w")); return go(cli,f)
new=os.path.abspath(sys.argv[2]); bad=0
for name,v in json.load(open(H+"/multi.json")).items():
    # by hand C also goes on to D (from x = 0) in the two "two faces" lists
    want=dict(v["want"]); 
    if name.startswith("two faces"): want["C"]=2*want["C"]
    old=lst(C75,v["commands"],v["trim"],v["extend"]); why=set(); r=None
    for o in itertools.permutations(v["trim"]):
        r=lst(new,v["commands"],list(o),v["extend"])
        if not isinstance(r[0],dict): why.add(str(r[0]))
        elif any(abs(r[0].get(k,-1)-a)>2e-5*a+1e-3 for k,a in want.items()): why.add(f"{r[0]} want {want}")
    bad+=bool(why); print("BAD" if why else "ok ",name,r,"| 0.75.0",old,*sorted(why),flush=True)
for e in ("True","False"):
    f=H+f"/h_far_y_-20_ex_{e}.json"; print("h_far_y_-20 Extend",e,"| new",go(new,f),"| 0.75.0",go(C75,f),flush=True)
print(bad,"of 22 bad"); sys.exit(bad>0)
