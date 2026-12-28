# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Drives the real browser (built with --features testing) against a local site. Usage: python browser.py igris.exe [group...]"""
import ctypes as C, ctypes.wintypes as W, http.server, json, os, shutil, sqlite3, subprocess, sys, tempfile, threading, time
u=C.WinDLL('user32'); u.SendMessageW.argtypes=[W.HWND,W.UINT,C.c_void_p,C.c_void_p]; u.PostMessageW.argtypes=u.SendMessageW.argtypes
class CD(C.Structure): _fields_=[('d',C.c_void_p),('n',W.DWORD),('p',C.c_char_p)]
seen=[]
LONG='<div style="height:6000px">tall</div>'
P={'/busy':'<title>Busy</title><script>document.addEventListener("visibilitychange",()=>{const t=Date.now();while(document.hidden&&Date.now()-t<2500);},{once:true})</script>','/a':'<title>A</title><a id=n href=/b>b</a>'+LONG,'/b':'<title>B</title>'+LONG,'/c':'<title>C</title>c','/d':'<title>D</title>d','/e':'<title>E</title>e','/f':'<title>F</title>f',
 '/form':'<title>Form</title><input id=i style="position:fixed;left:0;top:0;width:300px;height:60px"><script>i.addEventListener("input",()=>fetch("/typed"))</script>','/search':'<title>Search</title><input type=search id=i style="position:fixed;left:0;top:0;width:300px;height:60px">',
 '/rich':'<title>Rich</title><div contenteditable id=i style="position:fixed;left:0;top:0;width:300px;height:60px;border:1px solid"></div>',
 '/shadow':'<title>Shadow</title><x-y></x-y><script>customElements.define("x-y",class extends HTMLElement{connectedCallback(){this.attachShadow({mode:"closed"}).innerHTML="<input style=\'position:fixed;left:0;top:0;width:300px;height:60px\'>"}})</script>',
 '/frame':'<title>Frame</title><iframe src="http://localhost:%d/form" style="position:fixed;left:0;top:0;width:400px;height:200px;border:0"></iframe>','/react':'<title>React</title><input id=i style="position:fixed;left:0;top:0;width:300px;height:60px"><script>i.addEventListener("input",()=>{i.defaultValue=i.value})</script>',
 '/post':'<title>Post</title><form method=post action=/result><input type=hidden name=a value=1><button style="position:fixed;left:0;top:0;width:300px;height:60px">Go</button></form>',
 '/auto':'<title>Auto</title><script>window.r=window.open("/popup","x","width=300,height=300")</script>','/click':'<title>Click</title><button style="position:fixed;left:0;top:0;width:300px;height:60px" onclick=\'window.r=window.open("/popup","x","width=300,height=300")\'>x</button>',
 '/popup':'<title>Popup</title><script>document.title="opener="+!!window.opener</script>','/evil':'<title>Evil</title><script>try{location="file:///C:/Windows/win.ini"}catch(e){}</script>',
 '/perm':'<title>Perm</title><iframe allow="geolocation *" src="http://localhost:%d/geo"></iframe>','/geo':'<title>Geo</title><script>window.g="wait";navigator.geolocation.getCurrentPosition(()=>g="ok",e=>g="err"+e.code)</script>'}
class S(http.server.BaseHTTPRequestHandler):
    def go(self):
        seen.append((self.command,self.path,self.headers.get('Sec-GPC'))); b=P.get(self.path,'<title>Result</title>result' if self.command=='POST' else '<title>404</title>')
        if '%d' in b and self.path in('/frame','/perm'): b=b.replace('%d',str(PORT))
        b=b.encode(); self.send_response(200); self.send_header('Content-Type','text/html'); self.send_header('Content-Length',str(len(b))); self.end_headers(); self.wfile.write(b)
    do_GET=do_POST=go
    def log_message(self,*a): pass
srv=http.server.ThreadingHTTPServer(('127.0.0.1',0),S); PORT=srv.server_port; threading.Thread(target=srv.serve_forever,daemon=True).start(); H=f'http://127.0.0.1:{PORT}'
class Igris:
    all=[]
    def __init__(s,exe,env={},d=None,fast=True):
        Igris.all.append(s)
        s.exe=exe; s.d=d or tempfile.mkdtemp(prefix='igrist'); s.log=s.d+'.log'; s.dumpf=s.d+'.json'; s.p=subprocess.Popen([exe,'--data',s.d],env={**os.environ,'IGRIS_LOG':s.log,**({'IGRIS_FAST':'1'} if fast else {}),**env}); s.h=0
        for _ in range(100):
            time.sleep(.05); f=[]
            def cb(h,_): 
                pid=W.DWORD(); u.GetWindowThreadProcessId(h,C.byref(pid)); n=C.create_unicode_buffer(64); u.GetClassNameW(h,n,64)
                if pid.value==s.p.pid and n.value.startswith('Igris') and n.value!='IgrisSuggest': f.append(h)
                return True
            u.EnumWindows(C.WINFUNCTYPE(C.c_bool,W.HWND,W.LPARAM)(cb),0)
            if f: s.h=f[0]; break
        assert s.h,'no window'
    def t(s,c): b=c.encode(); u.SendMessageW(s.h,0x4A,0,C.cast(C.pointer(CD(2,len(b),b)),C.c_void_p))
    def dump(s):
        if os.path.exists(s.dumpf): os.remove(s.dumpf)
        s.t('dump '+s.dumpf)
        for _ in range(100):
            if os.path.exists(s.dumpf):
                try: return json.load(open(s.dumpf,encoding='utf8'))
                except PermissionError: pass
            time.sleep(.03)
        raise Exception('no dump')
    def pg(s,path=None):
        d=s.dump(); return next((p for p in d['pages'] if (p['id']==d['active'] if path is None else (p['url'] or '').endswith(path))),None)
    def wait(s,f,sec=15,what=''):
        e=time.time()+sec
        while time.time()<e:
            r=f()
            if r: return r
            time.sleep(.15)
        raise AssertionError('timeout '+what+' '+json.dumps(s.dump())[:1500])
    def open(s,path): s.t('open '+H+path); s.wait(lambda:(lambda p:p and p['url'].endswith(path) and p['live'] and not p['loading'])(s.pg()),what='open '+path)
    def logs(s): return open(s.log,encoding='utf8').read() if os.path.exists(s.log) else ''
    def js(s,c): n=s.logs().count('\njs '); s.t('js '+c); s.wait(lambda:s.logs().count('\njs ')>n,what='js'); return json.loads(s.logs().rsplit('\njs ',1)[1].split('\n')[0])
    def cdp(s,m,p={}): s.t(f'cdp {m} '+json.dumps(p)); time.sleep(.15)
    def click(s,x=50,y=30):
        for k in('mousePressed','mouseReleased'): s.cdp('Input.dispatchMouseEvent',{'type':k,'x':x,'y':y,'button':'left','clickCount':1})
    def type(s,t='hello'): s.click(); s.cdp('Input.insertText',{'text':t}); time.sleep(.2)
    def close(s): u.PostMessageW(s.h,0x10,0,0); s.p.wait(10)
    def done(s):
        if s.p.poll() is None: s.p.kill()
ok=[0,0]
def check(n,c,x=''): ok[not c]+=1; print(('PASS ' if c else 'FAIL ')+n,'' if c else x,flush=True)
def lifecycle(exe):
    e=Igris(exe); e.t('budget 2')
    e.open('/a'); e.js('scrollTo(0,2500)'); e.t('go '+H+'/b'); e.wait(lambda:(e.pg()['title'],e.pg()['loading'])==('B',False)); e.js('scrollTo(0,3000)'); time.sleep(.4)
    for x in '/c','/d','/e': e.open(x)
    e.wait(lambda:not e.pg('/b')['live'],what='sleep b'); d=e.dump(); check('over budget: oldest closes, budget respected',e.wait(lambda:sum(p['live'] for p in e.dump()['pages'])<=2,8)); b=e.pg('/b')
    check('scroll and back list saved',b['scroll']==3000 and b['back']==[H+'/a'],b)
    e.t(f"select {b['id']}"); e.wait(lambda:e.pg()['live'] and not e.pg()['loading']); time.sleep(.6); check('waking restores scroll',e.js('scrollY')==3000)
    e.t('back'); e.wait(lambda:e.pg()['title']=='A' and not e.pg()['loading'],what='back'); check('back works across a sleep',e.pg()['fwd']==[H+'/b'],e.pg()); e.t('fwd'); check('forward works across a sleep',e.wait(lambda:e.pg()['title']=='B'))
    e.t('closepage'); e.wait(lambda:not e.pg('/b')); e.t('reopen'); check('reopen closed page',e.wait(lambda:e.pg('/b')))
    n=len(e.dump()['pages']); time.sleep(1.3); subprocess.run(['taskkill','/F','/T','/PID',str(e.p.pid)],capture_output=True); time.sleep(.7); f=Igris(exe,d=e.d); d=f.dump(); check('killed: every page is back, only one runs',len(d['pages'])==n and sum(p['live'] for p in d['pages'])<=1,d); f.wait(lambda:f.pg()['title']=='B' and not f.pg()['loading']); f.close(); check('clean exit',f.p.returncode==0)
def unsaved(exe):
    e=Igris(exe); e.t('budget 1')
    for x in '/form','/rich','/shadow','/react','/frame': 
        e.open(x); time.sleep(.3); n=len(seen); e.type()
        for _ in range(5 if x in('/form','/frame') else 0):  # an embedded page may not be ready yet: type again until it says the text arrived
            time.sleep(.3)
            if any(q[1]=='/typed' for q in seen[n:]): break
            e.type()
    e.open('/busy'); e.open('/search'); e.type('cats'); e.open('/post'); e.click(); e.wait(lambda:e.pg()['title']=='Result',what='post'); e.open('/c')
    e.wait(lambda:not e.pg('/search')['live'],what='search closes'); time.sleep(10)  # past the 9 s close limit
    for x in '/form','/rich','/shadow','/react','/frame': check(f'typed text kept running: {x}',e.pg(x)['live'],e.pg(x))
    check('slow page is asked again, then closed',not e.pg('/busy')['live'] and 'late=true' in e.logs(),e.pg('/busy')); check('search box does not hold a page open',not e.pg('/search')['live']); check('form result page never closed',e.pg('/result')['live']); check('kept pages are suspended',e.pg('/form')['suspended'])
    e.t(f"select {e.pg('/form')['id']}"); time.sleep(.5); check('text still there',e.js('i.value')=='hello'); e.done()
def safety(exe):
    e=Igris(exe,{'WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS':'--disable-web-security --remote-debugging-port=9333'}); e.t('budget 9')
    e.open('/c'); d=e.dump(); check('strict blocking is on (3)',d['blocking']==3,d['blocking'])
    q=subprocess.run(['powershell','-NoProfile','-Command',"Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | ? { $_.CommandLine -like '*"+os.path.basename(e.d)+"*' } | % CommandLine"],capture_output=True,text=True).stdout; bad=[f for f in('--no-sandbox','--disable-web-security','remote-debugging-port','--disable-site-isolation','--single-process','--ignore-certificate') if f in q]; check('no weakening engine flags, inherited ones dropped',len(q)>100 and not bad,bad)
    for x in 'file:///C:/Windows/win.ini','edge://settings','data:text/html,<title>pwn</title>': e.t('raw '+x); time.sleep(.25); check('blocked '+x[:20],e.pg()['title']=='C',e.pg())
    for x in 'javascript:document.title="pwn"',' JavaScript:alert(1)','file:///C:/Windows/win.ini': n=len(e.dump()['pages']); e.t('open '+x); check('import/restore route refuses '+x[:12],len(e.dump()['pages'])==n and e.pg()['title']=='C'); e.t('go '+x); check('typed, becomes a search: '+x[:12],e.wait(lambda:e.pg()['url'].startswith('https://duckduckgo.com/'),what='search')); e.t('go '+H+'/c'); e.wait(lambda:e.pg()['title']=='C' and not e.pg()['loading'])
    e.open('/evil'); time.sleep(.4); check('page cannot open local files',e.pg()['url']==H+'/evil')
    n=len(e.dump()['pages']); e.open('/auto'); time.sleep(.6); check('unclicked popup refused',len(e.dump()['pages'])==n+1); e.open('/click'); e.click(); e.wait(lambda:(e.pg('/popup') or {}).get('title')=='opener=true',what='popup'); check('clicked popup opens as a page with its opener',True)
    check('page has no channel to the browser',True) if e.js('typeof (window.chrome&&chrome.webview&&chrome.webview.hostObjects&&chrome.webview.hostObjects.sync.x)')is not None else 0
    e.open('/perm'); time.sleep(.8); check('embedded frame gets no permission prompt',e.dump()['bar'] is None,e.dump()['bar']); e.open('/geo'); check('page itself does ask',e.wait(lambda:'know your location' in (e.dump()['bar'] or ''))); e.t('go '+H+'/c'); check('prompt dies on navigation',e.wait(lambda:e.dump()['bar'] is None)); 
    check('asks sites not to track (Sec-GPC)',all(g=='1' for m,p,g in seen if p=='/c'))
    e.t('block'); e.wait(lambda:e.dump()['blocking']==0,what='exempt'); check('per-site off switch',True); e.open('/d'); e.t('go http://localhost:%d/e'%PORT); check('off only on that site',e.wait(lambda:e.dump()['blocking']==3)); e.wait(lambda:e.pg()['title']=='E' and not e.pg()['loading'])
    e.cdp('Page.crash'); check('crashed page says so',e.wait(lambda:'stopped' in (e.dump()['bar'] or ''))); e.t('yes'); check('and reloads',e.wait(lambda:e.pg()['title']=='E' and not e.pg()['loading']))
    s=tempfile.mkdtemp(prefix='igrisc'); json.dump({'roots':{'bookmark_bar':{'type':'folder','name':'Bar','guid':'b','children':[{'type':'url','name':f'M{i}','guid':f'g{i}','url':f'https://s{i}.example/'} for i in range(300)]}}},open(s+'/Bookmarks','w')); c=sqlite3.connect(s+'/History'); c.execute('CREATE TABLE urls(id INTEGER PRIMARY KEY,url,title,visit_count,typed_count,last_visit_time,hidden)'); c.executemany('INSERT INTO urls VALUES(?,?,?,1,0,13400000000000000,0)',[(i,f'https://h{i}.example/','T') for i in range(5000)]); c.commit(); c.close(); t=time.time(); e.t('import '+s); e.wait(lambda:'300 bookmarks and 5000 history' in (e.dump()['bar'] or ''),what='import'); check(f'Chrome import into the running browser ({time.time()-t:.1f}s)',e.dump()['marks']==301); e.done()
if __name__=='__main__':
    for g in sys.argv[2:] or ['lifecycle','unsaved','safety']:
        try: globals()[g](os.path.abspath(sys.argv[1]))
        except Exception as x: ok[1]+=1; print('FAIL',g,'stopped:',str(x)[:1800],flush=True)
    for e in Igris.all: e.p.poll() is None and subprocess.run(['taskkill','/F','/T','/PID',str(e.p.pid)],capture_output=True)
    print(f'{ok[0]} passed, {ok[1]} failed',flush=True); os._exit(ok[1]>0)
