# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Installs, updates and removes Igris in a folder of its own, by pressing the real buttons. Usage: setup.py igris.exe [folder for pictures]"""
import browser as B, ctypes as C, ctypes.wintypes as W, os, shutil, subprocess, sys, tempfile, time, winreg as R
u=B.u; check=B.check; T=os.path.realpath(tempfile.mkdtemp(prefix='igriss')); X=os.path.abspath(sys.argv[1]); EXE=T+r'\Programs\Igris\Igris.exe'
ENV={**os.environ,'IGRIS_SETUP':T,'IGRIS_FAST':'1'}; UN=r'Software\Microsoft\Windows\CurrentVersion\Uninstall\Igris-test'
for d in ('Desktop','Start','Downloads'): os.makedirs(T+'/'+d)
DL=T+r'\Downloads\Igris.exe'; shutil.copy(X,DL); u.FindWindowW.restype=W.HWND; u.GetDlgItem.restype=W.HWND
def run(x=DL,*a,**e): return subprocess.Popen([x,*a],env={**ENV,**e})
def until(f,s=20):
    t=time.time()
    while time.time()-t<s:
        v=f()
        if v: return v
        time.sleep(.05)
def win():
    def f(): h=u.FindWindowW('IgrisSetup',None); return h if h and u.IsWindowVisible(h) else None
    return until(f)
def text(h): b=C.create_unicode_buffer(200); u.GetWindowTextW(h,b,200); return b.value
def btn(h,i): b=u.GetDlgItem(h,i); return text(b) if u.IsWindowVisible(b) else ''
def press(h,i): u.PostMessageW(u.GetDlgItem(h,i),0xF5,0,0)
def reg(n):
    try: return R.QueryValueEx(R.OpenKey(R.HKEY_CURRENT_USER,UN),n)[0]
    except OSError: return None
def browser():
    f=[]
    def cb(h,_):
        c=C.create_unicode_buffer(64); u.GetClassNameW(h,c,64); p=W.DWORD(); u.GetWindowThreadProcessId(h,C.byref(p))
        if c.value.startswith('Igris') and c.value not in ('IgrisSetup','IgrisSuggest') and u.IsWindowVisible(h) and path(p.value).lower().startswith(T.lower()): f.append((h,p.value))
        return True
    u.EnumWindows(C.WINFUNCTYPE(C.c_bool,W.HWND,W.LPARAM)(cb),0); return f[0] if f else None
def path(pid):
    k=C.windll.kernel32; k.OpenProcess.restype=W.HANDLE; h=k.OpenProcess(0x1000,False,pid); b=C.create_unicode_buffer(600); n=W.DWORD(600); h and k.QueryFullProcessImageNameW(W.HANDLE(h),0,b,C.byref(n)); h and k.CloseHandle(W.HANDLE(h)); return b.value
def shut(): b=browser(); b and u.PostMessageW(b[0],0x10,0,0); until(lambda:not browser()); time.sleep(1.5)
def target(l): return subprocess.run(['powershell','-NoProfile','-Command',f"(New-Object -ComObject WScript.Shell).CreateShortcut('{l}').TargetPath"],capture_output=True,text=True).stdout.strip()
def shot(h,n):
    if len(sys.argv)<3: return
    from PIL import ImageGrab; u.SetWindowPos(h,-1,0,0,0,0,3); time.sleep(.15); r=W.RECT(); C.windll.dwmapi.DwmGetWindowAttribute(h,9,C.byref(r),16); ImageGrab.grab((r.left,r.top,r.right,r.bottom)).save(f'{sys.argv[2]}/{n}.png')
def data(): return T+'/Igris'
def test():
    p=run(); h=win(); time.sleep(1.2); check('a downloaded Igris offers to install itself',btn(h,1)=='Install' and btn(h,3)=='Add a desktop icon',(btn(h,1),btn(h,3))); shot(h,'1-offer')
    check('nothing is touched before the click',not os.path.exists(EXE) and reg('DisplayName') is None and not os.path.exists(data())); press(h,1); time.sleep(.75); shot(h,'2-progress')
    u.PostMessageW(h,0x10,0,0); check('ends with Open Igris',until(lambda:btn(h,1)=='Open Igris',10)); time.sleep(.3); shot(h,'3-ready')
    D,M=T+r'\Desktop\Igris.lnk',T+r'\Start\Igris.lnk'; check('the program is in its folder',open(EXE,'rb').read()==open(X,'rb').read()); check('desktop icon and Start menu entry open it',target(D).lower()==EXE.lower()==target(M).lower(),(target(D),target(M)))
    check('listed in Windows apps',reg('DisplayName')=='Igris' and reg('UninstallString')==f'"{EXE}" --uninstall' and reg('Publisher')=='Bishal Chettri',reg('UninstallString')); press(h,1); b=until(browser); check('opens the installed Igris',b and path(b[1]).lower()==EXE.lower(),b); check('setup is gone',until(lambda:p.poll() is not None))
    q=run(); check('opening the download again just shows Igris',until(lambda:q.poll() is not None) is not None and not u.FindWindowW('IgrisSetup',None) and browser()); shut()
    R.SetValueEx(R.OpenKey(R.HKEY_CURRENT_USER,UN,0,R.KEY_SET_VALUE),'DisplayVersion',0,R.REG_SZ,'0.1.0'); r=run(EXE); until(browser); os.remove(D)
    q=run(); h=win(); check('a newer download offers to update',btn(h,1)=='Update' and btn(h,3)=='',(btn(h,1),btn(h,3))); press(h,1); check('updates while Igris is open',until(lambda:btn(h,1)=='Open Igris',10) and reg('DisplayVersion')!='0.1.0',reg('DisplayVersion')); check('and does not bring back a deleted icon',not os.path.exists(D)); press(h,1); until(lambda:q.poll() is not None); time.sleep(2); shut()
    subprocess.run(['powershell','-NoProfile','-Command',f"$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{D}');$s.TargetPath='C:\\Windows\\notepad.exe';$s.Save()"]); open(T+'/Programs/Igris/mine.txt','w').write('x')
    run(EXE); until(browser); time.sleep(1); run(EXE,'--uninstall'); h=win(); time.sleep(.8); check('uninstall asks first and keeps pages by default',btn(h,1)=='Remove' and u.SendMessageW(u.GetDlgItem(h,3),0xF0,0,0)==0); shot(h,'4-remove'); press(h,1)
    check('removes a running Igris',until(lambda:btn(h,1)=='Close',45),btn(h,1)); check('program, Start entry and list entry are gone',not os.path.exists(EXE) and not os.path.exists(M) and reg('DisplayName') is None); check("other people's files and shortcuts stay",os.path.exists(D) and os.path.exists(T+'/Programs/Igris/mine.txt')); check('pages are kept',os.path.exists(data()+'/igris.db') or len(os.listdir(data()))>0); press(h,1); until(lambda:not u.FindWindowW('IgrisSetup',None))
    os.remove(D); os.remove(T+'/Programs/Igris/mine.txt'); p=run(); h=win(); u.SendMessageW(u.GetDlgItem(h,3),0xF1,0,0); press(h,1); until(lambda:btn(h,1)=='Open Igris',10); check('no desktop icon when unticked',os.path.exists(EXE) and not os.path.exists(D)); u.PostMessageW(h,0x10,0,0); until(lambda:p.poll() is not None)
    run(EXE,'--uninstall'); h=win(); u.SendMessageW(u.GetDlgItem(h,3),0xF1,1,0); press(h,1); check('deletes everything when asked',until(lambda:btn(h,1)=='Close',45) and not os.path.exists(data()) and not os.path.exists(T+'/Programs/Igris'),os.listdir(T)); press(h,1); until(lambda:not u.FindWindowW('IgrisSetup',None))
    p=run(); h=win(); press(h,2); b=until(browser); check('runs without installing',b and path(b[1]).lower()==DL.lower() and not os.path.exists(EXE)); shut(); p=run(); check('and does not ask again',until(browser) and not u.FindWindowW('IgrisSetup',None)); shut()
    os.rename(DL,DL+'2.exe'); p=run(DL+'2.exe'); h=win(); F=T+'/Programs/Igris'; open(F,'w').close(); press(h,1); check('a copy that fails says so and can be tried again',until(lambda:btn(h,1)=='Try again',10)); shot(h,'5-failed'); os.remove(F); press(h,1); check('and then works',until(lambda:btn(h,1)=='Open Igris',10)); u.PostMessageW(h,0x10,0,0); until(lambda:p.poll() is not None)
try: test()
except Exception as z: B.ok[1]+=1; print('FAIL stopped:',repr(z)[:600],flush=True)
subprocess.run(['powershell','-NoProfile','-Command',f"Get-Process | ? {{ $_.Path -like '{T}*' }} | Stop-Process -Force"],capture_output=True)
for k in (UN,r'Software\Igris-test'):
    try: R.DeleteKey(R.HKEY_CURRENT_USER,k)
    except OSError: pass
time.sleep(1); shutil.rmtree(T,ignore_errors=True); print(f'{B.ok[0]} passed, {B.ok[1]} failed',flush=True); os._exit(B.ok[1]>0)
