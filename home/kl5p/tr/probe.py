# probe.py NAME=CLI...: two lists of flat sheets, each two of them alone, the list turned round, and the two designs as 0.75.0
# saved them: areas, corners and words by each CLI.
import sys,json,os,copy,tempfile,subprocess
R=os.path.dirname(os.path.abspath(__file__))+'/'; sys.dont_write_bytecode=True; sys.path.insert(0,R)
clis=[a.split('=') for a in sys.argv[1:]]; sys.argv=['x','a','b']
import fz
os.chdir(tempfile.mkdtemp(prefix='tr'))
def run(cli,c,tag,*a):
    f,o=tag+'.json',tag+'.obj'
    json.dump({'commands':c},open(f,'w'))
    p=subprocess.run([os.path.expanduser(cli),'run',f,'--results','--flat-faces','compact','--out',o,'--json-out',tag+'.out.json',*a],capture_output=True,text=True,timeout=900)
    try: r=json.load(open(tag+'.out.json'))
    except Exception: r={}
    q=r if isinstance(r,list) else r.get('results') or []
    q=[x.get('result',x) for x in q]
    said=[x[k] for x in q if isinstance(x,dict) for k in ('warning','warnings','errors') if x.get(k)]
    print('   rc',p.returncode,'| said',said,'| error',r.get('error') if isinstance(r,dict) else '','|',p.stderr.strip()[:900] if p.returncode or '--allow-errors' in a else '')
    if q and isinstance(q[-1],dict) and q[-1].get('bodies') and all(isinstance(b,dict) for b in q[-1]['bodies']): print('   ',{b['name']:round(b.get('area_mm2') or 0,3) for b in q[-1]['bodies']})
    if os.path.exists(o):
        vs=[]; d={}; n=''
        for l in open(o):
            t=l.split()
            if t and t[0]=='v': vs.append(tuple(round(float(x),3) for x in t[1:4]))
            elif t and t[0] in('o','g'): n=l.split(None,1)[1].strip()
            elif t and t[0]=='f': d.setdefault(n,set()).update(vs[int(x.split('/')[0])-1] for x in t[1:])
        for k,v in d.items(): print('     ',k,sorted(v))
M={"command":"inspect.measure","params":{}}
for s in (526,571):
    c=fz.gen(s)[0]; p=c[-2]['params']; at=dict(zip([p['body']]+p['with'],[p['keep']]+p['keep_with'])); names=list(at)
    lists=[names,names[::-1],names[1:]+names[:1]]+[[a,b] for i,a in enumerate(names) for b in names[i+1:]]+([[a,b,x] for i,a in enumerate(names) for j,b in enumerate(names) if j>i for x in names[j+1:]] if len(names)>3 else [])
    for l in lists:
        q=copy.deepcopy(c); q[-2]['params'].update(body=l[0],keep=at[l[0]],**{'with':l[1:],'keep_with':[at[x] for x in l[1:]]})
        print('=====',s,l)
        for k,cli in clis: print(' ',k); run(cli,q,f'{s}{k}{"".join(l)}')
    print('===== saved',s)
    for k,cli in clis:
        print(' ',k); run(cli,[{"command":"doc.open","params":{"path":R+f'fz{s}.sc'}},M],f'{s}{k}sv','--allow-errors')
