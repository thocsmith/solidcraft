import sys,zlib,base64
for f in sys.argv[1:]: print("DATA", f, base64.b64encode(zlib.compress(open(f,'rb').read(),9)).decode())
