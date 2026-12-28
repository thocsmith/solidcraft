# random lists of flat sheets, 0.75.0 against cli-new; refusals, areas, warnings
import random,math,concurrent.futures as cf,sys
from go import *
def patch(k,name,o,x,y,size):
    return [{"command":"sketch.create","params":{"name":f"S{k}","plane":{"origin":o,"x_dir":x,"y_dir":y}}},{"command":"sketch.rectangle.two_point","params":{"p0":[0,0],"p1":size}},{"command":"sketch.finish","params":{}},{"command":"surface.patch","params":{"sketch":f"S{k}","body_name":name}}]
def gen(seed):
    r=random.Random(seed); c=[]; at=[]
    st=seed%3==0; ext=seed%4!=1
    base=r.random()<.7
    if base:
        c+=patch(0,"Base",[-30,-30,0],[1,0,0],[0,1,0],[60,60]); at.append(("Base",[r.uniform(-5,5),r.uniform(-5,5),0]))
    for i in range(r.choice([2,3,3]) if base else r.choice([3,4])):
        a=r.choice([0,90,90,0,45,r.uniform(0,360)])+r.choice([0,0,8]); lean=math.radians(r.choice([0,0,0,8,-10,20]))
        d=[math.cos(math.radians(a)),math.sin(math.radians(a))]; n=[-d[1],d[0]]
        off=r.choice([-20,-12,12,20]); s0=r.choice([-32,-22,-12]); L=r.choice([20,34,50]); z0=r.choice([-5,0,3]); h=r.choice([12,20])
        up=[n[0]*math.sin(lean),n[1]*math.sin(lean),math.cos(lean)]
        o=[d[0]*s0+n[0]*off+up[0]*z0,d[1]*s0+n[1]*off+up[1]*z0,up[2]*z0]
        c+=patch(i+1,f"W{i}",o,d+[0],up,[L,h])
        u,v=r.uniform(.3,.7)*L,r.uniform(.5,.8)*h
        at.append((f"W{i}",[o[0]+d[0]*u+up[0]*v,o[1]+d[1]*u+up[1]*v,o[2]+up[2]*v]))
    r.shuffle(at)
    return c+[{"command":"surface.trim","params":{"body":at[0][0],"keep":at[0][1],"with":[x[0] for x in at[1:]],"keep_with":[x[1] for x in at[1:]],"extend":ext,"stitch":st}},M],ext,st
def bodies(x):
    rc,r,e=x
    if rc: return ('REF',(r.get('error') or {}).get('error','')[:230] if isinstance(r,dict) else e[-230:])
    m=(r if isinstance(r,list) else r.get('results'))
    m=[q.get('result',q) for q in m]
    return ('OK',{b['name']:round(b.get('area_mm2') or 0,3) for b in m[-1]['bodies']},str(m[-2].get('warning') or m[-2].get('warnings') or ''))
def one(s):
    c,e,st=gen(s); a=bodies(run(OLD,c,f'z{s}o'))
    if a[0]=='REF': return s,e,st,a,None
    return s,e,st,a,bodies(run(NEW,c,f'z{s}n'))
if __name__=='__main__':
    n={}
    with cf.ThreadPoolExecutor(3) as p:
        for s,e,st,a,b in p.map(one,range(int(sys.argv[1]),int(sys.argv[2]))):
            if b is None: k='old refuses'
            elif b[0]=='REF': k='NEWLY REFUSED'
            elif a[1]==b[1]: k='same'
            else: k='diff with word' if b[2] else 'diff SILENT'
            n[k]=n.get(k,0)+1
            if k in('NEWLY REFUSED','diff SILENT','diff with word'): print(s,'ext',e,'stitch',st,k,'\n  old',a[1:],'\n  new',b[1:],flush=True)
    print(n)
