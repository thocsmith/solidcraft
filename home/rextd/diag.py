import json,subprocess,sys
for q in json.load(open(sys.argv[2])):
    p=subprocess.run([sys.argv[1],"run","-","--results"],input=json.dumps({"commands":q["commands"]}),capture_output=True,text=True)
    print("==",q["name"],p.returncode,flush=True)
    for l in p.stderr.splitlines(): print("  ",l[:700],flush=True)
