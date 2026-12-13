//! A page of the tool's own (the workstreams, the Project Narrative) inside a window. What a page shows is text of
//! emails and attachments, and the narrative is a model's text: none of it is trusted, and its scripts run. So the
//! page gets nothing but its own folder, and nothing of it reaches the network. Five guards, each of which closed
//! something the others left open when they were checked (docs/reference/phase7-checks):
//!
//! 1. the page is served by the application under `worktrail://localhost/`, only files inside its own folder, with
//!    a content security policy that allows no address of the network;
//! 2. a move to any other address is refused; 3. a new window is refused;
//! 4. the web engine's own rule list blocks every request that is not `worktrail:` (it also stops what the policy
//!    does not: a bare connection opened by a `preconnect` link);
//! 5. the engine's peer connections (WebRTC) are switched off: they went out over UDP whatever the policy said.
//!
//! An address the page goes to outside its folder (a click on a link, or the page by itself: a refresh, a script)
//! is never followed in the view: it is handed to the window, which opens nothing without the user's yes.
//!
//! Guards 4 and 5 are the engine's own and exist here for WebKit on macOS only. On another system the page is not
//! shown at all until the same has been checked there: there is no weaker way to show it.

use gpui_kit::{App, Entity, Window};
use gpui_webview::WebView;
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use wry::http::{Response, header::CONTENT_TYPE};

pub const POLICY: &str = "default-src 'none'; img-src 'self' data: blob:; media-src 'self' data: blob:; font-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'; connect-src 'none'; form-action 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; webrtc 'block'";

/// The same, with no script allowed: an HTML file whose scripts the user turned off.
pub const NO_SCRIPTS: &str = "default-src 'none'; img-src 'self' data: blob:; media-src 'self' data: blob:; font-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'none'; connect-src 'none'; form-action 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; webrtc 'block'";

/// The page speaks to the application through this name, which exists on every system.
const BRIDGE: &str = r#"Object.defineProperty(window,'worktrailBridge',{value:Object.freeze({postMessage:function(o){window.ipc.postMessage(JSON.stringify(o))}}),configurable:false,writable:false});
['RTCPeerConnection','webkitRTCPeerConnection','RTCDataChannel','RTCSessionDescription','RTCIceCandidate'].forEach(function(n){try{Object.defineProperty(window,n,{value:undefined,configurable:false,writable:false})}catch(e){}});"#;

pub const HOME: &str = "worktrail://localhost/";

/// Whether the page may go to this address: its own files, nothing else.
pub fn may_go(address: &str) -> bool {
    address.starts_with(HOME) || address == "about:blank"
}

/// The tool's pages speak to upstream's application by WebKit's own name; served here they get the bridge's.
pub fn rewritten(html: &str) -> String {
    html.replace("window.webkit&&window.webkit.messageHandlers&&", "").replace("window.webkit.messageHandlers.worktree", "window.worktrailBridge")
}

/// The file a request of the page names, when it is a file inside the page's own folder; whatever the address says.
pub fn served(folder: &std::path::Path, path: &str) -> Option<PathBuf> {
    let decoded = unescaped(path)?;
    let name = decoded.trim_start_matches('/');
    folder.join(name).canonicalize().ok().filter(|file| file.starts_with(folder) && file.is_file())
}

/// A file's name as it goes in an address: every byte that is not plainly safe as `%XX` (a Greek name too).
pub fn escaped(name: &str) -> String {
    name.bytes().map(|byte| if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) { (byte as char).to_string() } else { format!("%{byte:02X}") }).collect()
}

/// The path of an address as the file system has it: `%XX` back to its bytes; None when they are not UTF-8.
pub fn unescaped(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' && at + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[at + 1..at + 3]).ok().and_then(|hex| u8::from_str_radix(hex, 16).ok());
            if let Some(byte) = hex {
                out.push(byte);
                at += 3;
                continue;
            }
        }
        out.push(bytes[at]);
        at += 1;
    }
    String::from_utf8(out).ok()
}

fn kind(file: &std::path::Path) -> &'static str {
    match file.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("svg") => "image/svg+xml",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        _ => "application/octet-stream",
    }
}

/// A page on screen: the web view, what it says, and whether its guards are in place yet.
pub struct Page {
    pub web: Entity<WebView>,
    /// What the page said, as it said it (JSON). Read by the window, never inside the engine's callback.
    pub said: Receiver<String>,
    /// The addresses of links the page did not follow, for the application to open or not.
    pub gone: Receiver<String>,
    ready: Receiver<bool>,
    address: String,
    pub loaded: bool,
    pub problem: Option<String>,
}

impl Page {
    /// `file` is the page's HTML file (the tool wrote it in its own folder); `query` what is given in its address.
    pub fn open(file: &str, query: &str, window: &mut Window, cx: &mut App) -> Result<Page, String> {
        Self::open_with(file, query, true, window, cx)
    }

    /// `scripts`: whether the page's scripts run (an HTML file of the user's, at the user's choice); off, the
    /// policy allows none.
    pub fn open_with(file: &str, query: &str, scripts: bool, window: &mut Window, cx: &mut App) -> Result<Page, String> {
        let policy: &'static str = if scripts { POLICY } else { NO_SCRIPTS };
        let file = PathBuf::from(file).canonicalize().map_err(|error| format!("{file}: {error}"))?;
        let folder = file.parent().ok_or("The page has no folder.")?.to_path_buf();
        let name = file.file_name().ok_or("The page has no name.")?.to_string_lossy().into_owned();
        let (say, said) = channel::<String>();
        let (went, gone) = channel::<String>();
        let builder = wry::WebViewBuilder::new()
            .with_incognito(true)
            // The page does not take the keyboard when it appears: the window's keys (a question's Return and
            // Escape, the lists', the hot keys) stay the window's until the user clicks into the page.
            .with_focused(false)
            .with_initialization_script_for_main_only(BRIDGE, false)
            .with_custom_protocol("worktrail".into(), move |_, request| match served(&folder, request.uri().path()).and_then(|file| std::fs::read(&file).ok().map(|bytes| (file, bytes))) {
                Some((file, bytes)) => {
                    let bytes = if file.extension().is_some_and(|e| e == "html") { rewritten(&String::from_utf8_lossy(&bytes)).into_bytes() } else { bytes };
                    Response::builder().header(CONTENT_TYPE, kind(&file)).header("Content-Security-Policy", policy).header("X-Content-Type-Options", "nosniff").body(Cow::Owned(bytes)).expect("a response")
                }
                None => Response::builder().status(404).body(Cow::Borrowed(&b""[..])).expect("a response"),
            })
            // A link to anywhere else is not followed here: the application opens it (a web or mail address, in
            // the system's program for it), if it opens it at all.
            .with_navigation_handler(move |address| {
                if may_go(&address) {
                    return true;
                }
                let _ = went.send(address);
                false
            })
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_ipc_handler(move |request| {
                let _ = say.send(request.into_body());
            })
            .with_html("");
        let view = WebView::build(builder, window, cx).map_err(|error| format!("The page could not be shown: {error}"))?;
        let (tell, ready) = channel::<bool>();
        guard(&view, tell)?;
        let name = escaped(&name);
        let address = if query.is_empty() { format!("{HOME}{name}") } else { format!("{HOME}{name}#{query}") };
        Ok(Page { web: cx.new_entity(view), said, gone, ready, address, loaded: false, problem: None })
    }

    /// Loads the page once the engine's rule list is in place; never before.
    pub fn tick(&mut self, cx: &mut App) {
        if self.loaded || self.problem.is_some() {
            return;
        }
        match self.ready.try_recv() {
            Ok(true) => {
                self.loaded = true;
                let address = self.address.clone();
                self.web.update(cx, |web, _| web.load_url(&address));
            }
            Ok(false) => self.problem = Some("The page is not shown: the rule that keeps it off the network could not be installed.".to_string()),
            Err(_) => {}
        }
    }

    /// Tells the page the answer to something it asked.
    pub fn reply(&self, answer: &serde_json::Value, cx: &App) {
        let _ = self.web.read(cx).raw().evaluate_script(&format!("window.worktreeReply && window.worktreeReply({answer})"));
    }
}

trait NewEntity {
    fn new_entity<T: 'static>(&mut self, value: T) -> Entity<T>;
}

impl NewEntity for App {
    fn new_entity<T: 'static>(&mut self, value: T) -> Entity<T> {
        use gpui_kit::AppContext as _;
        self.new(|_| value)
    }
}

/// Guards 4 and 5. `tell` hears once whether the rule list is installed.
#[cfg(target_os = "macos")]
fn guard(view: &WebView, tell: Sender<bool>) -> Result<(), String> {
    use objc2::runtime::AnyObject;
    use objc2::{msg_send, sel};
    use wry::WebViewExtMacOS;
    let web = view.raw().webview();
    // The switch is WebKit's own and not a public one: when a system no longer has it the page is not shown.
    unsafe {
        let configuration: *mut AnyObject = msg_send![&*web, configuration];
        let preferences: *mut AnyObject = msg_send![configuration, preferences];
        let responds: bool = msg_send![preferences, respondsToSelector: sel!(_setPeerConnectionEnabled:)];
        if !responds {
            return Err("The page is not shown: this system's web engine has no switch for its peer connections, which reach the network.".to_string());
        }
        let _: () = msg_send![preferences, _setPeerConnectionEnabled: false];
    }
    let manager = view.raw().manager();
    let rules = objc2_foundation::NSString::from_str(r#"[{"trigger":{"url-filter":".*"},"action":{"type":"block"}},{"trigger":{"url-filter":"^worktrail:"},"action":{"type":"ignore-previous-rules"}}]"#);
    let name = objc2_foundation::NSString::from_str("worktrail-no-network");
    let block = block2::RcBlock::new(move |list: *mut objc2_web_kit::WKContentRuleList, _error: *mut objc2_foundation::NSError| match unsafe { list.as_ref() } {
        Some(list) => {
            unsafe { manager.addContentRuleList(list) };
            let _ = tell.send(true);
        }
        None => {
            let _ = tell.send(false);
        }
    });
    let main = objc2::MainThreadMarker::new().ok_or("The page can only be made on the main thread.")?;
    let store = unsafe { objc2_web_kit::WKContentRuleListStore::defaultStore(main) }.ok_or("The web engine has no rule lists.")?;
    unsafe { store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(Some(&name), Some(&rules), Some(&block)) };
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn guard(_view: &WebView, _tell: Sender<bool>) -> Result<(), String> {
    Err("The page is not shown on this system yet: that nothing of it reaches the network has been checked on macOS only (plan 001, phase 7).".to_string())
}
