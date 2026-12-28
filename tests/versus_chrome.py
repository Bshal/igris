# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Same sites, same machine, same yardstick: private memory of every process each browser started. Usage: versus_chrome.py igris.exe"""
import subprocess,sys,tempfile,time,json,ctypes as C
U=["https://en.wikipedia.org/wiki/Web_browser","https://github.com/servo/servo","https://www.youtube.com/","https://www.bbc.com/news","https://www.theguardian.com/international","https://stackoverflow.com/questions","https://developer.mozilla.org/en-US/docs/Web/HTML","https://news.ycombinator.com/","https://www.reddit.com/r/programming/","https://www.rust-lang.org/"]
def procs(tag,root):
    o=subprocess.run(['powershell','-NoProfile','-Command',f"$a=Get-CimInstance Win32_Process | ? {{ $_.ProcessId -eq {root} -or ($_.Name -in 'chrome.exe','msedgewebview2.exe' -and $_.CommandLine -like '*{tag}*') }}; $c=0;$m=0;$n=0; foreach($p in $a){{ $n++; $m+=$p.PrivatePageCount; $c+=$p.KernelModeTime+$p.UserModeTime }}; \"$n $m $c\""],capture_output=True,text=True).stdout.split(); return int(o[0]),int(o[1])/2**20,int(o[2])/1e7
def free(): 
    class M(C.Structure): _fields_=[('l',C.c_ulong),('p',C.c_ulong)]+[(x,C.c_ulonglong) for x in 'abcdefg']
    m=M(); m.l=C.sizeof(m); C.windll.kernel32.GlobalMemoryStatusEx(C.byref(m)); return m.b/2**30
def report(n,tag,p,opened):
    a=procs(tag,p.pid); time.sleep(8); b=procs(tag,p.pid); print(f'{n:<28}{b[0]:>3} processes {b[1]:>6.0f} MB private   idle CPU {100*(b[2]-a[2])/8:>5.1f}% of one core   (free RAM {free():.1f} GB)',flush=True)
def igris():
    d=tempfile.mkdtemp(prefix='igrisv'); tag=d.split('\\')[-1]; t=time.time(); p=subprocess.Popen([sys.argv[1],'--data',d,U[0]]); time.sleep(3)
    for x in U[1:]: subprocess.run([sys.argv[1],'--data',d,x]); time.sleep(2.2)
    time.sleep(16); report('Igris (default, 4 running)',tag,p,t); subprocess.run(['taskkill','/F','/T','/PID',str(p.pid)],capture_output=True)
def chrome():
    d=tempfile.mkdtemp(prefix='chrv'); tag=d.split('\\')[-1]; p=subprocess.Popen([r'C:\Program Files\Google\Chrome\Application\chrome.exe',f'--user-data-dir={d}','--no-first-run','--no-default-browser-check',U[0]],stderr=subprocess.DEVNULL); time.sleep(3)
    for x in U[1:]: subprocess.run([r'C:\Program Files\Google\Chrome\Application\chrome.exe',f'--user-data-dir={d}',x],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); time.sleep(2.2)
    time.sleep(16); report('Chrome (fresh profile)',tag,p,t:=0); subprocess.run(['taskkill','/F','/T','/PID',str(p.pid)],capture_output=True)
for f in sys.argv[2:] or ['igris','chrome']: globals()[f]()
