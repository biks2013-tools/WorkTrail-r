//! The page view against a hostile page: `cargo run --example page_check -- <an empty folder> <the hostile page>`.
//! A listener on the loopback (TCP and UDP) stands for the network and writes down everything that reaches it;
//! the page (docs/reference/phase7-checks/hostile-page.html) tries every way out it knows. The log is
//! `<folder>/log.txt`: a line "NETWORK …" is a leak. Loopback only; nothing of the user's is read.

use gpui_kit::*;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use worktrail_gpui::page::Page;

struct Holder {
    page: Page,
}

impl Render for Holder {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.page.web.clone())
    }
}

fn main() {
    let folder = PathBuf::from(std::env::args().nth(1).expect("a folder"));
    let template = std::fs::read_to_string(std::env::args().nth(2).expect("the hostile page")).expect("the page");
    let log = Arc::new(Mutex::new(std::fs::File::create(folder.join("log.txt")).expect("the log")));
    let say = move |line: String| {
        let _ = writeln!(log.lock().unwrap(), "{line}");
    };
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let (port, uport) = (tcp.local_addr().unwrap().port(), udp.local_addr().unwrap().port());
    {
        let say = say.clone();
        std::thread::spawn(move || {
            for mut stream in tcp.incoming().flatten() {
                let mut buffer = [0u8; 400];
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let read = stream.read(&mut buffer).unwrap_or(0);
                say(format!("NETWORK tcp: {}", String::from_utf8_lossy(&buffer[..read]).lines().next().unwrap_or("(a bare connection)")));
            }
        });
    }
    {
        let say = say.clone();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 400];
            while let Ok((read, _)) = udp.recv_from(&mut buffer) {
                say(format!("NETWORK udp: {read} bytes"));
            }
        });
    }
    let page = folder.join("page");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("index.html"), template.replace("PORT", &port.to_string()).replace("UDPP", &uport.to_string())).unwrap();
    std::fs::write(folder.join("secret.txt"), "outside the page's folder").unwrap();
    let file = page.join("index.html").to_string_lossy().into_owned();
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let (file, say) = (file.clone(), say.clone());
        gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            let page = Page::open(&file, "", window, cx).expect("the page view");
            let holder = cx.new(|_| Holder { page });
            let held = holder.clone();
            cx.spawn(async move |cx| {
                for _ in 0..90 {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    cx.update(|cx| {
                        held.update(cx, |holder, cx| {
                            let before = holder.page.loaded;
                            holder.page.tick(cx);
                            if holder.page.loaded != before {
                                say("loaded, guards in place".to_string());
                            }
                            if let Some(problem) = &holder.page.problem {
                                say(format!("problem: {problem}"));
                            }
                            while let Ok(said) = holder.page.said.try_recv() {
                                say(format!("page says: {}", said.chars().take(300).collect::<String>()));
                            }
                        })
                    });
                }
                say("END".to_string());
                cx.update(|cx| cx.quit());
            })
            .detach();
            holder
        })
        .detach_and_log_err(cx);
    });
}
