# Runs loops.py on the CLI in $CLI and compares each loop with release.txt, the 0.76.0 release's answers.
# A loop the release cut along itself (cut edges within 1 mm of it) must come out the same, with no refusal and no warning;
# one it cut elsewhere must be refused, or come out the same with a warning.
import json,os,re,subprocess,sys
here=os.path.dirname(os.path.abspath(__file__)); os.chdir(here)
new={l.split()[0]:l for l in subprocess.run([sys.executable,'loops.py'],capture_output=True,text=True).stdout.splitlines() if l.strip()}
bad=[];n={}
def areas(l): return sorted(json.loads(l[l.rindex('['):])) if ' pieces ' in l else None
for l in open('release.txt'):
    k=l.split()[0]; m=new.get(k,'MISSING'); out=open(f'out/{k}.json.out').read() if os.path.exists(f'out/{k}.json.out') else ''
    said='the cut also runs where the curve is not' in out; refused=said and 'Split the faces along a plane' in out and ' pieces ' not in m
    old=areas(l); now=areas(m); same=old is not None and now is not None and len(old)==len(now) and all(abs(a-b)<=2e-2+1e-6*a for a,b in zip(old,now))
    if old is None: kind='release refused' if now is None and m!='MISSING' else 'BAD built where the release refused, or missing'
    elif float(re.search(r'off (\S+)',l).group(1))<1: kind='right, same' if same and not said else 'BAD right one changed'
    else: kind='wrong, refused' if refused else 'wrong, same with a warning' if same and said else 'BAD wrong one silent or changed'
    n[kind]=n.get(kind,0)+1
    if kind.startswith('BAD'): bad.append(k); print(kind,'|',l.strip()[:170],'|',m[:170],'| said' if said else '')
print(n); sys.exit(bool(bad) or len(new)<100)
