import io, zipfile, urllib.request, sys
URL=sys.argv[1]
def req(h):
    r=urllib.request.Request(URL,headers=h); return urllib.request.urlopen(r)
class R(io.RawIOBase):
    def __init__(s):
        s.pos=0; s.size=int(req({'Range':'bytes=0-0'}).headers['Content-Range'].split('/')[1])
    def seekable(s): return True
    def readable(s): return True
    def tell(s): return s.pos
    def seek(s,o,w=0):
        s.pos={0:o,1:s.pos+o,2:s.size+o}[w]; return s.pos
    def read(s,n=-1):
        if n<0: n=s.size-s.pos
        n=min(n,s.size-s.pos)
        if n<=0: return b''
        d=req({'Range':f'bytes={s.pos}-{s.pos+n-1}'}).read(); s.pos+=len(d); return d
    def readinto(s,b):
        d=s.read(len(b)); b[:len(d)]=d; return len(d)
z=zipfile.ZipFile(io.BufferedReader(R(),buffer_size=1<<16))
for n in z.namelist():
    if n.startswith('assets/clippack/'):
        print('==',n,z.getinfo(n).file_size)
        if z.getinfo(n).file_size<4000: print(z.read(n).decode()[:3000] if not n.endswith('files.list') else z.read(n).decode()[:300])
    if n=='AndroidManifest.xml': pass
