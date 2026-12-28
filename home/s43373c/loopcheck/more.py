# Picks of several faces, curves partly off them, small features on large bodies, open arcs: what the CLI in $CLI makes of each.
import json,math,subprocess,os,sys,concurrent.futures as cf
CLI=os.environ['CLI']; OUT=os.environ.get('OUT','out'); os.makedirs(OUT,exist_ok=True)
C=lambda c,**p:{"command":c,"params":p}
def cyl(r,h,base,**k): return C("solid.cylinder",radius=r,height=h,base=base,**k)
def box(c,l,w,h,**k): return C("solid.box",corner=c,length=l,width=w,height=h,**k)
def loop(R,mid,half,z,a,n=72):
    P=[[R*math.cos(math.radians(mid+half*math.cos(2*math.pi*i/n))),R*math.sin(math.radians(mid+half*math.cos(2*math.pi*i/n))),z+a*math.sin(2*math.pi*i/n)] for i in range(n)]
    return P+[P[0]]
def ring(R,z,n=72): P=[[R*math.cos(2*math.pi*i/n),R*math.sin(2*math.pi*i/n),z] for i in range(n)]; return P+[P[0]]
def on(d,z=30,R=20): u=math.radians(d); return [R*math.cos(u),R*math.sin(u),z]
def sk(pts,cmd="sketch.spline3d"): return [C("sketch.create",plane="XY",name="W"),C("sketch.options",sketch_3d=True),C(cmd,points=pts),C("sketch.finish")]
def S(*f,**k): return [C("solid.split_face",faces=list(f),body="B",sketch="W",**k)]
c=[cyl(20,60,[0,0,0],body_name="B")]; half=[C("solid.split_face",faces=[[-20,0,10]],body="B",plane="YZ")]
boss=[box([-30,-30,-10],60,60,10,body_name="B"),cyl(8,10,[0,0,0],operation="join",targets=["B"])]
pocket=[box([-30,-30,-20],60,60,20,body_name="B"),cyl(8,10,[0,0,-10],operation="cut",targets=["B"])]
sqb=[box([-30,-30,-10],60,60,10,body_name="B"),box([-10,-10,0],20,20,10,operation="join",targets=["B"])]
tube=[cyl(40,60,[0,0,0],body_name="B"),cyl(20,60,[0,0,0],operation="cut",targets=["B"])]
sq=lambda z,a=10:[[-a,-a,z],[a,-a,z],[a,a,z],[-a,a,z],[-a,-a,z]]
def pin(L,h=100): return [box([-L/2,-L/2,-10],L,L,10,body_name="B"),cyl(5,20,[0,0,0],operation="join",targets=["B"])]+sk(loop(5,180,h,10,4))+S([-5,0,18])
arc=lambda a,f=lambda s:30:[on(-a/2+a*i/60,f(i/60)) for i in range(61)]
# name: (commands, what is expected: right = as the release, silent; warn = as the release, or refused where 'no', of a wrong cut)
J={
 "boss":(boss+sk(ring(8,0))+S([25,25,0],[25,25,-10]),"warn"),
 "bossfront":(boss+sk(ring(8,0))+S([25,25,0]),"any"),
 "bosswall":(boss+sk(ring(8,0))+S([25,25,0],[25,25,-10],[8,0,5]),"right"),
 "bossdir":(boss+sk(ring(8,0))+S([25,25,0],[25,25,-10],direction=[0,0,1]),"right"),
 "pocket":(pocket+sk(ring(8,0))+S([25,25,0],[25,25,-20]),"warn"),
 "sqboss":(sqb+sk(sq(0),"sketch.line3d")+S([25,25,0],[25,25,-10]),"right"),
 "sqtop":(sqb+sk(sq(10),"sketch.line3d")+S([0,0,10],[25,25,-10]),"right"),
 "plate1":(sqb[:1]+sk(sq(0,20),"sketch.line3d")+S([25,25,0]),"right"),
 "plate2":(sqb[:1]+sk(sq(0,20),"sketch.line3d")+S([25,25,0],[25,25,-10]),"any"),
 "rim3":(c+sk(ring(20,60))+S([-20,0,10],[0,0,60],[0,0,0]),"any"),
 "loopcap":(c+sk(loop(20,180,80,30,12))+S([-20,0,10],[0,0,60]),"right"),
 "half1_80":(c+half+sk(loop(20,180,80,30,12))+S([-20,0,10]),"right"),
 "half2_80":(c+half+sk(loop(20,180,80,30,12))+S([-20,0,10],[20,0,10]),"any"),
 "half1_100":(c+half+sk(loop(20,180,100,30,12))+S([-20,0,10]),"any"),
 "half2_100":(c+half+sk(loop(20,180,100,30,12))+S([-20,0,10],[20,0,10]),"no"),
 "tubering":(tube+sk(ring(40,30,144))+S([40,0,10],[20,0,10]),"any"),
 "tubeloop":(tube+sk(loop(40,180,60,30,12,96))+S([-40,0,10],[-20,0,10]),"any"),
 "tubewide":(tube+sk(loop(40,180,100,30,12,144))+S([-40,0,10],[-20,0,10]),"no"),
 "top60":(c+sk(loop(20,180,60,55,12))+S([-20,0,10]),"any"),
 "top100":(c+sk(loop(20,180,100,55,12))+S([-20,0,10]),"no"),
 "bottom100":(c+sk(loop(20,0,100,5,12))+S([20,0,40]),"no"),
 "topcap100":(c+sk(loop(20,180,100,55,12))+S([-20,0,10],[0,0,60]),"no"),
 "pin60":(pin(60),"no"),"pin300":(pin(300),"no"),"pin2000":(pin(2000),"no"),"pinok2000":(pin(2000,70),"right"),
 "arc120":(c+sk(arc(120))+S([20,0,50]),"right"),"arc184":(c+sk(arc(184))+S([20,0,50]),"right"),
 "arc200":(c+sk(arc(200))+S([20,0,50]),"any"),"rise220":(c+sk(arc(220,lambda s:10+40*s))+S([20,0,58]),"any"),
 "flat80":([cyl(500,20,[0,0,0],body_name="B")]+sk(loop(500,180,80,10,6,160))+S([-500,0,18]),"any"),
}
def go(k):
    cmds=J[k][0]+[C("model.faces",body="B")]; fn=f"{OUT}/m_{k}.json"; json.dump({"commands":cmds},open(fn,"w"))
    p=subprocess.run([CLI,"run",fn,"--param-check","strict","--results"],capture_output=True,text=True,timeout=300); open(fn+".out","w").write(p.stdout+p.stderr)
    try: d=json.JSONDecoder().raw_decode(p.stdout[p.stdout.find("["):])[0]; a=sorted(round(f["area"],2) for f in [x for x in d if isinstance(x,dict) and isinstance(x.get("faces"),list) and x["faces"] and "area" in x["faces"][0]][-1]["faces"])
    except Exception: a=None
    said="the cut also runs where the curve is not" in p.stdout+p.stderr
    return k,a,said,(p.stdout+p.stderr)[-250:] if a is None else ""
if __name__=="__main__":
    with cf.ThreadPoolExecutor(4) as ex:
        for k,a,said,e in ex.map(go,J): print(json.dumps([k,a,said,e]),flush=True)
