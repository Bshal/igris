# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Real and fake updates, from a pretend GitHub on this PC, signed with a throwaway key. Usage: update.py igris.exe [group...]"""
import browser as B, ctypes as C, ctypes.wintypes as W, http.server, os, re, shutil, subprocess, sys, tempfile, threading, time
from edge import dialog, press
check=B.check; ROOT=os.path.dirname(os.path.dirname(os.path.abspath(__file__))); T=tempfile.mkdtemp(prefix='igrisu'); NEW='9.9.9'
KEY=T+'/t.key'; PUB=T+'/t.pub'
def sign(*a): subprocess.run(['powershell','-NoProfile','-ExecutionPolicy','Bypass','-File',ROOT+'/sign.ps1',*a,'-Key',KEY,'-Pub',PUB],check=True,capture_output=True)
def signed(data,v): open(T+'/x','wb').write(data); sign('-Exe',T+'/x','-Version',v); return open(T+'/x','rb').read()
class G(http.server.BaseHTTPRequestHandler):
    files={}; seen=[]
    def do_GET(s):
        G.seen.append((s.path,dict(s.headers))); b=G.files.get(s.path); to=isinstance(b,str); s.send_response(302 if to else 200 if b is not None else 404); to and s.send_header('Location',b); b=b'' if to else b; s.send_header('Content-Length',str(len(b or b''))); s.end_headers(); s.wfile.write(b or b'')
    def log_message(s,*a): pass
srv=http.server.ThreadingHTTPServer(('127.0.0.1',0),G); threading.Thread(target=srv.serve_forever,daemon=True).start()
N='/latest'; TAG='https://github.com/Bshal/igris/releases/tag/v'; F=f'/download/v{NEW}/Igris.exe'
def setup(x):
    global GOOD,OLD,NEXT,OFFER; sign('-New'); OLD=open(x,'rb').read(); NEXT=OLD+b'\0the next version'; GOOD=signed(NEXT,NEW); OFFER=TAG+NEW
def start(x,d=None,**env):
    f=tempfile.mkdtemp(prefix='exe',dir=T)+'/Igris.exe'; shutil.copy(x,f)
    return B.Igris(f,{'IGRIS_UPDATE_URL':f'http://127.0.0.1:{srv.server_port}','IGRIS_UPDATE_KEY':open(PUB).read().strip(),**env},d)
def bar(e): return e.dump()['bar'] or ''
def serve(n,f): G.files={N:n,F:f}; G.seen.clear()
def cls(e): n=C.create_unicode_buffer(64); B.u.GetClassNameW(e.h,n,64); return n.value
def reborn(e,c):  # follow the browser into its new process
    e.p.wait(15); B.u.FindWindowW.restype=W.HWND
    for _ in range(150):
        h=B.u.FindWindowW(c,None)
        if h:
            pid=W.DWORD(); B.u.GetWindowThreadProcessId(h,C.byref(pid)); e.h=h; e.pid=pid.value; time.sleep(.5); return True
        time.sleep(.1)
    return False
def end(e):
    if hasattr(e,'pid'): subprocess.run(['taskkill','/F','/T','/PID',str(e.pid)],capture_output=True)
    e.done()
def disk(e): return open(e.exe,'rb').read()
def real(x):
    serve(OFFER,GOOD); e=start(x); e.wait(lambda:NEW in bar(e),what='offer'); check('finds a newer Igris by itself and says so',True)
    check('downloads nothing before the click',[p for p,_ in G.seen]==[N],G.seen)
    h={k.lower():v for k,v in G.seen[0][1].items()}; check('the question carries no identifier',set(h)<={'host','user-agent','connection'} and h.get('user-agent')=='Igris',h)
    e.t('no'); time.sleep(2); check('Later: not asked again today',bar(e)=='' and len(G.seen)==1,(bar(e),len(G.seen)))
    e.open('/a'); e.open('/b'); e.t('update'); c=cls(e); check('one click restarts Igris',reborn(e,c)); check('the new file is in place',disk(e)==GOOD)
    d=e.wait(lambda:(lambda d:d if d['bar'] is not None or d['pages'] else 0)(e.dump())); check('same pages, same one in front',[p['url'][-2:] for p in d['pages']]==['/a','/b'] and e.pg()['url'].endswith('/b'),d['pages'])
    e.wait(lambda:not os.path.exists(e.exe+'.old'),what='tidy'); check('the old file is cleared away',sorted(os.listdir(os.path.dirname(e.exe)))==['Igris.exe'],os.listdir(os.path.dirname(e.exe))); end(e)
    v=re.search(r'(?m)^version = "(.+)"',open(ROOT+'/Cargo.toml').read())[1]; G.files={N:TAG+v,f'/download/v{v}/Igris.exe':signed(NEXT,v)}
    e=start(x,IGRIS_UPDATE_FROM='0.0.1'); e.wait(lambda:v in bar(e),what='offer 2'); e.t('yes'); c=cls(e); reborn(e,c); e.wait(lambda:f'updated to {v}' in bar(e),what='told'); check('says it was updated',True); end(e)
def fake(x):
    at=GOOD.rindex(b'igris-update 1'); note=GOOD[at:]; bad=bytes([GOOD[0]^1])+GOOD[1:]; sig=GOOD[:-2]+(b'0' if GOOD[-2:-1]!=b'0' else b'1')+b'\n'; cur=re.search(r'(?m)^version = "(.+)"',open(ROOT+'/Cargo.toml').read())[1]
    for name,f in [('one changed bit',bad),('a cut-off download',GOOD[:-1]),('extra data at the end',GOOD+b'x'),('a missing file',None),('a wrong signature',sig),('a file nobody signed',NEXT),('a note taken from another file',OLD+note),('an old signed version offered as new',signed(NEXT,'0.1.0')),('a huge file',b'x'*(33<<20))]:
        serve(OFFER,f); e=start(x); e.wait(lambda:NEW in bar(e),what='offer'); e.t('yes'); e.wait(lambda:'Nothing was changed' in bar(e),what=name); check(f'refuses {name}',disk(e)==OLD and e.p.poll() is None and os.listdir(os.path.dirname(e.exe))==['Igris.exe'],bar(e)); e.done()
    for name,n in [('an older version',TAG+'0.1.0'),('the same version',TAG+cur),('a strange version',TAG+'9.9'),('an address with no version','https://example.com/'),('a very long address',TAG+'9'*5000),('a page that points nowhere',b'hello'),('no page',None)]:
        serve(n,GOOD); e=start(x); e.wait(lambda:G.seen,what='ask'); time.sleep(1); quiet=bar(e)==''; e.t('check'); e.wait(lambda:bar(e),what='answer'); check(f'ignores {name}, quietly',quiet and NEW not in bar(e),bar(e)); e.t('update'); time.sleep(.4); check('  and nothing is fetched',all(p==N for p,_ in G.seen) and disk(e)==OLD,G.seen); e.done()
def care(x):
    serve(OFFER,GOOD); e=start(x); e.t('daily'); e.t('no'); G.seen.clear(); time.sleep(1); e.done(); e=start(x,e.d); time.sleep(3); check('daily check off: GitHub is never contacted',not G.seen and bar(e)=='',(G.seen,bar(e))); e.t('check'); e.wait(lambda:NEW in bar(e),what='by hand'); check('Check now still works',True); e.done()
    serve(OFFER,GOOD); e=start(x); e.wait(lambda:NEW in bar(e),what='offer'); lock=open(e.exe+'.old','w'); e.t('yes'); e.wait(lambda:'this folder' in bar(e),what='folder'); check('a folder it cannot write to: says so, nothing changed',disk(e)==OLD); lock.close(); e.done()
    serve(OFFER,GOOD); e=start(x); e.wait(lambda:NEW in bar(e),what='offer'); e.open('/form'); e.type('half a letter'); e.t('update'); d=dialog(e,15); check('unsent text: asks before restarting',bool(d),d); press(d,False); time.sleep(1); check('No keeps Igris open with the text',e.p.poll() is None and e.js('i.value')=='half a letter')
    c=cls(e); B.u.PostMessageW(e.h,0x10,0,0); d=dialog(e,15); press(d,True); e.p.wait(15); time.sleep(2); B.u.FindWindowW.restype=W.HWND; check('closing later just closes',not B.u.FindWindowW(c,None)); check('and the next start is the new Igris',disk(e)==GOOD); e.done()
if __name__=='__main__':
    x=os.path.abspath(sys.argv[1]); setup(x)
    for g in sys.argv[2:] or ['real','fake','care']:
        try: globals()[g](x)
        except Exception as z: B.ok[1]+=1; print('FAIL',g,'stopped:',repr(z)[:1500],flush=True)
    for e in B.Igris.all: end(e)
    print(f'{B.ok[0]} passed, {B.ok[1]} failed',flush=True); shutil.rmtree(T,ignore_errors=True); os._exit(B.ok[1]>0)
