//! Check 1 of phase 7: a page of the tool's in the window, nothing reaching the network, the bridge both ways.
use gpui_kit::*;
use gpui_webview::WebView;
use std::borrow::Cow;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use wry::http::{Response, header::CONTENT_TYPE};

const CSP: &str = "default-src 'none'; img-src 'self' data: blob:; media-src 'self' data: blob:; font-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'; connect-src 'none'; form-action 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; webrtc 'block'";
const SHIM: &str = r#"Object.defineProperty(window,'worktrailBridge',{value:Object.freeze({postMessage:function(o){window.ipc.postMessage(JSON.stringify(o))}}),configurable:false,writable:false});
['RTCPeerConnection','webkitRTCPeerConnection','RTCDataChannel','RTCSessionDescription','RTCIceCandidate'].forEach(function(n){try{Object.defineProperty(window,n,{value:undefined,configurable:false,writable:false})}catch(e){}});"#;

struct Page {
    view: Entity<WebView>,
}
impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().flex_col().child("Η σελίδα από κάτω:").child(div().flex_1().min_h_0().child(self.view.clone()))
    }
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("a folder"));
    let log = Arc::new(Mutex::new(std::fs::File::create(dir.join("log.txt")).unwrap()));
    let say = { let log = log.clone(); move |line: String| { let _ = writeln!(log.lock().unwrap(), "{line}"); } };
    // The "network": a listener on the loopback that writes down everything that reaches it.
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = tcp.local_addr().unwrap().port();
    let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let uport = udp.local_addr().unwrap().port();
    { let say = say.clone(); std::thread::spawn(move || for stream in tcp.incoming() { if let Ok(mut s) = stream { let mut buf = [0u8; 400]; let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(500))); let n = s.read(&mut buf).unwrap_or(0); say(format!("NETWORK tcp: {}", String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or("(connection only)"))); let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nAccess-Control-Allow-Origin: *\r\n\r\nok"); } }); }
    { let say = say.clone(); std::thread::spawn(move || { let mut buf = [0u8; 400]; while let Ok((n, _)) = udp.recv_from(&mut buf) { say(format!("NETWORK udp: {n} bytes")); } }); }
    let page = std::fs::read_to_string(dir.join("page").join("template.html")).unwrap().replace("PORT", &port.to_string()).replace("UDPP", &uport.to_string());
    std::fs::write(dir.join("page").join("index.html"), page).unwrap();
    std::fs::write(dir.join("secret.txt"), "outside the page's folder").unwrap();

    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let dir = dir.clone();
        let say = say.clone();
        gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            let folder = dir.join("page").canonicalize().unwrap();
            let (tx, rx) = std::sync::mpsc::channel::<String>();
            let served = say.clone();
            let navigated = say.clone();
            let opened = say.clone();
            let builder = wry::WebViewBuilder::new()
                .with_incognito(true)
                .with_initialization_script_for_main_only(SHIM, false)
                .with_custom_protocol("worktrail".into(), move |_, request| {
                    let name = request.uri().path().trim_start_matches('/').to_string();
                    // Only a file of the page's own folder, whatever the address says.
                    let file = folder.join(&name).canonicalize().ok().filter(|file| file.starts_with(&folder) && file.is_file());
                    served(format!("served {name}: {}", file.is_some()));
                    match file.and_then(|file| std::fs::read(&file).ok().map(|bytes| (file, bytes))) {
                        Some((file, bytes)) => {
                            // The tool's pages speak to upstream's app by WebKit's name; here they get a name that exists on every system.
                            let bytes = if file.extension().is_some_and(|e| e == "html") { String::from_utf8_lossy(&bytes).replace("window.webkit&&window.webkit.messageHandlers&&", "").replace("window.webkit.messageHandlers.worktree", "window.worktrailBridge").into_bytes() } else { bytes };
                            let mime = match file.extension().and_then(|e| e.to_str()) { Some("html") => "text/html; charset=utf-8", Some("png") => "image/png", Some("js") => "text/javascript", Some("css") => "text/css", _ => "application/octet-stream" };
                            Response::builder().header(CONTENT_TYPE, mime).header("Content-Security-Policy", CSP).header("X-Content-Type-Options", "nosniff").body(Cow::Owned(bytes)).unwrap()
                        }
                        None => Response::builder().status(404).body(Cow::Borrowed(&b""[..])).unwrap(),
                    }
                })
                .with_navigation_handler(move |url| { let ok = url.starts_with("worktrail://localhost/") || url == "about:blank"; navigated(format!("navigation {url}: {}", if ok { "allowed" } else { "refused" })); ok })
                .with_new_window_req_handler(move |url, _| { opened(format!("new window {url}: refused")); wry::NewWindowResponse::Deny })
                .with_ipc_handler(move |request| { let _ = tx.send(request.into_body()); })
                .with_html("");
            let view = WebView::build(builder, window, cx).expect("the web view");
            let (ready_tx, ready_rx) = std::sync::mpsc::channel::<bool>();
            if std::env::var("NORTC").is_ok() {
                use wry::WebViewExtMacOS;
                use objc2::{msg_send, sel};
                use objc2::runtime::AnyObject;
                let web = view.raw().webview();
                unsafe {
                    let configuration: *mut AnyObject = msg_send![&*web, configuration];
                    let preferences: *mut AnyObject = msg_send![configuration, preferences];
                    let responds: bool = msg_send![preferences, respondsToSelector: sel!(_setPeerConnectionEnabled:)];
                    say(format!("peer connection switch: {responds}"));
                    if responds { let _: () = msg_send![preferences, _setPeerConnectionEnabled: false]; }
                }
            }
            if std::env::var("RULES").is_ok() {
                use wry::WebViewExtMacOS;
                let manager = view.raw().manager();
                let rules = objc2_foundation::NSString::from_str(r#"[{"trigger":{"url-filter":".*"},"action":{"type":"block"}},{"trigger":{"url-filter":"^worktrail:"},"action":{"type":"ignore-previous-rules"}}]"#);
                let name = objc2_foundation::NSString::from_str("worktrail-no-network");
                let block = block2::RcBlock::new(move |list: *mut objc2_web_kit::WKContentRuleList, _error: *mut objc2_foundation::NSError| {
                    if let Some(list) = unsafe { list.as_ref() } { unsafe { manager.addContentRuleList(list) }; let _ = ready_tx.send(true); } else { let _ = ready_tx.send(false); }
                });
                unsafe { objc2_web_kit::WKContentRuleListStore::defaultStore(objc2::MainThreadMarker::new().unwrap()).unwrap().compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(Some(&name), Some(&rules), Some(&block)) };
            } else { let _ = ready_tx.send(true); }
            let view = cx.new(|_| view);
            let page = cx.new(|_| Page { view: view.clone() });
            // The page's messages, read away from wry's callback; each one with an id is answered.
            let say = say.clone();
            let load = view.clone();
            cx.spawn(async move |cx| {
                let mut loaded = false;
                for _ in 0..60 {
                    if !loaded { if let Ok(ok) = ready_rx.try_recv() { loaded = true; say(format!("rules ready: {ok}")); if ok { let _ = cx.update(|cx| load.update(cx, |view, _| view.load_url("worktrail://localhost/index.html"))); } } }
                    cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
                    while let Ok(body) = rx.try_recv() {
                        say(format!("page says: {body}"));
                        if body.contains("\"hello\"") {
                            let _ = cx.update(|cx| { let _ = view.read(cx).raw().evaluate_script("window.worktreeReply && window.worktreeReply({\"id\":\"r1\",\"ok\":true,\"text\":\"από την εφαρμογή\"})"); });
                        }
                    }
                }
                say("END".to_string());
                let _ = cx.update(|cx| cx.quit());
            }).detach();
            page
        }).detach_and_log_err(cx);
    });
}
