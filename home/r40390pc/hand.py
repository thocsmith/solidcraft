import json,math,sys
def sheet(n,body,pts): k=len(pts)-1; return [{"command":"sketch.create","params":{"name":n,"plane":{"origin":[0,8,0],"x_dir":[1,0,0],"y_dir":[0,0,1]}}},*[{"command":"sketch.line","params":{"points":pts[i:i+2]}} for i in range(k)],{"command":"sketch.finish","params":{}},{"command":"surface.extrude","params":{"sketch":n,"distance":6,"body_name":body,"curves":[f"l{i+1}" for i in range(k)]}}]
room=sheet("SR","R",[[-4,0],[20,0],[20,9.5],[2,9.5]])
trim=[{"command":"surface.trim","params":{"body":"S","with":"R","keep":[0,5,8],"keep_with":[0,5,0],"extend":True,"stitch":False}}]
f=64/7; n="left as it was" if len(sys.argv)>2 else "heads toward the other too, but is left short"
bowl=sheet("SR","R",[[-4,0],[0,-1],[4,0]])
def c(name,pts,r,want,keep=[0,5,0],swap=False):
    t=json.loads(json.dumps(trim)); p=t[0]["params"]; p["keep_with"]=keep
    if swap: p.update({"body":"R","with":"S","keep":keep,"keep_with":[0,5,8]})
    return {"name":name+(", other order" if swap else ""),"commands":sheet("SS","S",pts)+r+t,"want":want}
near=[[-6,2],[0,8],[8,4]]; far=[[-5,3],[0,8],[8,1]]; both=[[-6,2],[0,8],[5,2.5]]
json.dump({"cases":[x for w in (False,True) for x in (
 c("nearest end beside",near,room,{"areas":{"S":6*(6*2**.5+8*5**.5),"R":120},"warning":n},swap=w),
 c("further end beside, with one that meets the sheet",far,room,{"areas":{"S":6*(8*2**.5+math.hypot(f,8)),"R":6*(4+f)}},swap=w),
 c("both ends beside",both,bowl,{"refused":"never meets the body"},[0,5,-1],w))]},open(sys.argv[1],"w"),indent=1)
