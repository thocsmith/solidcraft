# lists.py OLD NEW: OLD is 0.75.0. (1) random stitched and unstitched lists of flat sheets (rv9/fz.py): newly refused, a raw kernel
# status, silent differences. (2) the same lists, trims of the first two of 500 of them and rv7's 324, saved by 0.75.0 and opened: nothing may come out differently or
# stop building, but for what main itself changed since: printed only. Exit 1 on a miss of (1) refused/raw.
import sys,os,json,tempfile,collections,concurrent.futures as cf
R=os.path.dirname(os.path.abspath(__file__))+'/'; sys.dont_write_bytecode=True; sys.path.insert(0,R)
import fz,go
from go import OLD,NEW,M
OUT=R; os.chdir(tempfile.mkdtemp(prefix='l37040'))
seeds=[210]+[s for s in range(240,2400) if s%3==0]+[s for s in range(240,900) if s%3]
def words(x): return json.dumps(x[1])+x[2]
def one(job):
    kind,key,c=job; f=os.path.abspath(f'{kind}{key}.sc'); tag=f'{kind}{key}'
    a=go.run(OLD,c,tag+'o','--save',f)
    if a[0]: return tag,'old refuses',None,None
    old=fz.bodies(a); new=fz.bodies(go.run(NEW,c,tag+'n')) if kind=='fz' else None
    o=go.run(NEW,[{"command":"doc.open","params":{"path":f}},M],tag+'s'); w=words(o); sv=fz.bodies(o)
    bad=o[0]!=0 or 'came out differently' in w or 'no longer builds' in w or sv[0]=='REF'
    if not bad:
        same=sv[1].keys()==old[1].keys() and all(abs(sv[1][k]-old[1][k])<=1e-5*max(1,old[1][k]) for k in old[1])
        bad=not same
    r='same'
    if new and new[0]=='REF': r='RAW STATUS' if 'SMLib failed' in new[1] else 'NEWLY REFUSED'
    elif new and new[1]!=old[1]: r='differs, with a word' if new[2] else 'differs SILENTLY'
    return tag,r,(old[1:],new and new[1:]) if r!='same' else None,(w[-700:] if bad else None)
jobs=[('fz',s,fz.gen(s)[0]) for s in seeds]
jobs+=[('c',i,c['commands']+[M]) for i,c in enumerate(json.load(open(R+'cases.json'))['cases'])]
import copy
def two(s):
    c=copy.deepcopy(fz.gen(s)[0]); p=c[-2]['params']; p['with']=p['with'][:1]; p['keep_with']=p['keep_with'][:1]; return c
jobs+=[('two',s,two(s)) for s in seeds[:500]]
n=collections.Counter(); saved=[]; out=open(OUT+'lists.txt','w')
with cf.ThreadPoolExecutor(3) as p:
    for tag,r,d,s in p.map(one,jobs):
        n[r]+=1
        if d: print(tag,r,d,file=out,flush=True)
        if s: saved.append(tag); print(tag,'SAVED LIST NOT AS IT WAS',s,file=out,flush=True)
        if r in('RAW STATUS','NEWLY REFUSED'): print(tag,r,d[1])
print(dict(n)); pairs=[s for s in saved if s.startswith('two')]; saved=[s for s in saved if s not in pairs]
print('saved lists that did not stay:',len(saved),saved[:60]); print('saved trims of two that did not stay (from #38104, not counted):',len(pairs),pairs[:60])
print(open(OUT+'lists.txt').read()[:400000])
sys.exit(bool(n['RAW STATUS'] or n['NEWLY REFUSED'] or not n['same']))
