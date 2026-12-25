import json,subprocess,os,sys
C=sys.argv[1]
def go(name,plate,cuts,walls,**kw):
    b=lambda c,op:("solid.box",dict(corner=c[0],length=c[1][0],width=c[1][1],height=c[1][2],operation=op,targets=["Part"]))
    c=[("solid.box",dict(corner=[0,0,0],length=plate[0],width=plate[1],height=4,body_name="Part"))]+[b(x,"cut") for x in cuts]+[b(x,"join") for x in walls]
    c+=[("surface.midsurface",dict(body="Part",body_name="Mid",max_thickness=5,**kw)),("model.faces",dict(body="Mid")),("inspect.measure",{})]
    json.dump(dict(commands=[dict(command=a,params=p) for a,p in c]),open("x.json","w"))
    p=subprocess.run([C,"run","x.json","--results","--quiet"],capture_output=True,text=True)
    if p.returncode: print(name,p.stderr[-500:]);return
    r=json.loads(p.stdout)
    [print(l) for l in p.stderr.splitlines() if "DBG" in l]; print("==",name,r[-3].get("warning"))
    for f in r[-2]["faces"]: print("  ",round(f["area"],3),[round(x,3) for x in f["centroid"]],f.get("plane_normal"))
