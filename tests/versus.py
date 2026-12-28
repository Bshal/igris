# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Igris next to the other browsers on this PC: same sites, same yardstick, a fresh profile each.
Usage: versus.py igris.exe memory|start [igris chrome edge brave]
memory: private memory of every process the browser started, 14 heavy sites open, measured 45 s after the last one. start: click to first page drawn, middle of 5."""
import http.server,os,statistics,subprocess,sys,tempfile,threading,time
P=os.environ.get('ProgramFiles',''); X=os.environ.get('ProgramFiles(x86)','')
EXE={'igris':os.path.abspath(sys.argv[1]),'chrome':P+r'\Google\Chrome\Application\chrome.exe','edge':X+r'\Microsoft\Edge\Application\msedge.exe','brave':P+r'\BraveSoftware\Brave-Browser\Application\brave.exe'}
# the last ones stay awake in Igris, so four heavy ones come last
U=["https://www.youtube.com/watch?v=aqz-KE-bpKQ","https://www.booking.com/","https://www.cnn.com/","https://www.theguardian.com/international","https://www.theverge.com/","https://www.espn.com/","https://www.amazon.com/","https://www.twitch.tv/","https://www.pinterest.com/ideas/","https://open.spotify.com/","https://www.ebay.com/","https://www.reddit.com/r/programming/","https://www.figma.com/","https://www.google.com/maps/@48.86,2.35,12z"]
def cmd(b,d,u): return [EXE[b],'--data',d,u] if b=='igris' else [EXE[b],f'--user-data-dir={d}','--no-first-run','--no-default-browser-check','--disable-features=msEdgeFirstRunExperience' if b=='edge' else '--no-first-run',u]
def run(b,d,u): return subprocess.Popen(cmd(b,d,u),stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
def ps(s): return subprocess.run(['powershell','-NoProfile','-Command',s],capture_output=True,text=True).stdout.split()
def mine(d,root): return f"Get-CimInstance Win32_Process | ? {{ $_.ProcessId -eq {root} -or ($_.Name -in 'chrome.exe','msedge.exe','brave.exe','msedgewebview2.exe' -and $_.CommandLine -like '*{os.path.basename(d)}*') }}"
def stop(p): subprocess.run(['taskkill','/F','/T','/PID',str(p.pid)],capture_output=True)
def memory(b):
    d=tempfile.mkdtemp(prefix=b+'v'); p=run(b,d,U[0]); time.sleep(3)
    for u in U[1:]: run(b,d,u); time.sleep(3.5)
    time.sleep(45); n,m=ps(f"$m=0;$n=0; {mine(d,p.pid)} | % {{ $n++; $m+=$_.PrivatePageCount }}; \"$n $m\""); stop(p); print(f'{b:<8}{int(m)/2**20:>6.0f} MB  {n:>3} processes',flush=True)
def start(b):
    hit=threading.Event()
    class H(http.server.BaseHTTPRequestHandler):
        def log_message(s,*a): pass
        def do_GET(s):
            if s.path=='/drawn': hit.set()
            t=b"<h1>hi</h1><script>requestAnimationFrame(()=>requestAnimationFrame(()=>fetch('/drawn')))</script>"; s.send_response(200); s.send_header('Content-Type','text/html'); s.send_header('Content-Length',str(len(t))); s.end_headers(); s.wfile.write(t)
    srv=http.server.ThreadingHTTPServer(('127.0.0.1',0),H); threading.Thread(target=srv.serve_forever,daemon=True).start()
    d=tempfile.mkdtemp(prefix=b+'s'); r=[]
    for i in range(6): # the first run makes the profile and is not counted
        hit.clear(); t=time.perf_counter(); p=run(b,d,f'http://127.0.0.1:{srv.server_port}/'); ok=hit.wait(20); t=time.perf_counter()-t
        if i and ok: r.append(t)
        time.sleep(1); subprocess.run(['taskkill','/T','/PID',str(p.pid)],capture_output=True)
        try: p.wait(4)
        except subprocess.TimeoutExpired: stop(p)
        time.sleep(.7)
    print(f'{b:<8}{1000*statistics.median(r):>6.0f} ms  ({len(r)} of 5; {1000*min(r):.0f} to {1000*max(r):.0f})' if r else f'{b:<8}never drew the page',flush=True)
for b in sys.argv[3:] or list(EXE):
    if os.path.exists(EXE[b]): globals()[sys.argv[2]](b)
