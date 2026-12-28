# lists.py OLD NEW MAIN BASE SEWN: OLD is 0.75.0, MAIN main, BASE the branch this one is built on (#38104), SEWN this one with the
# stitch of #40523.
# (1) random stitched and unstitched lists of flat sheets: what OLD builds and NEW refuses is red, unless SEWN builds it with OLD's
#     total area: then it waits for that stitch, and is counted apart.
# (2) the same lists, 324 more, and trims of two, saved by OLD and opened by MAIN, BASE and NEW. The rule is that NEW opens a saved
#     design as BASE does: any difference is red. Where MAIN and BASE open it otherwise than it was saved is counted, not red.
import sys,os,json,tempfile,collections,copy,concurrent.futures as cf
R=os.path.dirname(os.path.abspath(__file__))+'/'; sys.dont_write_bytecode=True; sys.path.insert(0,R)
import fz,go
from go import OLD,NEW,M
MAIN,BASE,SEWN=(os.path.abspath(os.path.expanduser(p)) for p in sys.argv[3:6])
few=int(os.environ.get('FEW','0')); os.chdir(tempfile.mkdtemp(prefix='l37040'))
seeds=[210]+[s for s in range(240,2400) if s%3==0]+[s for s in range(240,900) if s%3]
def said(x):
    r=x[1]; r=r if isinstance(r,list) else r.get('results') or []
    q=r[0] if r else {}; q=q.get('result',q); return json.dumps({k:v for k,v in q.items() if 'warn' in k or 'fail' in k or 'error' in k or 'note' in k},sort_keys=True)
def opened(cli,f,tag):
    x=go.run(cli,[{"command":"doc.open","params":{"path":f}},M],tag); b=fz.bodies(x)
    w=json.dumps(x[1])+x[2]; return b[0],b[1],'came out differently' in w,'no longer builds' in w,said(x)
def close(a,b): return isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys() and all(abs(a[k]-b[k])<=1e-5*max(1,a[k]) for k in a)
def as_saved(o,old): return o[0]=='OK' and not o[2] and not o[3] and close(o[1],old[1])
def alike(a,b): return a[0]==b[0] and a[2:4]==b[2:4] and (close(a[1],b[1]) or a[1]==b[1])
def one(job):
    kind,key,c=job; tag=f'{kind}{key}'; f=os.path.abspath(tag+'.sc')
    a=go.run(OLD,c,tag+'o','--save',f)
    if a[0]: return tag,'0.75.0 refuses',None,None
    old=fz.bodies(a); r='same'; d=None
    if kind=='fz':
        new=fz.bodies(go.run(NEW,c,tag+'n'))
        if new[0]=='REF':
            s=fz.bodies(go.run(SEWN,c,tag+'w')); sums=[sum(x[1].values()) for x in (old,s)] if s[0]=='OK' else None
            r='waits for the stitch' if sums and abs(sums[0]-sums[1])<=1e-5*sums[0] else 'NEWLY REFUSED'; d=(old[1:],new[1:],s[1:])
        elif new[1]!=old[1]: r='differs, with a word' if new[2] else 'differs silently'; d=(old[1:],new[1:])
    m,b,n=(opened(cli,f,tag+t) for t,cli in (('m',MAIN),('b',BASE),('s',NEW)))
    how=('main opens it as saved' if as_saved(m,old) else 'main itself opens it otherwise')+(', #38104 as main' if alike(m,b) else ', #38104 NOT as main')+(', this as #38104' if alike(b,n) else ', THIS NOT AS #38104')
    if alike(b,n) and b[4]!=n[4]: how+=' (other words)'
    return tag,r,d,(how,old[1],m,b,n)
jobs=[('fz',s,fz.gen(s)[0]) for s in seeds]
jobs+=[('c',i,c['commands']+[M]) for i,c in enumerate(json.load(open(R+'cases.json'))['cases'])]
def two(s):
    c=copy.deepcopy(fz.gen(s)[0]); p=c[-2]['params']; p['with']=p['with'][:1]; p['keep_with']=p['keep_with'][:1]; return c
jobs+=[('two',s,two(s)) for s in seeds[:500]]
if few: jobs=jobs[::few]
n=collections.Counter(); h=collections.defaultdict(list); shown=collections.Counter()
with cf.ThreadPoolExecutor(3) as p:
    for tag,r,d,s in p.map(one,jobs):
        n[r]+=1
        if d and r in('NEWLY REFUSED','waits for the stitch'): print(tag,r,d,flush=True)
        if s:
            h[s[0]].append(tag); shown[s[0]]+=1
            red='THIS NOT' in s[0]
            if red or s[0]!='main opens it as saved, #38104 as main, this as #38104' and shown[s[0]]<=12:
                print(tag,s[0],'\n  saved',s[1],*(f'\n  {k} {str(v)[:900]}' for k,v in zip(('main','#38104','this'),s[2:])),flush=True)
print('new lists:',dict(n)); print('saved lists:')
for k,v in h.items(): print(' ',len(v),k,v[:40])
red=[t for k,v in h.items() if 'THIS NOT' in k for t in v]
sys.exit(bool(n['NEWLY REFUSED'] or red or not n['same'] or not h))
