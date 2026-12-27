"""Plates with 64 and 16 pads: how long each choice at the steps takes beside `apart`, with the areas worked out by hand."""
import json, subprocess, sys, time
bad=0
def run(cmds):
    json.dump({"commands":cmds},open("pads-now.json","w")); t=time.time()
    r=subprocess.run([sys.argv[1],"run","pads-now.json"],capture_output=True,text=True); return time.time()-t,r
# Pads of 20 x 20 x 1: each one's sheet lies 0.5 higher, with 80 round it. 250 x 250 with 64 of them and the limit given; 130 x 130
# with 16 and the limit suggested, where `apart` leaves them to a decision.
for file,plate,n,rounds in ((sys.argv[2],62500,64,2),(sys.argv[3],16900,16,3)):
    base=json.load(open(file))["commands"]; best={}
    want={"apart":(plate+n*400,n+1) if n==64 else None,"connected":(plate+n*40,1+5*n),"one_level":(plate,1)}
    bare=min(run(base[:-1])[0] for _ in range(2)); print(f"{n} pads: the plate alone {bare:.1f} s")
    for _ in range(rounds):
        for steps,w in want.items():
            t,r=run(base[:-1]+[dict(command="surface.midsurface",params=dict(base[-1]["params"],steps=steps))])
            best[steps]=min(t,best.get(steps,1e9)); got=None
            try: b=[x for x in json.JSONDecoder().raw_decode(r.stdout[r.stdout.index("{"):])[0]["bodies"] if x["name"]!="Part"]; got=(sum(x["area_mm2"] for x in b),sum(x["faces"] for x in b))
            except Exception: print("  no result:",(r.stdout+r.stderr)[-300:])
            ok=w is None or (got is not None and abs(got[0]-w[0])<0.1 and got[1]==w[1]); bad|=not ok
            print(f"{n} pads, {steps}: {t:.1f} s, {got}{'' if ok else ' WRONG, not '+str(w)}",flush=True)
    for s in ("connected","one_level"): print(f"{n} pads: {s} takes {(best[s]-bare)/(best['apart']-bare):.2f} times apart")
sys.exit(bad)
