# What the look at the cut costs on a large imported body: a plate with N x N round posts, written as STEP and read back,
# one post's wall split along a 3D loop of 70 degrees to each side, without a direction (the cut is looked at) and with the
# direction the first split takes by itself (it isn't). The whole run's time each way, less that of the import alone.
# The 0.76.0 release, which has no look, takes 1.54 times as long to find the direction itself as with it given (N = 25).
import json,math,os,subprocess,sys,time
from more import C,cyl,box,sk,loop
N=int(os.environ.get('N','25')); CLI=os.environ['CLI']; os.makedirs('out',exist_ok=True); f=os.path.abspath('out/plate.step')
def run(name,cmds):
    fn=f'out/{name}.json'; json.dump({'commands':cmds},open(fn,'w')); t=time.time()
    p=subprocess.run([CLI,'run',fn,'--param-check','strict','--results'],capture_output=True,text=True,timeout=1500)
    if p.returncode: print(name,'FAILED',(p.stdout+p.stderr)[-500:]); sys.exit(1)
    return time.time()-t
w=20*N
print('made in',round(run('plate',[box([-10,-10,-10],w,w,10,body_name='B'),cyl(5,20,[0,0,0],operation='join',targets=['B'],name='Post'),
  C('solid.pattern.rectangular',features=['Post'],dir1=[1,0,0],count1=N,spacing1=20,dir2=[0,1,0],count2=N,spacing2=20),
  C('file.export_step',path=f)]),1),'s, STEP',os.path.getsize(f)//1000,'kB')
load=[C('file.insert_step',path=f)]
split=lambda **k: load+sk(loop(5,180,70,10,4))+[C('solid.split_face',faces=[[-5,0,18]],sketch='W',**k)]*1
T={}
for i in range(5):
    for name,cmds in [('import',load),('looked',split()),('direction',split(direction=[-1,0,0]))]: T.setdefault(name,[]).append(run(name,cmds))
m={k:min(v) for k,v in T.items()}; own=m['direction']-m['import']; look=m['looked']-m['import']-1.54*own
print({k:[round(x,2) for x in v] for k,v in T.items()}); print(f'split {1.54*own:.2f} s, the look at it {look:.2f} s ({100*look/(1.54*own):.0f} % of it)')
sys.exit(look>0.1*1.54*own)
