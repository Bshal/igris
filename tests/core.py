# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Measures the promises: startup, ad and tracker blocking, scam-site protection. Usage: core.py igris.exe [start|ads|scam ...]"""
import sys,time,json,re; import browser as B
B.u.GetDlgItem.restype=B.C.c_void_p
AD=['https://securepubads.g.doubleclick.net/tag/js/gpt.js','https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js','https://c.amazon-adsystem.com/aax2/apstag.js','https://cdn.taboola.com/libtrc/loader.js','https://widgets.outbrain.com/outbrain.js','https://static.criteo.net/js/ld/ld.js','https://www.google-analytics.com/analytics.js','https://www.googletagmanager.com/gtag/js','https://connect.facebook.net/en_US/fbevents.js','https://static.hotjar.com/c/hotjar-1.js','https://cdn.adnxs.com/ast/ast.js','https://ads.pubmatic.com/AdServer/js/pwt.js','https://cdn.jsdelivr.net/npm/prebid.js@latest/dist/prebid.js','https://bat.bing.com/bat.js','https://www.clarity.ms/tag/x','https://mc.yandex.ru/metrika/tag.js']
OKS=['https://cdn.jsdelivr.net/npm/jquery@3/dist/jquery.min.js','https://fonts.googleapis.com/css2?family=Roboto','https://www.gstatic.com/generate_204','https://unpkg.com/react@18/umd/react.production.min.js']
def stamps(e): return {m[1]:int(m[0]) for m in reversed(re.findall(r'@(\d+) (.*)',e.logs()))}
def start(x):
    d=None
    for i in range(4):
        e=B.Igris(x,d=d,fast=False); d=e.d
        if i==0: e.open('/a'); time.sleep(1.5); e.close(); time.sleep(1); continue
        import os; e.wait(lambda:'done' in e.logs().split('env ready')[-1] and stamps(e)); time.sleep(.5); s=e.logs(); print('start',i,re.findall(r'@(\d+ (?:window shown|env ready|view ready|content loading|done))',s)[-5:],flush=True); e.close(); os.remove(e.log); time.sleep(1)
def ads(x):
    e=B.Igris(x,fast=False); e.open('/c')
    js="window.R={};for(const u of %s)fetch(u,{mode:'no-cors',cache:'no-store'}).then(()=>R[u]=1,()=>R[u]=0)"%json.dumps(AD+OKS)
    e.js(js); time.sleep(6); r=e.js('R'); got=[u for u in AD if r.get(u)!=0]; print(f'ads and trackers blocked {len(AD)-len(got)}/{len(AD)}; let through:',[u.split("/")[2] for u in got]); print('ordinary files working',sum(r.get(u)==1 for u in OKS),'/',len(OKS),flush=True)
    for u in 'https://www.theguardian.com/international','https://www.bbc.com/news','https://www.speedtest.net/':
        t=time.time(); e.t('open '+u); time.sleep(1); e.wait(lambda:not e.pg()['loading'],25,'load'); t=time.time()-t; time.sleep(4)
        print(u.split('/')[2],f'loaded in {t:.1f}s, now',{k:e.dump()[k] for k in('mem','renderers')},'ad frames on page:',e.js("[...document.querySelectorAll('iframe')].filter(f=>/ads|doubleclick|adsystem|safeframe/i.test(f.src+f.id)&&f.offsetHeight>30).length"),flush=True)
    e.done()
def memory(x):
    c=B.check; B.P['/heavy']='<title>Heavy</title><input id=i style="position:fixed;left:0;top:0;width:300px;height:60px"><script>i.addEventListener("input",()=>fetch("/typed"));window.k=[];for(let n=0;n<30;n++)k.push(new Uint8Array(8<<20).fill(n+1))</script>'
    e=B.Igris(x); live=lambda i:next(p['live'] for p in e.dump()['pages'] if p['id']==i); f="window.R=9;fetch('https://cdn.jsdelivr.net/npm/prebid.js@latest/dist/prebid.js',{mode:'no-cors',cache:'no-store'}).then(()=>R=1,()=>R=0)"
    e.open('/heavy'); typed=e.pg()['id']; n=len(B.seen); e.type()
    while not any(q[1]=='/typed' for q in B.seen[n:]): e.type(); time.sleep(.3)
    e.open('/c'); light=e.dump()['active']; e.open('/heavy'); heavy=e.dump()['active']; e.open('/d'); e.wait(lambda:not live(heavy),12); c('heavy hidden page sleeps, light one still runs',live(light)); c('heavy page with typed text is kept',live(typed)); d=e.dump(); c('saving is counted from the page that was measured',d['rested']>=200 and d['saving']==d['rested']*100//(d['mem']+d['rested']) and e.wait(lambda:'saving' in e.dump()['status'],6),(d['mem'],d['rested'],d['saving'],d['status']))
    e.t('select %d'%heavy); e.wait(lambda:live(heavy),6); c('sleeping page comes back',True); u=B.u; u.ShowWindow(e.h,6); c('page slows down while minimised',e.wait(lambda:next(p['lean'] for p in e.dump()['pages'] if p['id']==heavy),4)); u.ShowWindow(e.h,4); time.sleep(.6); c('and speeds up again',not next(p['lean'] for p in e.dump()['pages'] if p['id']==heavy)); e.done()
    e=B.Igris(x); e.open('/c'); e.t('new'); e.wait(lambda:not any(p['live'] for p in e.dump()['pages']),20); e.wait(lambda:e.dump()['renderers']==0 and e.dump()['mem']<20,15); c('engine shuts down when everything sleeps',True,e.dump()['mem'])
    e.open('/d'); e.wait(lambda:e.dump()['shield'],8); e.js(f); time.sleep(2); c('ad list blocks after the engine restarts',e.js('R')==0); e.t('block'); time.sleep(1.5); e.js(f); time.sleep(2); c('per-site switch works after the engine restarts',e.js('R')==1); e.done()
def popads(x):
    c=B.check; btn='<button style="position:fixed;left:0;top:0;width:300px;height:60px" onclick=\'%s\'>x</button>'
    B.P['/popad']='<title>Popad</title>'+btn%'window.n=(window.n||0)+1;window.r=window.open("https://popads.net/x")'
    B.P['/link']='<title>Link</title><a target=_blank href="/d" style="position:fixed;left:0;top:0;width:300px;height:60px">x</a>'
    B.P['/jump']='<title>Jump</title>stay<script>setTimeout(()=>location="https://popads.net/x",300)</script>'
    e=B.Igris(x,fast=False); n=lambda:len(e.dump()['pages']); e.open('/popad'); k=n(); e.click(); e.wait(lambda:e.js('window.n||0')==1,5,'click'); time.sleep(1); c('ad pop-up dropped, page keeps working',n()==k and e.pg()['title']=='Popad' and e.js('1+1')==2)
    e.open('/link'); k=n(); e.click(); c('ordinary new-window link still opens',e.wait(lambda:n()==k+1,5))
    e.open('/jump'); time.sleep(1.5); c('automatic jump to an ad site dropped, page stays',e.pg()['url'].endswith('/jump') and not e.pg()['loading'] and e.js('document.title')=='Jump','ad window' in e.logs())
    t=time.time(); e.t('open https://192.0.2.1/'); e.wait(lambda:"isn't answering" in (e.dump()['bar'] or ''),11,'slow bar'); c('silent site is explained',True,time.time()-t); e.t('yes'); c('Stop stops it',e.wait(lambda:not e.pg()['loading'] and not e.dump()['bar'],4))
    e.open('/c'); c('no leftover message on the next page',not e.dump()['bar']); e.done()
def scam(x):
    e=B.Igris(x,fast=False); u='https://demo.smartscreen.msft.net/phishingdemo.html'; e.t('open '+u); time.sleep(6); p=e.pg(); print('phishing test page:',p['title'],'|',p['url'],'|',e.js('document.body.innerText.slice(0,160)'),flush=True); e.done()
def web(x):
    c=B.check; e=B.Igris(x,fast=False); e.t('type 1'); time.sleep(.3); e.t('type 127.0.0.1:%d/a?utm_source=x&k=1&fbclid=2'%B.PORT); time.sleep(1.2); u=B.u; u.SendMessageW(e.h,6,0,None); u.SendMessageW(e.h,0x111,(0x200<<16)|1,B.C.c_void_p(u.GetDlgItem(e.h,1))); time.sleep(.2); c('half-typed address survives switching apps',e.dump()['address'].startswith('127.0.0.1:%d/a?utm'%B.PORT),e.dump()['address']); u.SendMessageW(e.h,6,1,None); c('engine starts while typing','spare ready' in e.logs()); t=time.time(); e.t('enter'); e.wait(lambda:'content loading' in e.logs()); print(f'     Enter to page showing: {1000*(time.time()-t):.0f} ms'); time.sleep(.5)
    c('ad list loaded',e.dump()['shield']); c('tracking codes removed from links',e.pg()['url'].endswith('/a?k=1'),e.pg()['url'])
    e.open('/c'); f="window.R=9;fetch('https://cdn.jsdelivr.net/npm/prebid.js@latest/dist/prebid.js',{mode:'no-cors',cache:'no-store'}).then(()=>R=1,()=>R=0)"; e.js(f); time.sleep(2); c('ad list blocks',e.js('R')==0)
    e.t('block'); time.sleep(1.5); e.js(f); time.sleep(2); c('per-site switch turns the ad list off',e.js('R')==1); e.t('block'); time.sleep(1.5); e.js(f); time.sleep(2); c('and back on',e.js('R')==0)
    L='http://localhost:%d'%B.PORT; at=lambda u:e.wait(lambda:e.pg()['url']==u and not e.pg()['loading'],8,u)
    e.t('block'); time.sleep(1.2)
    for n in range(3):
        e.js("location.href='%s/d'"%L); c(f'link from an unblocked site opens, blocking back on ({n+1})',at(L+'/d') and e.wait(lambda:e.dump()['blocking']==3)); e.js("location.href='%s/c'"%B.H); c(f'link to the unblocked site opens, blocking off ({n+1})',at(B.H+'/c') and e.wait(lambda:e.dump()['blocking']==0))
    e.open('/post'); e.click(); c('form results survive a switch',e.wait(lambda:e.pg()['title']=='Result' and e.pg()['post'])); c('form sent once',sum(m=='POST' for m,_,_ in B.seen)==1); e.open('/c'); e.t('block'); time.sleep(1)
    u=B.u; box=B.C.c_void_p(u.GetDlgItem(e.h,1)); e.open('/c'); e.t('type half'); time.sleep(.3); u.SendMessageW(e.h,6,0,None); u.SendMessageW(e.h,0x111,(0x200<<16)|1,box); e.open('/d'); time.sleep(.3); c('address follows a page opened while away',e.dump()['address'].endswith('/d'),e.dump()['address'])
    u.SendMessageW(e.h,6,1,None); time.sleep(.3); e.open('/c'); time.sleep(.3); c('and after coming back',e.dump()['address'].endswith('/c'),e.dump()['address']); e.js("location.href='/d'"); time.sleep(1); c('and when a link is followed',e.dump()['address'].endswith('/d'),e.dump()['address'])
    e.t('open http://example.com/'); c('http address opens securely',e.wait(lambda:e.pg()['url']=='https://example.com/' and not e.pg()['loading']) and e.dump()['bar'] is None)
    t=time.time(); e.t('open http://192.0.2.1/'); e.wait(lambda:'no secure connection' in (e.dump()['bar'] or ''),8,'silent site'); c('a secure address that never answers gives up in time',time.time()-t<6,time.time()-t); e.open('/c')  # an address reserved for examples: nothing answers
    e.t('open http://http.badssl.com/'); e.wait(lambda:'no secure connection' in (e.dump()['bar'] or ''),12,'insecure bar'); c('insecure-only site is held back',not e.js('location.href').startswith('http')); e.t('yes'); c('opens only when allowed',e.wait(lambda:e.pg()['url'].startswith('http://http.badssl.com') and not e.pg()['loading'] and e.pg()['title']=='http.badssl.com')); e.done()
    f=B.Igris(x,d=e.d,fast=False); time.sleep(2.5); c('ad list survives a restart',f.dump()['shield'])
    import glob; p=glob.glob(e.d+'/Shield-*/rules.json')[0]; f.t('go '+B.H+'/c'); time.sleep(.5); f.close(); time.sleep(1); open(p,'w').write('[]'); g=B.Igris(x,d=e.d,fast=False); time.sleep(2.5); c('tampered ad list is repaired',len(open(p).read())>1000 and g.dump()['shield']); g.t('open '+B.H+'/d'); time.sleep(1); g.js("window.R=9;fetch('https://cdn.jsdelivr.net/npm/prebid.js@latest/dist/prebid.js',{mode:'no-cors',cache:'no-store'}).then(()=>R=1,()=>R=0)"); time.sleep(2); c('and blocks again',g.js('R')==0)
if __name__=='__main__':
    for g in sys.argv[2:] or ['start','ads','scam','web','memory','popads']:
        try: globals()[g](B.os.path.abspath(sys.argv[1]))
        except Exception as z: print('FAIL',g,str(z)[:500],flush=True)
    for e in B.Igris.all: e.p.poll() is None and B.subprocess.run(['taskkill','/F','/T','/PID',str(e.p.pid)],capture_output=True)
    B.os._exit(0)
