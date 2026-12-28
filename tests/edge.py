# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Awkward and hostile situations, against the real browser (built with --features testing) and a local site. Usage: edge.py igris.exe [group...]
Groups: spoof downloads links closing recover restart many mini smooth chat plainhttp (needs the internet). Extra, only when named: virus (saves the harmless EICAR test file, so Windows Security will show a warning)."""
import sys,time,os,json,tempfile,sqlite3,subprocess,threading; import browser as B
from browser import C,W,u,H,P,PORT,check,Igris
from urllib.parse import unquote
BTN='<title>%s</title><button style="position:fixed;left:0;top:0;width:300px;height:60px" onclick=\'%s\'>x</button>'
LNK='<title>%s</title><a href="%s" style="position:fixed;left:0;top:0;width:300px;height:60px;background:#ccc">x</a>'
EICAR=(r'X5O!P%@AP[4\PZX54(P^)7CC)7}$EICAR-STANDARD-'+r'ANTIVIRUS-TEST-FILE!$H+H*').encode()
F={'/x/setup.exe':b'MZ'+b'\0'*500,'/x/invoice.pdf.js':b'WScript.Echo(1)','/x/photo.zip':b'PK\5\6'+b'\0'*18,'/x/page.hta':b'<x>','/x/eicar.com':EICAR,'/x/slow.zip':b'x'*400000}
P.update({'/spoofA':BTN%('SA','window.w=window.open("/bank");setTimeout(()=>{w.location="about:blank";setTimeout(()=>{w.document.write("<title>Sign in</title>fake bank")},500)},1500)'),'/bank':'<title>Bank</title>bank',
 '/spoofB':BTN%('SB','window.w=window.open("/hang");w.document.write("<title>Sign in</title>fake bank")'),'/mail':LNK%('Mail','mailto:a@b.example'),'/meet':'<title>Meet</title><script>setTimeout(()=>location="mailto:meet@b.example",300)</script>','/nag':'<title>Nag</title><script>let n=0;setInterval(()=>{if(n++<4)location="mailto:nag@b.example?subject="+n},400)</script>',
 '/opener':BTN%('Opener','window.w=window.open("/child")'),'/child':'<title>Child</title><script>window.k=1</script>','/noopen':BTN%('NoOpen','window.w=window.open("/child","_blank","noopener")'),'/selfclose':'<title>Self</title><script>setTimeout(()=>window.close(),300)</script>','/childclose':BTN%('CC','window.w=window.open("/selfclose")'),
 '/unload':'<title>Editor</title><button style="position:fixed;left:0;top:0;width:300px;height:60px">x</button><script>addEventListener("beforeunload",e=>e.preventDefault())</script>',
 '/chat':'<title>Chat</title><textarea id=i style="position:fixed;left:0;top:0;width:300px;height:60px"></textarea><script>i.addEventListener("keydown",e=>{if(e.key=="Enter"){e.preventDefault();i.value=""}})</script>',
 '/doc':'<title>Doc</title><iframe id=f style="position:fixed;left:0;top:0;width:400px;height:200px;border:0"></iframe><script>const d=f.contentDocument;d.open();d.write("<body contenteditable style=height:150px></body>");d.close()</script>'})
for i in F: P['/get'+i[2:]]=LNK%('Get',i)
P['/blankget']='<title>BG</title><a target=_blank href="/x/photo.zip" style="position:fixed;left:0;top:0;width:300px;height:60px;background:#ccc">x</a>'
old=B.S.go; hang=threading.Event()
def go(s):
    p=unquote(s.path)
    if p=='/hang': hang.wait(20); return
    if p in F:
        b=F[p]; s.send_response(200); s.send_header('Content-Type','application/octet-stream'); s.send_header('Content-Disposition','attachment'); s.send_header('Content-Length',str(len(b))); s.end_headers()
        if 'slow' in p:
            for i in range(0,len(b),20000): s.wfile.write(b[i:i+20000]); s.wfile.flush(); time.sleep(.3)
        else: s.wfile.write(b)
    else: old(s)
B.S.do_GET=go
def dialog(e,sec=4):
    """Text of the message box Igris is showing, if any, and its window."""
    end=time.time()+sec
    while time.time()<end:
        r=[]
        def cb(h,_):
            pid=W.DWORD(); u.GetWindowThreadProcessId(h,C.byref(pid)); n=C.create_unicode_buffer(64); u.GetClassNameW(h,n,64)
            if pid.value==e.p.pid and n.value=='#32770' and u.IsWindowVisible(h): r.append(h)
            return True
        u.EnumWindows(C.WINFUNCTYPE(C.c_bool,W.HWND,W.LPARAM)(cb),0)
        if r:
            t=[]
            def kid(h,_): b=C.create_unicode_buffer(900); u.SendMessageW(h,0x0D,900,C.cast(b,C.c_void_p)); t.append(b.value); return True
            u.EnumChildWindows(r[0],C.WINFUNCTYPE(C.c_bool,W.HWND,W.LPARAM)(kid),0); return ' '.join(t),r[0]
        time.sleep(.1)
    return '',0
def press(d,yes): u.PostMessageW(d[1],0x111,1 if yes else 2,0); time.sleep(.4)
def ids(e): return len(e.dump()['pages'])
def bar(e): return e.dump()['bar'] or ''
def host_shown(e): return e.dump()['address']
def spoof(x):
    e=Igris(x,fast=False); e.open('/spoofA'); e.click(); e.wait(lambda:e.pg()['title']=='Bank',what='bank'); check('new window: real address shown once loaded','/bank' in e.pg()['at'],e.pg()); time.sleep(2.6)
    d=e.dump(); check('page swapped for a blank one: the bank address is gone','bank' not in d['address'] and e.pg()['at']=='about:blank',(d['address'],e.pg())); e.t('closepage'); time.sleep(.3)
    e.open('/spoofB'); e.click(); time.sleep(1.2); d=e.dump(); check('fake page written while the real one hangs: its address is not shown','hang' not in d['address'] and '127.0.0.1' not in d['address'],(d['address'],e.pg())); hang.set(); e.done()
def downloads(x):
    d=tempfile.mkdtemp(prefix='igrisdl'); e=Igris(x,{'IGRIS_DL':d},fast=False); have=lambda:sorted(f for f in os.listdir(d) if not f.endswith('.crdownload'))
    def get(n): e.open('/get/'+n); e.click()
    get('setup.exe'); check('a program asks first',e.wait(lambda:'setup.exe' in bar(e) and '127.0.0.1' in bar(e),5)); e.t('yes'); time.sleep(.2); check('an instant click does nothing','setup.exe' in bar(e) or time.sleep(0)); time.sleep(.6); e.t('no'); time.sleep(.8); check('discarded: nothing on disk',have()==[],os.listdir(d))
    get('setup.exe'); e.wait(lambda:'setup.exe' in bar(e),5); time.sleep(.7); e.t('yes'); check('kept: file is there',e.wait(lambda:'setup.exe' in have(),6)); time.sleep(1); z=subprocess.run(['powershell','-NoProfile','-Command',f"Get-Content -LiteralPath '{d}/setup.exe' -Stream Zone.Identifier"],capture_output=True,text=True); check('and marked as coming from the internet','ZoneId=3' in z.stdout,(z.stdout,z.stderr[-300:],os.listdir(d)))
    e.wait(lambda:e.pg()['downloads']==0,6,'count'); check('finished download is no longer counted',True)
    get('invoice.pdf.js'); check('disguised program refused outright',e.wait(lambda:'pretending' in bar(e),5)); e.t('yes'); time.sleep(.6); check('and cannot be kept','invoice.pdf.js' not in have(),have())
    get('page.hta'); e.wait(lambda:'page.hta' in bar(e),5); e.t('go '+H+'/c'); e.wait(lambda:e.pg()['title']=='C'); time.sleep(.5); check('leaving the page discards it',bar(e)=='' and 'page.hta' not in have(),(bar(e),have()))
    get('photo.zip'); check('ordinary file just arrives',e.wait(lambda:'photo.zip' in have(),6) and bar(e)=='',bar(e))
    n=ids(e)+1; e.open('/blankget'); e.click(); time.sleep(2.5); check('download in a new window leaves no empty page',ids(e)==n,e.dump()['pages'])
    e.t('budget 1'); get('slow.zip'); e.wait(lambda:e.pg()['downloads']==1,5,'slow starts'); e.open('/c'); time.sleep(2); check('page stays awake while downloading',e.pg('/get/slow.zip')['live'],e.pg('/get/slow.zip')); e.t('select %d'%e.pg('/get/slow.zip')['id']); time.sleep(.4); e.t('closepage'); q=dialog(e); check('closing it warns about the download','downloading' in q[0],q); q[1] and press(q,False); check('download finishes',e.wait(lambda:'slow.zip' in have(),12)); e.done()
def virus(x):
    d=tempfile.mkdtemp(prefix='igrisdl'); e=Igris(x,{'IGRIS_DL':d},fast=False); e.open('/get/eicar.com'); e.click(); e.wait(lambda:'eicar.com' in bar(e),5); time.sleep(.7); e.t('yes'); check('virus test file: removed, and the person is told',e.wait(lambda:'dangerous' in bar(e),35,'virus') and not os.path.exists(d+'/eicar.com')); check('page is not stuck as downloading',e.pg()['downloads']==0,e.pg()); e.done()
def links(x):
    e=Igris(x,{},fast=False); n=lambda s:e.logs().count('\n'+s)
    e.open('/mail'); e.click(); check('mail link is offered to the mail app',e.wait(lambda:n('other app true mailto:')==1,5)); check('and the page stays',e.pg()['title']=='Mail'); e.open('/meet'); time.sleep(1.5); e.open('/nag'); time.sleep(2.6); m,k=n('other app true mailto:meet'),n('other app true mailto:nag'); check(f'a page may ask by itself once, never again and again ({m}, {k})',m<=1 and k<=1,(m,k)); print('    refused by Igris:',n('other app false'))
    e.open('/opener'); o=e.pg()['id']; e.click(); e.wait(lambda:e.pg()['title']=='Child',what='child'); check('page and the one it opened are paired',e.wait(lambda:e.pg()['paired'] and next(p for p in e.dump()['pages'] if p['id']==o)['paired'],4)); e.t('budget 1'); e.open('/c'); time.sleep(1.5); check('neither sleeps while paired',e.pg('/opener')['live'] and e.pg('/child')['live']); e.t('budget 9')
    e.open('/noopen'); e.click(); e.wait(lambda:e.pg()['title']=='Child'); time.sleep(.5); check('unrelated window is not paired',not e.pg()['paired'])
    e.open('/selfclose'); time.sleep(1); check('a page cannot close itself',e.pg()['title']=='Self'); e.open('/childclose'); k=ids(e); e.click(); time.sleep(1.8); check('a window opened by a page can',ids(e)==k,e.dump()['pages'])
    m=len(B.seen); e.t('block'); time.sleep(.8); e.open('/c'); m=len(B.seen); e.t('go http://localhost:%d/d'%PORT); e.wait(lambda:e.pg()['title']=='D' and not e.pg()['loading']); time.sleep(.3); check('address is requested once when blocking changes',[q[1] for q in B.seen[m:]].count('/d')==1,B.seen[m:]); e.done()
def closing(x):
    e=Igris(x,fast=False); one=lambda p:(e.open(p),time.sleep(.3)); one('/c'); one('/form'); e.type(); e.t('closepage'); q=dialog(e); check('typed text: asks before closing','typed' in q[0],q); press(q,False); check('cancel keeps the page',e.pg('/form') is not None); e.t('closepage'); press(dialog(e),True); check('OK closes it',e.pg('/form') is None)
    one('/unload'); e.click(); e.t('closepage'); q=dialog(e); check("page that says it isn't saved: asks",bool(q[1]),q); q[1] and press(q,False)
    one('/doc'); [e.type() for _ in range(12) if not e.js('f.contentDocument.body.textContent')]; check('(the text did reach the editor)',e.js('f.contentDocument.body.textContent')); e.t('closepage'); q=dialog(e); check('rich editor in an embedded page: asks',bool(q[1]),q); q[1] and press(q,False)
    one('/chat'); e.type(); e.cdp('Input.dispatchKeyEvent',{'type':'keyDown','key':'Enter','code':'Enter','windowsVirtualKeyCode':13}); time.sleep(.3); e.js('i.value') == '' or print('chat not cleared'); e.t('closepage'); q=dialog(e,2.2); check('chat with nothing left in it closes quietly',not q[1] and e.pg('/chat') is None,q)
    one('/c'); one('/d'); t=time.time(); e.t('closepage'); e.wait(lambda:e.pg('/d') is None); check('plain page closes at once',time.time()-t<.8,time.time()-t)
    one('/form'); e.type(); u.PostMessageW(e.h,0x10,0,0); q=dialog(e); check('quitting: asks once and says how many pages','2 other pages' in q[0],q); press(q,False); check('cancel keeps everything',e.p.poll() is None and e.pg('/form') is not None); u.PostMessageW(e.h,0x10,0,0); press(dialog(e),True); e.p.wait(8); check('OK quits',e.p.returncode==0)
def recover(x):
    e=Igris(x,fast=False); d=e.d; e.open('/a'); e.js('scrollTo(0,2000)'); e.open('/b'); e.open('/c'); e.close(); f=next(d+'/'+n for n in os.listdir(d) if n.endswith('.db')); c=sqlite3.connect(f); c.execute("UPDATE open_page SET title=x'ff00', back='{broken', sx='junk' WHERE url LIKE '%/b'"); c.commit(); c.close()
    e=Igris(x,d=d,fast=False); check('damaged row: every page is still there',all(e.pg(p) for p in('/a','/b','/c')),e.dump()['pages']); e.close()
    e=Igris(x,d=d,fast=False); e.t(f"select {e.pg('/a')['id']}"); e.wait(lambda:e.pg()['title']=='A' and not e.pg()['loading']); e.js('scrollTo(0,3500)'); time.sleep(7); subprocess.run(['taskkill','/F','/T','/PID',str(e.p.pid)],capture_output=True); time.sleep(1); e=Igris(x,d=d,fast=False); check('killed: place on the page being read is kept',e.pg('/a')['scroll']==3500,e.pg('/a')); e.close()
    open(f,'wb').write(b'junk'*5000); [os.path.exists(f+s) and os.remove(f+s) for s in('-wal','-shm')]; p=subprocess.Popen([x,'--data',d]); e=Igris.__new__(Igris); e.p=p; q=dialog(e,8); check('destroyed file: says so and starts fresh','damaged' in q[0] and os.path.basename(f).split('.')[0] in q[0],q); press(q,True); time.sleep(2); check('window opens and the damaged file is kept',p.poll() is None and any('damaged' in n for n in os.listdir(d)),os.listdir(d)); p.kill()
def restart(x):
    e=Igris(x,fast=False); d=e.d; e.open('/a'); e.open('/c'); n=ids(e); u.PostMessageW(e.h,0x10,0,0); f=Igris(x,d=d,fast=False); time.sleep(.5); check('opened again while still closing: comes back with its pages',f.p.poll() is None and ids(f)==n); 
    g=subprocess.Popen([x,'--data',d,'--after',str(f.p.pid)]); time.sleep(1); check('restart waits for the old window',g.poll() is None and f.p.poll() is None); f.close(); time.sleep(1.5); check('then takes over',g.poll() is None); 
    h=subprocess.Popen([x,'--data',d,H+'/d']); h.wait(8); check('a link from another app goes to the running window',h.returncode==0); time.sleep(1); check('and is opened',any(q[1]=='/d' for q in B.seen)); g.kill()
def many(x):
    e=Igris(x,fast=False); e.open('/c'); e.close(); f=next(e.d+'/'+n for n in os.listdir(e.d) if n.endswith('.db')); c=sqlite3.connect(f); r=list(c.execute('SELECT * FROM open_page').fetchone()); c.execute('UPDATE open_page SET active=0')
    c.executemany('INSERT INTO open_page VALUES(%s)'%','.join('?'*len(r)),[[1000+i,1000+i,f'{H}/c?{i}',f'Page {i}',0,0,int(i==499)]+r[7:] for i in range(500)]); c.executemany('INSERT INTO page(url,title,c_visits) VALUES(?,?,1)',[(f'https://site{i}.example/path{i%97}',f'Title number {i}') for i in range(50000)]); c.commit(); c.close()
    t=time.time(); e=Igris(x,d=e.d,fast=False); t1=time.time()-t; e.wait(lambda:e.pg() and not e.pg()['loading']); d=e.dump(); check(f'500 pages and 50,000 visited addresses: window in {t1*1000:.0f} ms, one page running, Igris itself {d["shell_kb"]/1024:.0f} MB',len(d['pages'])>=500 and sum(p['live'] for p in d['pages'])==1 and t1<1.2 and d['shell_kb']<40000,(t1,d['shell_kb']))
    v=[]; box=B.u.GetDlgItem
    for w in 's','si','sit','site4','site49','title number 7','zzz':
        t=time.perf_counter(); C.windll.user32.SendMessageW; b=C.create_unicode_buffer(w); u.SendMessageW(edit(e),0x0C,0,C.cast(b,C.c_void_p)); e.t('find'); v.append((time.perf_counter()-t)*1000)
    check(f'typing with all that: worst letter {max(v):.0f} ms',max(v)<50,v); t=time.perf_counter(); 
    for i in range(20): e.t(f'select {1000+i%2}')
    check(f'switching pages: {(time.perf_counter()-t)*50:.1f} ms each',(time.perf_counter()-t)/20<.05); e.done()
def edit(e):
    r=[]
    def kid(h,_): n=C.create_unicode_buffer(64); u.GetClassNameW(h,n,64); n.value.lower()=='edit' and r.append(h); return True
    u.EnumChildWindows(e.h,C.WINFUNCTYPE(C.c_bool,W.HWND,W.LPARAM)(kid),0); return r[0]
def cpu(e):
    a,b,k,us=(W.FILETIME() for _ in range(4)); h=C.windll.kernel32.OpenProcess(0x1000,False,e.p.pid); C.windll.kernel32.GetProcessTimes(W.HANDLE(h),C.byref(a),C.byref(b),C.byref(k),C.byref(us)); C.windll.kernel32.CloseHandle(W.HANDLE(h)); f=lambda x:(x.dwHighDateTime<<32|x.dwLowDateTime)/1e7; return f(k)+f(us)
def engines(e): return int(subprocess.run(['powershell','-NoProfile','-Command',"@(Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | ? { $_.CommandLine -like '*"+os.path.basename(e.d)+"*' }).Count"],capture_output=True,text=True).stdout.strip() or 0)
def mini(x):
    e=Igris(x); e.open('/a'); e.js('scrollTo(0,1500)'); time.sleep(.3); e.t('minimise'); time.sleep(.4); check('minimised at the very moment of drawing: still noticed',e.dump()['mini'] and e.pg()['lean'],e.pg()); u.ShowWindow(e.h,9); time.sleep(.6); u.ShowWindow(e.h,6); time.sleep(4); check('minimised a moment: page is kept',e.pg('/a')['live']); e.wait(lambda:not e.pg('/a')['live'],25,'long minimise'); time.sleep(2); k=engines(e); check('minimised for long: the web engine is shut down',k==0,k); c=cpu(e); time.sleep(4); c=cpu(e)-c; check(f'and Igris uses {c/4*100:.2f}% of one core',c/4<.01,c)
    u.ShowWindow(e.h,9); e.wait(lambda:e.pg()['live'] and not e.pg()['loading'],what='restore'); time.sleep(.6); check('restored: page returns to its place',e.js('scrollY')==1500); e.done()
def card(x):
    e=Igris(x); d=lambda n:os.path.join(e.d,n); e.t('card'); time.sleep(.5); check('no pages: no card',not os.path.exists(d('Igris card.png')))
    e.t('budget 2'); [e.open(p) for p in ('/a','/b','/c','/d')]; e.wait(lambda:sum(p['live'] for p in e.dump()['pages'])<=2,12)
    t=time.perf_counter(); e.t('card'); e.wait(lambda:e.dump()['bar']); t=time.perf_counter()-t; b=open(d('Igris card.png'),'rb').read(); check(f'card is a 1600 by 900 picture, made in {t*1000:.0f} ms',b[:4]==b'\x89PNG' and (int.from_bytes(b[16:20],'big'),int.from_bytes(b[20:24],'big'))==(1600,900) and t<1.5,(len(b),t)); check('says it holds no sites','no sites' in (e.dump()['bar'] or ''),e.dump()['bar'])
    e.t('card'); e.dump(); check('a second card never replaces the first',open(d('Igris card.png'),'rb').read()==b and os.path.exists(d('Igris card 2.png'))); check('the page still works',e.js('1+1')==2); e.done()
def smooth(x):
    e=Igris(x,fast=False); u.keybd_event(0x87,0,0,0); u.keybd_event(0x87,0,2,0); u.SetForegroundWindow(e.h); time.sleep(1.5); front=u.GetForegroundWindow()&0xffffffff==e.h&0xffffffff; b=e.dump()['builds']; t=time.perf_counter(); 
    for i in range(60): u.SetWindowPos(e.h,0,0,0,900+i*8,700+i*3,0x16); time.sleep(.008)
    t=(time.perf_counter()-t)/60*1000; n=e.dump()['builds']-b; check(f'dragging the edge: {t:.1f} ms a step, scene rebuilt {n} times',n<=2 and t<33,(t,n)); time.sleep(1.2); m=e.dump()['builds']-b; check('scene is sharp again after' if front else 'scene waits for the window to be in front',1<=m<=3 if front else m==0,m)
    e.open('/c'); time.sleep(1); a=e.dump()['paints']
    for i in range(40): u.SetWindowPos(e.h,0,40+i*3,40+i,0,0,0x15); time.sleep(.005)
    p=e.dump()['paints']-a; check(f'moving the window repaints nothing of ours ({p} pixels)',p<200000,p); e.done()
def chat(x):
    e=Igris(x); e.t('budget 1'); e.open('/chat'); e.type(); e.cdp('Input.dispatchKeyEvent',{'type':'keyDown','key':'Enter','code':'Enter','windowsVirtualKeyCode':13}); time.sleep(.3); e.open('/unload'); e.click(); e.open('/c'); time.sleep(7); check('chat used a moment ago is left running',e.pg('/chat')['live'] and not e.pg('/chat')['suspended'],e.pg('/chat')); check("page that says it isn't saved is never closed",e.pg('/unload')['live'],e.pg('/unload')); e.done()
def plainhttp(x):
    """Real sites on purpose: one that only answers without encryption, and the lists that must and must not be blocked."""
    e=Igris(x,fast=False); e.open('/c'); type_go(e,'http.badssl.com'); check('typed site with no secure version: asks, and goes there on yes',e.wait(lambda:e.dump()['bar'],25,'question')); q=bar(e); a=e.pg(); time.sleep(.7); e.open('/d'); check('question hides with its page',bar(e)==''); e.t('select %d'%a['id']); check('and comes back with it',e.wait(lambda:bar(e)==q,5),(q,bar(e))); time.sleep(.7); e.t('yes'); check('opened, and marked as not secure',e.wait(lambda:e.pg()['at'].startswith('http://http.badssl') and not e.pg()['loading'] and e.dump()['insecure'],20),e.pg())
    e.open('/c'); e.t('go https://expired.badssl.com/'); time.sleep(4); check('site with a bad certificate is held back',e.js('document.title')!='expired.badssl.com' and 'badssl' in e.dump()['address'] and e.dump()['insecure'],(e.pg(),e.dump()['insecure']))
    e.open('/c'); y=['https://accounts.google.com/gsi/client','https://js.stripe.com/v3/','https://www.google.com/recaptcha/api.js','https://challenges.cloudflare.com/turnstile/v0/api.js','https://appleid.cdn-apple.com/appleauth/static/jsapi/appleid/1/en_US/appleid.auth.js']; z=['https://connect.facebook.net/en_US/fbevents.js','https://www.googletagmanager.com/gtm.js?id=GTM-X','https://coinhive.com/lib/coinhive.min.js']
    e.js("window.R={};for(const u of %s)fetch(u,{mode:'no-cors',cache:'no-store'}).then(()=>R[u]=1,()=>R[u]=0)"%json.dumps(y+z)); time.sleep(5); r=e.js('R'); check('sign-in, payment and are-you-human scripts load',all(r.get(k)==1 for k in y),r); check('trackers and coin miners do not',all(r.get(k)==0 for k in z),r); e.done()
def type_go(e,t): b=C.create_unicode_buffer(t); u.SendMessageW(edit(e),0x0C,0,C.cast(b,C.c_void_p)); e.t('find'); time.sleep(.2); u.PostMessageW(edit(e),0x100,0x0D,0)
if __name__=='__main__':
    for g in sys.argv[2:] or ['spoof','downloads','links','closing','recover','restart','many','mini','card','smooth','chat','plainhttp']:
        try: globals()[g](B.os.path.abspath(sys.argv[1]))
        except Exception as x: B.ok[1]+=1; print('FAIL',g,'stopped:',repr(x)[:1500],flush=True)
    for e in Igris.all: e.p.poll() is None and subprocess.run(['taskkill','/F','/T','/PID',str(e.p.pid)],capture_output=True)
    print(f'{B.ok[0]} passed, {B.ok[1]} failed',flush=True); os._exit(B.ok[1]>0)
