"""prof.py CLI N K [perf]: the plate of many.py, its rounds taken off by the rule, with the time spans and the asks."""
import json,os,re,subprocess,sys,time
src=open(os.path.expanduser("~/many.py")).read().split("for n,k in")[0]; av=sys.argv[:]; sys.argv=[av[0],av[1]]; exec(src)
n,k=int(av[2]),int(av[3]); c,_,_=part(n,k); base=f"/tmp/p{n}_{k}"
if not os.path.exists(base+".sc"):
    json.dump({"commands":c},open(base+".json","w")); subprocess.run([cli,"run",base+".json","--save",base+".sc","--quiet"],check=True)
json.dump({"commands":[cmd("face.delete",body="P",rounds_up_to=1),cmd("inspect.measure",bodies=["P"])]},open("/tmp/d.json","w"))
run=[cli,"run","/tmp/d.json","--in",base+".sc","--param-check","strict","--results","--timings"]
if len(av)>4: run=["sudo","perf","record","-F","49","--call-graph","dwarf,24000","-m","2048","-o","/tmp/perf.data"]+run
else: run+=["--profile"]
t=time.time(); r=subprocess.run(run,capture_output=True,text=True); print(f"== {n} posts {k} stuck: {time.time()-t:.1f} s, exit {r.returncode}")
print("\n".join(l[:260] for l in r.stderr.splitlines() if len(av)<5 or l.startswith("ASK"))); print("\n".join(l[:600] for l in r.stdout.splitlines() if re.search(r'"ms"|volume|note|warn|round',l)))
