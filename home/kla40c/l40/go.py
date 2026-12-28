import json,subprocess,sys,os
OLD,NEW=(os.path.abspath(p) for p in sys.argv[1:3])
def run(cli,cmds,tag,*a):
    f=f'{tag}.json'; json.dump({'commands':cmds},open(f,'w'))
    p=subprocess.run([cli,'run',f,'--param-check','strict','--results','--json-out',f'{tag}.out.json',*a],capture_output=True,text=True,timeout=300)
    try: r=json.load(open(f'{tag}.out.json'))
    except Exception: r={}
    return p.returncode,r,p.stderr
def show(t,x):
    rc,r,e=x; print('--',t,'rc',rc)
    for q in (r if isinstance(r,list) else r.get('results') or []):
        q=q.get('result',q) if isinstance(q,dict) else q
        if isinstance(q,dict):
            if 'bodies' in q and q['bodies'] and isinstance(q['bodies'][0],dict): print('  ',[(b.get('name'),round(b.get('area_mm2',0),3)) for b in q['bodies']])
            for k in('warning','warnings'): 
                if q.get(k): print('   ',k,q[k])
    if isinstance(r,dict) and r.get('error'): print('  ERR',r['error'])
    print('  stderr:',e.strip()[:900])
M={"command":"inspect.measure","params":{}}
