"""all.py BUNDLE: every list with the CLI just built, against the areas in the bundle."""
import json,sys,os,re,subprocess,tempfile
from concurrent.futures import ThreadPoolExecutor
B=json.load(open(sys.argv[1])); C=os.environ['CARGO_TARGET_DIR']+'/debug/solidcraft-cli'; D=tempfile.mkdtemp()
def one(a):
    i,(n,b)=a; f='%s/%d.json'%(D,i); json.dump({"commands":b['commands']},open(f,'w'))
    try: r=subprocess.run([C,'run',f,'--param-check','strict','--results'],capture_output=True,text=True,timeout=300,cwd=D)
    except subprocess.TimeoutExpired: return n,'TIMEOUT'
    os.remove(f); t=r.stdout+r.stderr; A=[float(x) for x in re.findall(r'"area_mm2": ([\d.]+)',t)] if r.returncode==0 else None; w='"warning": "' in t; e=(re.findall(r'^error: (.*)$',t,re.M) or [''])[-1]; b0=b['areas']
    if b0 is None: return n,'same' if A is None else 'VALUE %s'%[round(x,2) for x in A]
    if A is None: return n,'REFUSED '+e[:200]
    if len(A)!=len(b0) or any(abs(x-y)>max(1e-3,1e-6*y) for x,y in zip(A,b0)): return n,'DIFF %s was %s warn %s was %s'%([round(x,2) for x in A],[round(x,2) for x in b0],w,b['warn'])
    return n,'same' if w==b['warn'] else 'WARN %s was %s %s'%(w,b['warn'],re.findall(r'"warning": "(.*?)"',t)[:1])
with ThreadPoolExecutor(6) as e: R=list(e.map(one,enumerate(B.items())))
bad=[(n,s) for n,s in R if s!='same']
for x in bad: print(*x)
print(len(R),'lists,',len(bad),'not the same')
