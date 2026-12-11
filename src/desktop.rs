//! Desktop entry point.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod notices;

use std::path::PathBuf;
use std::time::Instant;

use clap::Parser;
use wren::app::App;
use wren::backend::Waker;
use wren::paths::AppDirs;
use wren::settings::Settings;

/// A fast, native client for Microsoft Teams.
#[derive(Debug, Parser)]
#[command(name = "wren", version, about)]
struct Cli {
    /// Print the bundled license texts and third-party notices, then quit.
    #[arg(long)]
    licenses: bool,
    /// Start with offline sample data instead of an account.
    #[arg(long)]
    demo: bool,
    /// Log more.
    #[arg(short, long)]
    verbose: bool,
    /// Start in the tray without a window (when "keep running" is on).
    #[arg(long)]
    start_hidden: bool,
    /// Save a Rune render as a PNG and quit.
    /// Implies `--demo`.
    #[arg(long, value_name = "PATH")]
    screenshot: Option<PathBuf>,
    /// Compatibility flag. Rune captures the first complete frame.
    #[arg(long, value_name = "MS", default_value_t = 1500)]
    screenshot_delay: u64,
    /// Window size as WxH points, for screenshots.
    #[arg(long, value_name = "WxH")]
    size: Option<String>,
    /// Demo view: `chats`, `channel`, `calendar`, `calls`, `signin`,
    /// `settings`, `availability`, `call-settings`, `mentions`, `switcher`, `shortcuts`, plus `light` or `dark`, joined
    /// with commas.
    #[arg(long)]
    page: Option<String>,
    /// Open the permission overview.
    #[arg(long)]
    permissions: bool,
    /// Print the time to the first frame and quit.
    #[arg(long)]
    measure_startup: bool,
}

fn main() -> anyhow::Result<()> {
    let started = Instant::now();
    let launch = fastframe_update::intercept(&wren::updates::CONFIG);
    let cli = Cli::parse_from(&launch.arguments);
    if cli.licenses {
        use std::io::Write;
        if let Err(e) = std::io::stdout().write_all(notices::TEXT.as_bytes())
            && e.kind() != std::io::ErrorKind::BrokenPipe
        {
            return Err(e.into());
        }
        return Ok(());
    }
    let demo = cli.demo || cli.screenshot.is_some() || cli.page.is_some();
    let waker = Waker::default();

    // One running copy; a second launch shows the first one's window.
    let (instance, requests) = if demo || cli.measure_startup {
        (None, None)
    } else {
        match wren::platform::single_instance(&waker) {
            Some((guard, requests)) => (guard, Some(requests)),
            None => {
                eprintln!("Wren is already running; asked it to show its window.");
                return Ok(());
            }
        }
    };

    let dirs = if demo {
        AppDirs::under(&std::env::temp_dir().join(format!("wren-demo-{}", std::process::id())))
    } else {
        AppDirs::discover()
    };
    dirs.ensure().map_err(|e| anyhow::anyhow!(e.to_string()))?;
    let filter = if cli.verbose {
        "info,wren=debug"
    } else {
        "warn,wren=info"
    };
    let logging = fastframe_log::Logging::new("wren", env!("CARGO_PKG_VERSION"))
        .filter(filter)
        .panic_log(dirs.panic_log());
    let logging = if demo {
        logging
    } else {
        logging.file(dirs.log_file())
    };
    logging.init().map_err(|e| anyhow::anyhow!(e.to_string()))?;

    let settings = if demo {
        Settings::default()
    } else {
        Settings::load(&dirs.settings_file())
    };
    let size = parse_size(cli.size.as_deref());
    let geometry = settings.window;
    let mut app = App::new(dirs.clone(), settings, waker.clone(), demo);
    app.service = wren::backend::Backend::spawn(dirs.clone(), waker.clone());
    if demo {
        // Native demo windows may paste images too. Headless tests retain
        // their detached backend; this worker is never signed in.
        app.accounts[0].backend = wren::backend::Backend::spawn(dirs.clone(), waker.clone());
    }
    app.update_receipt = launch.receipt;
    if let Some(error) = launch.error {
        app.toast(wren::model::ToastKind::Error, error);
    }
    app.requests = requests;
    app.perf.started = Some(started);
    log::debug!(
        "startup: state ready at {} ms",
        started.elapsed().as_millis()
    );
    if let Some(page) = &cli.page {
        apply_page(&mut app, page);
    }
    if !demo && app.settings.keep_running {
        app.tray = wren::platform::tray(&waker);
    }
    let start_hidden = cli.start_hidden && app.tray.as_ref().is_some_and(|t| t.is_shown());

    use wren::desktop_ui::{State, spec};
    let size = size
        .map(|[w, h]| (w, h))
        .or_else(|| geometry.map(|g| (g.width, g.height)))
        .unwrap_or((1240., 800.));

    let mut state = State::new(app);
    for page in cli.page.as_deref().unwrap_or("").split(',') {
        if matches!(page, "call-settings" | "availability") {
            state.demo_settings(page == "call-settings");
        }
    }
    if cli.permissions {
        state.permissions();
    }
    let mut window = spec(size).with_state(state);
    #[cfg(target_os = "macos")]
    {
        window = window.titlebar(rune::Titlebar::new(58.));
    }
    window = window.on_key_capture(wren::desktop_ui::window_shortcut);
    window = window.on_placement(|s, p, _| {
        s.placement(p);
        false
    });
    if !demo
        && let Some(g) = geometry
        && let (Some(x), Some(y)) = (g.x, g.y)
    {
        window = window.logical_position((x as f64, y as f64));
    }
    let handle = window.handle();
    let host = handle.clone();
    handle.update(move |s, _| s.handle = Some(host));
    let focus = handle.clone();
    window = window
        .on_window_focus(move |event| {
            let focused = event.focused();
            focus.update(move |s, _| s.focus_changed(focused));
        })
        .on_close(|s, tx| {
            s.app.window_hidden = true;
            s.focus_changed(false);
            if !s.app.settings.keep_running || s.app.tray.is_none() {
                tx.quit();
            }
        });
    window = window
        .keep_running()
        .release_gpu_when_closed()
        .ambient_fps(30.)
        .unfocused_fps(10.);
    if start_hidden {
        window = window.windowless();
    }
    let mut args = Vec::new();
    if let Some(path) = cli.screenshot {
        args.extend(["--snap".to_owned(), path.to_string_lossy().into_owned()]);
    }
    let first = std::cell::Cell::new(true);
    let finish = handle.clone();
    window = window.on_frame_drawn(move |_| {
        if first.replace(false) {
            if cli.measure_startup {
                println!("first frame after {} ms", started.elapsed().as_millis());
                finish.quit();
            } else {
                finish.update(|s, _| {
                    if let Some(receipt) = s.app.update_receipt.take() {
                        s.app
                            .service
                            .send(wren::backend::Command::AcknowledgeUpdate(receipt));
                    }
                });
            }
        }
    });
    window.args(args).try_run().map_err(anyhow::Error::msg)?;
    drop(instance);
    Ok(())
}
fn parse_size(value: Option<&str>) -> Option<[f32; 2]> {
    let (w, h) = value?.split_once('x')?;
    Some([w.trim().parse().ok()?, h.trim().parse().ok()?])
}

/// Sets up a demo view for screenshots and design work.
fn apply_page(app: &mut App, page: &str) {
    use wren::model::{Action, ConversationId, Section};
    use wren::settings::ThemeChoice;
    for part in page.split(',').map(str::trim) {
        match part {
            "light" => app.settings.theme = ThemeChoice::Light,
            "dark" => app.settings.theme = ThemeChoice::Dark,
            "chats" => {}
            "channel" => {
                app.actions
                    .push(Action::OpenConversation(ConversationId::Channel {
                        team: "t-eng".into(),
                        channel: "19:eng-desktop@thread.tacv2".into(),
                    }));
            }
            "group" => {
                app.actions
                    .push(Action::OpenConversation(ConversationId::Chat(
                        "19:demo-launch@thread.v2".into(),
                    )));
            }
            "calendar" => {
                app.section = Section::Calendar;
                app.open = None;
            }
            "calls" => {
                app.section = Section::Calls;
                app.open = None;
            }
            "settings" => app.actions.push(Action::OpenSettings),
            "switcher" => {
                app.actions.push(Action::OpenSwitcher);
            }
            "shortcuts" => app.actions.push(Action::OpenShortcuts),
            "perf" => app.settings.perf_overlay = true,
            "accounts" => app.open_account_menu = true,
            "newchat" => {
                app.overlay = Some(wren::app::Overlay::NewChat);
                app.new_chat.picked = app
                    .directory()
                    .into_iter()
                    .filter(|p| p.display_name == "Grace Hopper")
                    .collect();
                app.new_chat.query = "ra".into();
                app.actions.push(Action::SearchPeople("ra".into()));
            }
            "mentions" => {
                if let Some(id) = app.open.clone() {
                    app.drafts.entry(id).or_default().text = "Hi @".into();
                }
            }
            "highlight" => {
                let launch = ConversationId::Chat("19:demo-launch@thread.v2".into());
                app.actions.push(Action::OpenConversation(launch.clone()));
                let draft = app.drafts.entry(launch).or_default();
                draft.text = "Thanks @Margaret Hamilton, I'll double-check.".into();
                draft.mentions.push(wren::model::MentionRef {
                    user_id: "u-margaret".into(),
                    name: "Margaret Hamilton".into(),
                });
            }
            "mention" => {
                let launch = ConversationId::Chat("19:demo-launch@thread.v2".into());
                app.actions.push(Action::OpenConversation(launch.clone()));
                let file = std::env::temp_dir().join("Launch checklist.pdf");
                let _ = std::fs::write(&file, vec![0u8; 182_000]);
                app.drafts.insert(
                    launch,
                    wren::app::Draft {
                        text: "Shipping checklist attached. @Mar".into(),
                        files: vec![file],
                        ..Default::default()
                    },
                );
            }
            "long-draft" => {
                if let Some(chat) = app.open.clone() {
                    let text = (0..120)
                        .map(|i| format!("SELECT column_{i} FROM example WHERE value IS NOT NULL;"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    let draft = app.drafts.entry(chat).or_default();
                    draft.paste_cursor = Some(text.chars().count());
                    draft.text = text;
                    app.focus_composer = true;
                }
            }
            "images" | "image-preview" => {
                let icon =
                    image::load_from_memory(include_bytes!("../packaging/linux/wren-256.png"))
                        .expect("bundled demo image")
                        .to_rgba8();
                let mut wide = image::RgbaImage::new(3072, 256);
                for x in 0..12 {
                    image::imageops::replace(&mut wide, &icon, x * 256, 0);
                }
                let tall = image::imageops::rotate90(&wide);
                let images: Vec<_> = [&wide, &icon, &tall]
                    .into_iter()
                    .map(|pixels| {
                        wren::clipboard::encode_rgba(
                            pixels.width() as usize,
                            pixels.height() as usize,
                            pixels.as_raw(),
                        )
                        .expect("demo clipboard image")
                    })
                    .collect();
                if part == "image-preview" {
                    app.actions.push(Action::PreviewImage(images[0].uri()));
                }
                if let Some(chat) = app.open.clone() {
                    app.drafts.entry(chat).or_default().images = images;
                }
            }
            "status" => app.actions.push(Action::OpenStatusMessage),
            // A meeting joined from the calendar: docked beside the call, or
            // with the call bar along the bottom, or its QR code.
            "call" | "callbar" | "phone" => {
                if part == "call" {
                    app.pretend_docked();
                }
                if let Some(url) = app
                    .meetings
                    .iter()
                    .find(|m| m.id == "demo-design-review")
                    .and_then(|m| m.join_url.clone())
                {
                    app.actions.push(Action::JoinMeeting(url));
                }
                if part == "phone" {
                    app.actions.push(Action::JoinOnPhone);
                }
            }
            "signin" => {
                app.demo = false;
                app.chats.clear();
                app.auth = wren::backend::AuthStatus::SignedOut;
            }
            "setup" => {
                app.demo = false;
                app.chats.clear();
                app.auth = wren::backend::AuthStatus::NotConfigured;
            }
            other => eprintln!("unknown page part: {other}"),
        }
    }
}
