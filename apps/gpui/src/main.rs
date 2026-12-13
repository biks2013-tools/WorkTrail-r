//! The application's program. It reads its settings exactly as the command line does (the shell, the tool's
//! `.env`, `./.env`, the flags `--root`, `--meetings-dir`, `--mail-command`).

use worktrail_gpui::shell::{self, NewWindow, Quit};
use worktrail_gpui::{keys, settings, start};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let engine = match worktrail::Engine::of_process() {
        Ok(engine) => engine,
        Err(error) => {
            eprintln!("worktrail-app: {}", error.message);
            std::process::exit(1);
        }
    };
    let started = match start::start(engine, &arguments) {
        Ok(started) => started,
        Err(message) => {
            eprintln!("worktrail-app: {message}");
            std::process::exit(1);
        }
    };
    gpui_kit::application().with_assets(worktrail_gpui::icons::AppAssets).run(move |cx| {
        gpui_kit::init(cx);
        worktrail_gpui::looks::init(cx);
        shell::bind_keys(cx);
        keys::init(started.store.clone(), cx);
        settings::init(started.commands.clone(), started.desk.clone(), started.home.clone(), cx);
        cx.on_action(|_: &keys::OpenSettings, cx| settings::open(cx));
        let (desk, home) = (started.desk.clone(), started.home.clone());
        cx.on_action({
            let (desk, home) = (desk.clone(), home.clone());
            move |_: &NewWindow, cx| shell::open_main(desk.clone(), desk.next_window(), home.clone(), cx)
        });
        // With no main window in front (none open, or Settings in front) the operation that opens one still works:
        // a main window handles its operations itself and this is reached only when none has the keys.
        cx.on_action({
            let (desk, home) = (desk.clone(), home.clone());
            move |asked: &keys::Operate, cx| {
                if asked.action() == Some(worktrail_view::shortcuts::ShortcutAction::NewWindow) {
                    shell::open_main(desk.clone(), desk.next_window(), home.clone(), cx);
                }
            }
        });
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.activate(true);
        shell::open_main(desk.clone(), desk.next_window(), home, cx);
    });
}
