// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Everything that talks to the web engine. Handlers never touch app state: they copy what they need and queue an event.
use crate::{
    post,
    safeurl::{Danger, SafeUrl},
    Ev,
};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{w, Interface, Result, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, RECT};

pub enum WebEv {
    NavStart { uri: String },
    Insecure(String, bool),
    Switch(String),
    Doc { post: bool },
    Loading,
    Source(String),
    Title(String),
    Hist { back: bool, fwd: bool },
    Done { ok: bool, cancelled: bool, dns: bool, cert: bool },
    NewWin(NewWin),
    Ad,
    CloseReq,
    Perm(PermReq),
    Capture,
    Download(i32),
    Held(DlReq),
    Saved(String),
    Virus(String),
    Opener,
    Awake,
    Failed { browser: bool },
    Audio(bool),
    Full(bool),
    Icon(Vec<u8>),
    Focus,
    Frame(ICoreWebView2Frame),
}
pub struct NewWin {
    pub uri: String,
    pub popup: bool,
    pub args: ICoreWebView2NewWindowRequestedEventArgs,
    pub def: ICoreWebView2Deferral,
}
pub struct PermReq {
    pub origin: String,
    pub what: &'static str,
    pub sensitive: bool,
    pub args: ICoreWebView2PermissionRequestedEventArgs,
    pub def: ICoreWebView2Deferral,
}
impl PermReq {
    pub fn answer(self, allow: bool) {
        unsafe {
            let _ = self.args.SetState(if allow {
                COREWEBVIEW2_PERMISSION_STATE_ALLOW
            } else {
                COREWEBVIEW2_PERMISSION_STATE_DENY
            });
            let _ = self.def.Complete();
        }
    }
}
/// A program waiting to be downloaded. It is dropped unless the person says yes.
pub struct DlReq {
    pub name: String,
    pub host: String,
    pub disguised: bool,
    page: i64,
    gen: u32,
    args: ICoreWebView2DownloadStartingEventArgs,
    def: ICoreWebView2Deferral,
}
impl DlReq {
    pub fn answer(self, allow: bool) {
        unsafe {
            if allow {
                if let Ok(op) = self.args.DownloadOperation() {
                    track(op, self.name, self.page, self.gen);
                }
            } else {
                let _ = self.args.SetCancel(true);
            }
            let _ = self.def.Complete();
        }
    }
}

struct Down {
    page: i64,
    gen: u32,
    name: String,
    op: ICoreWebView2DownloadOperation,
    gone: u8,
}
thread_local! { static DOWNS: std::cell::RefCell<Vec<Down>> = const { std::cell::RefCell::new(vec![]) }; }
fn state(op: &ICoreWebView2DownloadOperation) -> COREWEBVIEW2_DOWNLOAD_STATE {
    let mut s = COREWEBVIEW2_DOWNLOAD_STATE::default();
    unsafe {
        let _ = op.State(&mut s);
    }
    s
}
/// Count a download for as long as it is really running, through pauses and resumes, so its page is never put to sleep under it.
fn track(op: ICoreWebView2DownloadOperation, name: String, page: i64, gen: u32) {
    let q = move |ev| post(Ev::Web { page, gen, ev });
    q(WebEv::Download(1));
    let mut on = true;
    let n = name.clone();
    let mut t = 0;
    unsafe {
        let _ = op.add_StateChanged(
            &StateChangedEventHandler::create(Box::new(move |o, _| {
                let Some(o) = o else { return Ok(()) };
                let s = state(&o);
                let now = s == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
                if now != on {
                    on = now;
                    q(WebEv::Download(if now { 1 } else { -1 }));
                }
                let mut why = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
                let _ = o.InterruptReason(&mut why);
                #[cfg(feature = "testing")]
                crate::app::log(&format!("download {} {} {n}", s.0, why.0));
                if s == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                    q(WebEv::Saved(n.clone()))
                } else if [
                    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS,
                    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY,
                    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED,
                ]
                .contains(&why)
                {
                    q(WebEv::Virus(n.clone()))
                }
                Ok(())
            })),
            &mut t,
        );
    }
    DOWNS.with_borrow_mut(|d| d.push(Down { page, gen, name, op, gone: 0 }));
}
/// Windows' virus scanner removes a dangerous file before the engine calls it finished, and the engine then waits for good. Notice that every byte arrived but the file is gone.
pub fn check_downloads() {
    let mut lost = vec![];
    DOWNS.with_borrow_mut(|d| {
        d.retain_mut(|x| unsafe {
            let s = state(&x.op);
            if s != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                return s != COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED;
            }
            let (mut got, mut all) = (0i64, 0i64);
            let _ = x.op.BytesReceived(&mut got);
            let _ = x.op.TotalBytesToReceive(&mut all);
            let path = std::path::PathBuf::from(text(|p| x.op.ResultFilePath(p)));
            let there = path.exists()
                || path
                    .parent()
                    .and_then(|p| std::fs::read_dir(p).ok())
                    .is_none_or(|l| l.flatten().any(|f| f.path().extension().is_some_and(|e| e == "crdownload")));
            x.gone = if got > 0 && got >= all && !there { x.gone + 1 } else { 0 };
            if x.gone < 2 {
                return true;
            }
            lost.push((x.op.clone(), x.page, x.gen, x.name.clone()));
            false
        })
    }); // cancelled outside the borrow: it calls back
    for (op, page, gen, n) in lost {
        unsafe {
            let _ = op.Cancel();
        }
        post(Ev::Web { page, gen, ev: WebEv::Virus(n) });
    }
}

/// Runs in every frame. Remembers fields the person typed in and files they handed over, so a page holding something unsaved is never closed.
/// Search boxes don't count. Nothing is sent anywhere: the browser asks before closing, and gets a sum of
/// 1 = a field still holds typed text, 2 = typed in the last 10 minutes, 4 = given a file in the last 30 (it may be uploading), 8 = the page itself says it isn't saved.
const GUARD: &str = r#"(()=>{const S=new Set;let last=0,file=0;const on=e=>{if(!e.isTrusted)return;const t=e.composedPath()[0];if(!t||!t.isConnected)return;
const y=(t.type||'').toLowerCase(),r=(t.getAttribute&&t.getAttribute('role')||'').toLowerCase();if(y==='file'){if(t.files&&t.files.length)file=Date.now();return}
if(y==='search'||r==='searchbox'||r==='combobox')return;if((y==='checkbox'||y==='radio'||t.tagName==='SELECT')&&!t.form)return;S.add(t);last=Date.now()};
const give=e=>{const d=e.dataTransfer||e.clipboardData;if(e.isTrusted&&d&&d.files&&d.files.length)file=Date.now()};
addEventListener('input',on,true);addEventListener('change',on,true);addEventListener('drop',give,true);addEventListener('paste',give,true);
const f=L=>{for(const t of S)if(!t.isConnected)S.delete(t);let n=[...S].some(t=>'value'in t?t.value!=='':(t.textContent||'').trim()!=='')?1:0;if(Date.now()-last<6e5)n|=2;if(Date.now()-file<18e5)n|=4;
if(L&&navigator.userActivation&&navigator.userActivation.hasBeenActive)try{const e=document.createEvent('BeforeUnloadEvent');e.initEvent('beforeunload',false,true);dispatchEvent(e);if(e.defaultPrevented||e.returnValue)n|=8}catch(x){}
const walk=w=>{for(let i=0;i<w.length&&i<40;i++)try{const d=w[i].document,b=d.body;if(b&&(d.designMode==='on'||b.isContentEditable||b.querySelector('[contenteditable=true],[contenteditable=""]'))&&b.textContent.trim())n|=1;walk(w[i])}catch(x){}};walk(window);return n};
try{Object.defineProperty(window,'__igris',{value:f})}catch(e){}
try{Object.defineProperty(Navigator.prototype,'globalPrivacyControl',{get:()=>true,configurable:true,enumerable:true})}catch(e){}})()"#;
/// `leaving`: the page is about to be closed, so let it object the way it would in any browser.
pub fn ask_main(leaving: bool) -> String {
    format!("({{k:window.__igris?window.__igris({leaving}):null,x:scrollX,y:scrollY}})")
}
pub fn ask_frame(leaving: bool) -> String {
    format!("(()=>{{const b=document.body;return(window.__igris?window.__igris({leaving}):0)|(b&&(document.designMode==='on'||b.isContentEditable)&&b.textContent.trim()?1:0)}})()")
}
/// Put the page back where it was, waiting for late content, and giving up as soon as the person scrolls.
pub fn scroll_js(x: f64, y: f64) -> String {
    format!("(()=>{{let n=0,s=0;const q=()=>s=1;for(const e of['wheel','keydown','pointerdown','touchstart'])addEventListener(e,q,{{once:true,passive:true}});const f=()=>{{if(s||n++>40)return;scrollTo({{left:{x},top:{y},behavior:'instant'}});if(Math.abs(scrollY-{y})>2)setTimeout(f,100)}};f()}})()")
}

pub fn text(f: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut p = PWSTR::null();
    if f(&mut p).is_ok() && !p.is_null() {
        take_pwstr(p)
    } else {
        String::new()
    }
}
pub fn flag(f: impl FnOnce(*mut BOOL) -> Result<()>) -> bool {
    let mut b = BOOL(0);
    f(&mut b).is_ok() && b.as_bool()
}

pub fn create_env(dir: &std::path::Path) -> Result<()> {
    unsafe {
        let o = CoreWebView2EnvironmentOptions::default();
        o.set_are_browser_extensions_enabled(true); // only for our own ad list; there is no way to add others
        o.set_is_custom_crash_reporting_enabled(true); // crash dumps stay on this PC
        let o: ICoreWebView2EnvironmentOptions = o.into();
        let h = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|r, e| {
            let e = r.ok().and(e);
            if let Some(e) = e.as_ref().and_then(|e| e.cast::<ICoreWebView2Environment>().ok()) {
                let mut t = 0;
                let _ = e.add_NewBrowserVersionAvailable(
                    &NewBrowserVersionAvailableEventHandler::create(Box::new(|_, _| {
                        post(Ev::EngineUpdate);
                        Ok(())
                    })),
                    &mut t,
                );
            }
            post(Ev::EnvReady(e));
            Ok(())
        }));
        CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &HSTRING::from(dir), &o, &h)
    }
}
pub fn create_view(env: &ICoreWebView2Environment, hwnd: HWND, page: i64, gen: u32) -> Result<()> {
    unsafe {
        env.CreateCoreWebView2Controller(
            hwnd,
            &CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |r, c| {
                post(Ev::ViewReady { page, gen, ctl: r.ok().and(c) });
                Ok(())
            })),
        )
    }
}

fn hook_frame(f: &ICoreWebView2Frame, page: i64, gen: u32) {
    // The engine credits a frame's request to the page around it, so a prompt would name the wrong site. Frames are refused.
    if let Ok(f3) = f.cast::<ICoreWebView2Frame3>() {
        unsafe {
            let mut t = 0;
            let _ = f3.add_PermissionRequested(
                &FramePermissionRequestedEventHandler::create(Box::new(move |_, a| {
                    if let Some(a) = a {
                        a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                        if let Ok(a3) = a.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
                            a3.SetSavesInProfile(false)?;
                        }
                        a.SetHandled(true)?;
                    }
                    Ok(())
                })),
                &mut t,
            );
        }
    }
    if let Ok(f7) = f.cast::<ICoreWebView2Frame7>() {
        unsafe {
            let mut t = 0;
            let _ = f7.add_FrameCreated(
                &FrameChildFrameCreatedEventHandler::create(Box::new(move |_, a| {
                    if let Some(f) = a.and_then(|a| a.Frame().ok()) {
                        hook_frame(&f, page, gen);
                    }
                    Ok(())
                })),
                &mut t,
            );
        }
    }
    post(Ev::Web { page, gen, ev: WebEv::Frame(f.clone()) });
}

pub fn hook(
    ctl: &ICoreWebView2Controller,
    web: &ICoreWebView2,
    page: i64,
    gen: u32,
    passwords: bool,
    child: bool,
) -> Result<()> {
    unsafe {
        let q = move |ev| post(Ev::Web { page, gen, ev });
        macro_rules! on {
            ($o:expr, $add:ident, $h:ident, $f:expr) => {{
                let mut t = 0i64;
                $o.$add(&$h::create(Box::new($f)), &mut t)?;
            }};
        }
        let st = web.Settings()?;
        st.SetIsWebMessageEnabled(false)?;
        st.SetAreHostObjectsAllowed(false)?;
        st.cast::<ICoreWebView2Settings4>()?.SetIsPasswordAutosaveEnabled(passwords)?;
        if let Ok(s8) = st.cast::<ICoreWebView2Settings8>() {
            s8.SetIsReputationCheckingRequired(true)?;
        } // Microsoft SmartScreen: known scam and malware addresses and downloads
        web.AddScriptToExecuteOnDocumentCreated(
            &HSTRING::from(GUARD),
            &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(()))),
        )?;

        on!(web, add_NavigationStarting, NavigationStartingEventHandler, move |_, a| {
            let Some(a) = a else { return Ok(()) };
            let uri = text(|p| a.Uri(p));
            // A posted form can't be moved to another address without losing what was filled in.
            let form = a.RequestHeaders().is_ok_and(|h| flag(|p| h.Contains(w!("Content-Type"), p)));
            let ok = SafeUrl::parse(&uri).is_some()
                || uri.starts_with("about:blank")
                || uri.starts_with("blob:http")
                || crate::safeurl::other_app(&uri);
            // Unencrypted pages can be read or altered on the way. Try the secure address; the person decides if there is none.
            if crate::safeurl::pop_ad(&uri) && (!flag(|p| a.IsUserInitiated(p)) || flag(|p| a.IsRedirected(p))) {
                a.SetCancel(true)?;
                q(WebEv::Ad);
                return Ok(());
            }
            if ok
                && SafeUrl::parse(&uri).is_some_and(|u| crate::safeurl::insecure(u.as_str()))
                && !HTTP_OK.with_borrow(|h| h.contains(&crate::safeurl::host(&uri)))
            {
                a.SetCancel(true)?;
                q(WebEv::Insecure(uri, form));
            }
            // Blocking is set differently for this site: switch first, so the address is requested once, not twice.
            else if !child
                && !form
                && SHOWN.get() == page
                && BLOCKING.get().is_some_and(|b| {
                    SafeUrl::parse(&uri).is_some()
                        && b == EXEMPT.with_borrow(|x| x.contains(&crate::safeurl::host(&uri)))
                })
                && a.cast::<ICoreWebView2NavigationStartingEventArgs3>().is_ok_and(|a| {
                    let mut k = COREWEBVIEW2_NAVIGATION_KIND::default();
                    a.NavigationKind(&mut k).is_ok() && k == COREWEBVIEW2_NAVIGATION_KIND_NEW_DOCUMENT
                })
            {
                a.SetCancel(true)?;
                q(WebEv::Switch(uri));
            } else if ok && SafeUrl::parse(&uri).is_none() && crate::safeurl::other_app(&uri) {
            }
            // the engine asks before opening another app, below
            else if ok {
                q(WebEv::NavStart { uri })
            } else {
                a.SetCancel(true)?;
            }
            Ok(())
        });
        // Only page loads pass through here, not every request: cheap, and enough to spot form results and ask not to be tracked.
        web.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT)?;
        on!(web, add_WebResourceRequested, WebResourceRequestedEventHandler, move |_, a| {
            if let Some(r) = a.and_then(|a| a.Request().ok()) {
                let _ = r.Headers().and_then(|h| h.SetHeader(w!("Sec-GPC"), w!("1")));
                q(WebEv::Doc { post: text(|p| r.Method(p)) == "POST" });
            }
            Ok(())
        });
        on!(web, add_ContentLoading, ContentLoadingEventHandler, move |_, _| {
            q(WebEv::Loading);
            Ok(())
        });
        on!(web, add_SourceChanged, SourceChangedEventHandler, move |w, _| {
            if let Some(w) = w {
                q(WebEv::Source(text(|p| w.Source(p))))
            }
            Ok(())
        });
        on!(web, add_DocumentTitleChanged, DocumentTitleChangedEventHandler, move |w, _| {
            if let Some(w) = w {
                q(WebEv::Title(text(|p| w.DocumentTitle(p))))
            }
            Ok(())
        });
        on!(web, add_HistoryChanged, HistoryChangedEventHandler, move |w, _| {
            if let Some(w) = w {
                q(WebEv::Hist { back: flag(|p| w.CanGoBack(p)), fwd: flag(|p| w.CanGoForward(p)) })
            }
            Ok(())
        });
        on!(web, add_NavigationCompleted, NavigationCompletedEventHandler, move |_, a| {
            if let Some(a) = a {
                let mut st = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                let _ = a.WebErrorStatus(&mut st);
                q(WebEv::Done {
                    ok: flag(|p| a.IsSuccess(p)),
                    cancelled: st == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED,
                    dns: st == COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED
                        || st == COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED,
                    cert: (COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT.0
                        ..=COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID.0)
                        .contains(&st.0),
                })
            }
            Ok(())
        });
        on!(web, add_NewWindowRequested, NewWindowRequestedEventHandler, move |_, a| {
            let Some(a) = a else { return Ok(()) };
            a.SetHandled(true)?; // never an engine-made window outside our address bar
            if flag(|p| a.IsUserInitiated(p)) && !crate::safeurl::pop_ad(&text(|p| a.Uri(p))) {
                let popup = a.WindowFeatures().is_ok_and(|f| flag(|p| f.HasSize(p)));
                q(WebEv::NewWin(NewWin { uri: text(|p| a.Uri(p)), popup, def: a.GetDeferral()?, args: a }));
            }
            Ok(())
        });
        on!(web, add_WindowCloseRequested, WindowCloseRequestedEventHandler, move |_, _| {
            q(WebEv::CloseReq);
            Ok(())
        });
        on!(web, add_PermissionRequested, PermissionRequestedEventHandler, move |_, a| {
            let Some(a) = a else { return Ok(()) };
            if let Ok(a3) = a.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
                a3.SetSavesInProfile(false)?;
            }
            let mut k = COREWEBVIEW2_PERMISSION_KIND::default();
            a.PermissionKind(&mut k)?;
            let (what, sensitive) = match k {
                COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => ("use your microphone", true),
                COREWEBVIEW2_PERMISSION_KIND_CAMERA => ("use your camera", true),
                COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => ("know your location", false),
                COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => ("show notifications", false),
                COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => ("read what you've copied", false),
                COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => ("download several files", false),
                COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => ("read and change files you pick", false),
                _ => {
                    a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                    return Ok(());
                }
            };
            q(WebEv::Perm(PermReq { origin: text(|p| a.Uri(p)), what, sensitive, def: a.GetDeferral()?, args: a }));
            Ok(())
        });
        on!(web, add_ProcessFailed, ProcessFailedEventHandler, move |_, a| {
            let Some(a) = a else { return Ok(()) };
            let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            a.ProcessFailedKind(&mut k)?;
            if k == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                q(WebEv::Failed { browser: true })
            } else if k == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                q(WebEv::Failed { browser: false })
            }
            Ok(())
        });
        on!(web, add_ContainsFullScreenElementChanged, ContainsFullScreenElementChangedEventHandler, move |w, _| {
            if let Some(w) = w {
                q(WebEv::Full(flag(|p| w.ContainsFullScreenElement(p))))
            }
            Ok(())
        });

        let w4: ICoreWebView2_4 = web.cast()?;
        on!(w4, add_FrameCreated, FrameCreatedEventHandler, move |_, a| {
            if let Some(f) = a.and_then(|a| a.Frame().ok()) {
                hook_frame(&f, page, gen);
            }
            Ok(())
        });
        on!(w4, add_DownloadStarting, DownloadStartingEventHandler, move |_, a| {
            let Some(a) = a else { return Ok(()) };
            let op = a.DownloadOperation()?;
            let path = text(|p| a.ResultFilePath(p));
            let name = path.rsplit(['\\', '/']).next().unwrap_or("").to_string();
            match crate::safeurl::danger(&name) {
                Danger::None => track(op, name, page, gen),
                d => {
                    let host = crate::safeurl::host(text(|p| op.Uri(p)).trim_start_matches("blob:"));
                    q(WebEv::Held(DlReq {
                        name,
                        host,
                        disguised: d == Danger::Disguised,
                        page,
                        gen,
                        def: a.GetDeferral()?,
                        args: a,
                    }))
                }
            }
            Ok(())
        });
        // A site with a bad certificate is held back by the engine. If the person goes on anyway, the address keeps saying it isn't secure.
        if let Ok(w14) = web.cast::<ICoreWebView2_14>() {
            on!(w14, add_ServerCertificateErrorDetected, ServerCertificateErrorDetectedEventHandler, move |_, a| {
                if let Some(a) = a {
                    BAD_CERT.with_borrow_mut(|b| b.insert(crate::safeurl::host(&text(|p| a.RequestUri(p)))));
                }
                Ok(())
            });
        }
        #[cfg(feature = "testing")]
        if let Some(d) = std::env::var_os("IGRIS_DL") {
            let _ =
                web.cast::<ICoreWebView2_13>()?.Profile()?.SetDefaultDownloadFolderPath(&HSTRING::from(d.as_os_str()));
        } // tests never write to the person's own folder
        let w8: ICoreWebView2_8 = web.cast()?;
        on!(w8, add_IsDocumentPlayingAudioChanged, IsDocumentPlayingAudioChangedEventHandler, move |w, _| {
            if let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_8>().ok()) {
                q(WebEv::Audio(flag(|p| w.IsDocumentPlayingAudio(p))))
            }
            Ok(())
        });
        if let Ok(w15) = web.cast::<ICoreWebView2_15>() {
            on!(w15, add_FaviconChanged, FaviconChangedEventHandler, move |w, _| {
                if let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_15>().ok()) {
                    w.GetFavicon(
                        COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
                        &GetFaviconCompletedHandler::create(Box::new(move |_, s| {
                            if let Some(s) = s {
                                let mut v = vec![];
                                let mut b = [0u8; 4096];
                                loop {
                                    let mut n = 0u32;
                                    if s.Read(b.as_mut_ptr() as *mut _, 4096, Some(&mut n)).is_err()
                                        || n == 0
                                        || v.len() > 65536
                                    {
                                        break;
                                    }
                                    v.extend_from_slice(&b[..n as usize]);
                                }
                                if !v.is_empty() {
                                    q(WebEv::Icon(v));
                                }
                            }
                            Ok(())
                        })),
                    )?;
                }
                Ok(())
            });
        }
        // Other apps (mail, meetings, sign-in): the engine asks the person itself. A page may ask once without a click, as meeting links do, and only while it is on screen.
        let asked = std::rc::Rc::new(std::cell::Cell::new(false));
        let a2 = asked.clone();
        on!(web, add_ContentLoading, ContentLoadingEventHandler, move |_, _| {
            a2.set(false);
            Ok(())
        });
        if let Ok(w18) = web.cast::<ICoreWebView2_18>() {
            on!(w18, add_LaunchingExternalUriScheme, LaunchingExternalUriSchemeEventHandler, move |_, a| {
                if let Some(a) = a {
                    let u = text(|p| a.Uri(p));
                    let ok = crate::safeurl::other_app(&u)
                        && SHOWN.get() == page
                        && (flag(|p| a.IsUserInitiated(p)) || !asked.replace(true));
                    #[cfg(feature = "testing")]
                    {
                        crate::app::log(&format!("other app {ok} {u}"));
                        a.SetCancel(true)?;
                    }
                    if !ok {
                        a.SetCancel(true)?;
                    }
                }
                Ok(())
            });
        }
        if let Ok(w27) = web.cast::<ICoreWebView2_27>() {
            on!(w27, add_ScreenCaptureStarting, ScreenCaptureStartingEventHandler, move |_, _| {
                q(WebEv::Capture);
                Ok(())
            });
        }

        on!(ctl, add_GotFocus, FocusChangedEventHandler, move |_, _| {
            q(WebEv::Focus);
            Ok(())
        });
        on!(ctl, add_AcceleratorKeyPressed, AcceleratorKeyPressedEventHandler, move |_, a| {
            let Some(a) = a else { return Ok(()) };
            let mut k = COREWEBVIEW2_KEY_EVENT_KIND::default();
            a.KeyEventKind(&mut k)?;
            if k == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN || k == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
                let mut vk = 0;
                a.VirtualKey(&mut vk)?;
                if let Some(c) = crate::key_cmd(vk) {
                    a.SetHandled(true)?;
                    post(Ev::Cmd(c));
                }
            }
            Ok(())
        });
        Ok(())
    }
}

thread_local! { pub static EXEMPT: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::default(); pub static BAD_CERT: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::default(); /// Page on screen, and whether blocking is on.
pub static SHOWN: std::cell::Cell<i64> = const { std::cell::Cell::new(0) }; pub static BLOCKING: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) }; }
thread_local! { pub static HTTP_OK: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::default(); } // allowed until Igris closes

const SHIELD: [(&str, &[u8]); 3] = [
    ("manifest.json", include_bytes!("../shield/manifest.json")),
    ("rules.json", include_bytes!("../shield/rules.json")),
    ("hide.css", include_bytes!("../shield/hide.css")),
];
/// Load the ad list into the engine, so blocking costs no round trip to us. Files are checked against the copies built into Igris.
pub fn load_shield(web: &ICoreWebView2, dir: &std::path::Path) {
    unsafe {
        let sum = SHIELD
            .iter()
            .flat_map(|f| f.1)
            .fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
        let dir = dir.join(format!("Shield-{sum:x}"));
        let intact = SHIELD.iter().all(|(n, b)| std::fs::read(dir.join(n)).is_ok_and(|f| f == *b));
        if !intact {
            let _ = std::fs::create_dir_all(&dir);
            for (n, b) in SHIELD {
                let _ = std::fs::write(dir.join(n), b);
            }
        }
        let Ok(p) =
            web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile7>())
        else {
            post(Ev::Shield(None));
            return;
        };
        let p2 = p.clone();
        let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, l| {
            let mut found = None;
            if let Some(l) = l {
                let mut n = 0;
                let _ = l.Count(&mut n);
                for i in 0..n {
                    if let Ok(e) = l.GetValueAtIndex(i) {
                        match text(|p| e.Name(p)).as_str() {
                            "Igris Shield" => found = Some(e),
                            "Ebb Shield" => {
                                let _ = e.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(|_| Ok(()))));
                            }
                            _ => {}
                        }
                    }
                }
            }
            let known = std::fs::read_to_string(dir.join("../shield.ok")).is_ok_and(|s| s == format!("{sum:x}"));
            if let (Some(e), true, true) = (&found, intact, known) {
                post(Ev::Shield(Some(e.clone())));
                return Ok(());
            }
            let d2 = dir.clone();
            if p2
                .AddBrowserExtension(
                    &HSTRING::from(dir.as_path()),
                    &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |r, e| {
                        let e = r.ok().and(e);
                        if e.is_some() {
                            let _ = std::fs::write(d2.join("../shield.ok"), format!("{sum:x}"));
                        }
                        post(Ev::Shield(e));
                        Ok(())
                    })),
                )
                .is_err()
            {
                post(Ev::Shield(None));
            }
            Ok(())
        }));
        if p.GetBrowserExtensions(&h).is_err() {
            post(Ev::Shield(None));
        }
    }
}
pub fn shield_on(e: &ICoreWebView2BrowserExtension, on: bool) {
    unsafe {
        if e.Enable(
            on,
            &BrowserExtensionEnableCompletedHandler::create(Box::new(|_| {
                post(Ev::ShieldSet);
                Ok(())
            })),
        )
        .is_err()
        {
            post(Ev::ShieldSet);
        }
    }
}

pub fn bounds(c: &ICoreWebView2Controller, r: RECT) {
    unsafe {
        let _ = c.SetBounds(r);
    }
}
pub fn profile3(web: &ICoreWebView2) -> Result<ICoreWebView2Profile3> {
    unsafe { web.cast::<ICoreWebView2_13>()?.Profile()?.cast() }
}
pub fn set_blocking(web: &ICoreWebView2, on: bool) {
    unsafe {
        if let Ok(p) = profile3(web) {
            let _ = p.SetPreferredTrackingPreventionLevel(if on {
                COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT
            } else {
                COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE
            });
        }
    }
}
#[cfg(feature = "testing")]
pub fn blocking(web: &ICoreWebView2) -> i32 {
    unsafe {
        let mut l = COREWEBVIEW2_TRACKING_PREVENTION_LEVEL::default();
        profile3(web).and_then(|p| p.PreferredTrackingPreventionLevel(&mut l)).map(|_| l.0).unwrap_or(-1)
    }
}
pub fn exec(web: &ICoreWebView2, js: &str, f: impl FnOnce(String) + 'static) -> bool {
    unsafe {
        web.ExecuteScript(
            &HSTRING::from(js),
            &ExecuteScriptCompletedHandler::create(Box::new(move |r, s| {
                f(if r.is_ok() { s } else { String::new() });
                Ok(())
            })),
        )
        .is_ok()
    }
}
pub fn exec_frame(fr: &ICoreWebView2Frame, js: &str, f: impl FnOnce(String) + 'static) -> bool {
    unsafe {
        fr.cast::<ICoreWebView2Frame2>()
            .and_then(|f2| {
                f2.ExecuteScript(
                    &HSTRING::from(js),
                    &ExecuteScriptCompletedHandler::create(Box::new(move |r, s| {
                        f(if r.is_ok() { s } else { String::new() });
                        Ok(())
                    })),
                )
            })
            .is_ok()
    }
}
pub fn nav_history(web: &ICoreWebView2, f: impl FnOnce(String) + 'static) -> bool {
    unsafe {
        web.CallDevToolsProtocolMethod(
            w!("Page.getNavigationHistory"),
            w!("{}"),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |r, s| {
                f(if r.is_ok() { s } else { String::new() });
                Ok(())
            })),
        )
        .is_ok()
    }
}
pub fn alive(f: &ICoreWebView2Frame) -> bool {
    unsafe { !flag(|p| f.IsDestroyed(p)) }
}
pub fn suspend(web: &ICoreWebView2, refused: impl FnOnce() + 'static) {
    unsafe {
        if let Ok(w) = web.cast::<ICoreWebView2_3>() {
            let _ = w.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(move |_, ok| {
                if !ok {
                    refused();
                }
                Ok(())
            })));
        }
    }
}
pub fn resume(web: &ICoreWebView2) {
    unsafe {
        if let Ok(w) = web.cast::<ICoreWebView2_3>() {
            let _ = w.Resume();
        }
    }
}
/// Dark until the page has something to show, so opening one never flashes white; then the white every site expects.
pub fn backdrop(c: &ICoreWebView2Controller, dark: bool) {
    unsafe {
        if let Ok(c) = c.cast::<ICoreWebView2Controller2>() {
            let _ = c.SetDefaultBackgroundColor(if dark {
                COREWEBVIEW2_COLOR { A: 255, R: 0x0A, G: 0x0B, B: 0x0C }
            } else {
                COREWEBVIEW2_COLOR { A: 255, R: 255, G: 255, B: 255 }
            });
        }
    }
}
pub fn clear_all(web: &ICoreWebView2) {
    unsafe {
        if let Ok(p) =
            web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile2>())
        {
            let _ = p.ClearBrowsingDataAll(&ClearBrowsingDataCompletedHandler::create(Box::new(|r| {
                post(Ev::Cleared(r.is_ok()));
                Ok(())
            })));
        }
    }
}
/// Tell the engine to drop caches for a page nobody is looking at (`true`), or to run it at full speed again.
pub fn lean(web: &ICoreWebView2, on: bool) {
    unsafe {
        if let Ok(w) = web.cast::<ICoreWebView2_19>() {
            let _ = w.SetMemoryUsageTargetLevel(if on {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            });
        }
    }
}
pub fn frame_id(web: &ICoreWebView2) -> u32 {
    unsafe {
        let mut id = 0;
        if let Ok(w) = web.cast::<ICoreWebView2_20>() {
            let _ = w.FrameId(&mut id);
        }
        id
    }
}
/// Memory of each page, embedded frames included, as (main frame id, bytes). A process shared by several pages is split between them.
pub fn weigh(env: &ICoreWebView2Environment) {
    unsafe {
        let Ok(e) = env.cast::<ICoreWebView2Environment13>() else { return };
        let _ = e.GetProcessExtendedInfos(&GetProcessExtendedInfosCompletedHandler::create(Box::new(|r, l| {
            let mut out: Vec<(u32, usize, usize)> = vec![];
            if let (Ok(()), Some(l)) = (r, l) {
                let mut n = 0;
                l.Count(&mut n)?;
                for i in 0..n {
                    let p = l.GetValueAtIndex(i)?;
                    let mut roots = vec![];
                    let Ok(f) = p.AssociatedFrameInfos().and_then(|f| f.GetIterator()) else { continue };
                    while flag(|b| f.HasCurrent(b)) {
                        let mut x = f.GetCurrent()?;
                        while let Some(up) =
                            x.cast::<ICoreWebView2FrameInfo2>().ok().and_then(|x| x.ParentFrameInfo().ok())
                        {
                            x = up;
                        }
                        let mut id = 0;
                        if let Ok(x) = x.cast::<ICoreWebView2FrameInfo2>() {
                            let _ = x.FrameId(&mut id);
                        }
                        if !roots.contains(&id) {
                            roots.push(id);
                        }
                        if !flag(|b| f.MoveNext(b)) {
                            break;
                        }
                    }
                    if roots.is_empty() {
                        continue;
                    }
                    let mut pid = 0;
                    p.ProcessInfo()?.ProcessId(&mut pid)?;
                    let m = crate::win::private_bytes(Some(pid as u32)) / roots.len();
                    let own = if roots.len() == 1 { m } else { 0 };
                    for id in roots {
                        match out.iter_mut().find(|o| o.0 == id) {
                            Some(o) => {
                                o.1 += m;
                                o.2 += own;
                            }
                            None => out.push((id, m, own)),
                        }
                    }
                }
            }
            post(Ev::Weights(out));
            Ok(())
        })));
    }
}
/// Private memory of every engine process, in bytes.
pub fn memory(env: &ICoreWebView2Environment) -> (usize, i32) {
    unsafe {
        let Ok(l) = env.cast::<ICoreWebView2Environment8>().and_then(|e| e.GetProcessInfos()) else { return (0, 0) };
        let (mut n, mut tot, mut rend) = (0u32, crate::win::private_bytes(None), 0);
        let _ = l.Count(&mut n);
        for i in 0..n {
            if let Ok(p) = l.GetValueAtIndex(i) {
                let mut id = 0;
                let mut k = COREWEBVIEW2_PROCESS_KIND::default();
                if p.ProcessId(&mut id).is_ok() {
                    tot += crate::win::private_bytes(Some(id as u32));
                }
                if p.Kind(&mut k).is_ok() && k == COREWEBVIEW2_PROCESS_KIND_RENDERER {
                    rend += 1;
                }
            }
        }
        (tot, rend)
    }
}
