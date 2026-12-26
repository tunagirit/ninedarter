// The desktop app: a window with the files inside the program, plus what a browser would do for the page.
#![windows_subsystem = "windows"]

use serde_json::{json, Value};
use std::{
    cell::RefCell,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicU64, Ordering::SeqCst},
        Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::{Update, UpdaterExt};

/// The update that the last check found.
#[derive(Default)]
struct Found(Mutex<Option<Update>>);

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Tells the page something: event "nd-native" with { type, ...more }, the same as in the Android app.
fn tell(app: &AppHandle, detail: Value) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.eval(format!("dispatchEvent(new CustomEvent('nd-native',{{detail:{detail}}}))"));
    }
}

/// 1.3.3+1 is shown as 1.3.3a, see build.sh
fn shown(version: &str) -> String {
    match version.split_once('+') {
        Some((v, n)) => format!("{v}{}", n.parse::<u8>().ok().filter(|n| (1..=26).contains(n)).map_or(' ', |n| char::from(b'`' + n))).trim_end().into(),
        None => version.into(),
    }
}

/// The numbers started again at 0.1.0 after 1.3.4, so 0.x.y is newer than 1.x.y.
fn era(major: u64, minor: u64) -> bool {
    major == 0 && minor > 0
}

/// Renstek Launcher writes where it is to %APPDATA%\Renstek\launcher.json. While that program exists it does the updates, not this app.
fn has_launcher(json: &str) -> bool {
    serde_json::from_str::<Value>(json).ok().and_then(|v| Some(std::path::Path::new(v.get("exe")?.as_str()?).is_file())) == Some(true)
}
fn launcher() -> bool {
    cfg!(all(windows, not(feature = "selftest")))
        && std::env::var_os("APPDATA").and_then(|d| std::fs::read_to_string(std::path::Path::new(&d).join("Renstek").join("launcher.json")).ok()).is_some_and(|t| has_launcher(&t))
}

/// Asks the project's latest release for a newer version. Returns its number.
#[tauri::command]
async fn update_check(app: AppHandle, found: State<'_, Found>) -> Result<Option<String>, String> {
    if launcher() {
        return Ok(None);
    }
    let u = app
        .updater_builder()
        .version_comparator(|now, new| {
            let (a, b) = (era(new.version.major, new.version.minor), era(now.major, now.minor));
            a > b || a == b && new.version > now
        })
        .build()
        .map_err(text)?
        .check()
        .await
        .map_err(text)?;
    let version = u.as_ref().map(|u| shown(&u.version));
    *found.0.lock().unwrap() = u;
    Ok(version)
}

/// Loads and installs what update_check found, then starts the new version. A file without the project's signature is refused.
#[tauri::command]
async fn update_install(app: AppHandle, found: State<'_, Found>) -> Result<(), String> {
    let u = found.0.lock().unwrap().clone().ok_or("nothing found")?;
    let (mut got, mut shown) = (0u64, 101u64);
    let bytes = u
        .download(
            |n, all| {
                got += n as u64;
                let pct = all.filter(|a| *a > 0).map_or(0, |a| got * 100 / a);
                if pct != shown {
                    shown = pct;
                    tell(&app, json!({ "type": "update", "state": "load", "pct": pct }));
                }
            },
            || {},
        )
        .await
        .map_err(text)?;
    tell(&app, json!({ "type": "update", "state": "install", "pct": 100 }));
    u.install(bytes).map_err(text)?; // on Windows the installer closes the app and starts it again
    app.restart()
}

/// Lets the player choose where to keep the backup. False: cancelled.
#[tauri::command]
async fn save(app: AppHandle, name: String, content: String) -> Result<bool, String> {
    let Some(path) = app.dialog().file().set_file_name(name).add_filter("JSON", &["json"]).blocking_save_file() else {
        return Ok(false);
    };
    std::fs::write(path.into_path().map_err(text)?, content).map_err(text)?;
    Ok(true)
}

/// Opens a link of the page in the browser or the mail program.
#[tauri::command]
fn open(app: AppHandle, url: String) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("mailto:") {
        return Err("not a link".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(text)
}

/// The one-time code in the browser's request; "-" when it came back without one. None: some other request.
fn code_of(request: &str) -> Option<String> {
    let q = request.strip_prefix("GET /?")?.split(' ').next()?;
    let code = q.split('&').find_map(|p| p.strip_prefix("code="));
    let ok = |c: &&str| (8..=200).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    Some(code.filter(ok).unwrap_or("-").into())
}
fn answer(mut s: TcpStream) -> Option<String> {
    s.set_nonblocking(false).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    let (mut got, mut part) = (vec![], [0; 2048]);
    while got.len() < 16384 && !got.windows(4).any(|w| w == b"\r\n\r\n") {
        match s.read(&mut part) {
            Ok(n) if n > 0 => got.extend_from_slice(&part[..n]),
            _ => break,
        }
    }
    let code = code_of(&String::from_utf8_lossy(&got));
    let page = "<!doctype html><meta charset=utf-8><title>ninedarter</title><body style='font:18px system-ui;text-align:center;padding:30vh 24px'><p>ninedarter'a dönebilirsin, bu sekmeyi kapat.<p>You can go back to ninedarter and close this tab.";
    let head = if code.is_some() { "200 OK" } else { "404 Not Found" };
    let _ = write!(s, "HTTP/1.1 {head}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{page}", page.len());
    code
}
/// Signing in with Google happens in the browser. It brings a one-time code to this computer's own address (back.html);
/// only the page that asked for it can use it. Waits ten minutes, or until the player starts again.
#[tauri::command]
fn google_port(app: AppHandle) -> Result<u16, String> {
    static TURN: AtomicU64 = AtomicU64::new(0);
    let l = TcpListener::bind(("127.0.0.1", 0)).map_err(text)?;
    l.set_nonblocking(true).map_err(text)?;
    let port = l.local_addr().map_err(text)?.port();
    let (turn, end) = (TURN.fetch_add(1, SeqCst) + 1, Instant::now() + Duration::from_secs(600));
    std::thread::spawn(move || {
        while Instant::now() < end && TURN.load(SeqCst) == turn {
            let Ok((s, _)) = l.accept() else {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            };
            if let Some(code) = answer(s) {
                tell(&app, json!({ "type": "signin", "code": code }));
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
                return;
            }
        }
    });
    Ok(port)
}

thread_local!(static AWAKE: RefCell<Option<keepawake::KeepAwake>> = const { RefCell::new(None) });

/// Keeps the screen on during a match. Not async: Windows ties this to the thread, and commands like this one run on the main thread.
#[tauri::command]
fn keep_awake(on: bool) -> Result<(), String> {
    AWAKE.with_borrow_mut(|k| {
        if !on {
            *k = None;
        } else if k.is_none() {
            let b = keepawake::Builder::default().display(true).idle(true).reason("Darts match").app_name("ninedarter").app_reverse_domain("com.renstek.ninedarter").create();
            *k = Some(b.map_err(text)?);
        }
        Ok(())
    })
}

/// Linux: the web view there has no voice, the system's speech service has one.
#[tauri::command]
fn speak(words: String, lang: String) {
    #[cfg(target_os = "linux")]
    std::thread::spawn(move || {
        let say = |args: &[&str]| std::process::Command::new("spd-say").env_remove("LD_LIBRARY_PATH").args(args).status();
        let _ = say(&["-C"]);
        let _ = say(&["-l", &lang, "--", &words]);
    });
    #[cfg(not(target_os = "linux"))]
    let _ = (words, lang);
}

#[cfg(feature = "selftest")]
#[tauri::command]
fn report(line: String) {
    use std::io::Write;
    let p = std::env::temp_dir().join("nd-report.txt");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{line}");
    }
}

/// Linux: the web view only offers the camera when asked to.
#[cfg(target_os = "linux")]
fn allow_camera(w: &tauri::WebviewWindow) {
    let _ = w.with_webview(|w| {
        use webkit2gtk::{glib::prelude::*, PermissionRequestExt, SettingsExt, UserMediaPermissionRequest, WebViewExt};
        let view = w.inner();
        if let Some(s) = WebViewExt::settings(&view) {
            s.set_enable_media_stream(true);
            s.set_enable_webrtc(true);
        }
        view.connect_permission_request(|_, r| {
            let camera = r.is::<UserMediaPermissionRequest>();
            if camera {
                r.allow();
            }
            camera
        });
    });
}

fn main() {
    let b = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Found::default());
    #[cfg(not(feature = "selftest"))]
    let b = b.invoke_handler(tauri::generate_handler![update_check, update_install, save, open, google_port, keep_awake, speak]);
    #[cfg(feature = "selftest")]
    let b = b.invoke_handler(tauri::generate_handler![update_check, update_install, save, open, google_port, keep_awake, speak, report]);
    b.setup(|app| {
        let about = json!({ "version": shown(&app.package_info().version.to_string()), "os": std::env::consts::OS, "launcher": launcher() });
        #[allow(unused_mut)]
        let mut script = format!("window.NDDesk={{...{about},call:(c,a)=>window.__TAURI_INTERNALS__.invoke(c,a)}};");
        #[cfg(feature = "selftest")]
        script.push_str(include_str!("../test/page.js"));
        let _w = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
            .title("ninedarter")
            .inner_size(1120.0, 800.0)
            .min_inner_size(360.0, 560.0)
            .center()
            .initialization_script(script)
            .on_navigation(|u| u.scheme() == "tauri" || u.host_str() == Some("tauri.localhost") || u.as_str() == "about:blank")
            .build()?;
        #[cfg(target_os = "linux")]
        allow_camera(&_w);
        Ok(())
    })
    .run(tauri::generate_context!())
    .expect("ninedarter could not start");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_codes_come_back() {
        let code = |p: &str| code_of(&format!("GET {p} HTTP/1.1\r\n\r\n"));
        assert_eq!(code("/?code=good-code-1").as_deref(), Some("good-code-1"));
        assert_eq!(code("/?error=1").as_deref(), Some("-"));
        assert_eq!(code("/?code=a%22b%3Cscript").as_deref(), Some("-"));
        assert_eq!(code("/favicon.ico"), None);
    }
    #[test]
    fn launcher_counts_only_while_it_exists() {
        let exe = std::env::current_exe().unwrap();
        assert!(has_launcher(&json!({ "exe": exe, "apps": [] }).to_string()));
        assert!(!has_launcher(&json!({ "exe": exe.with_file_name("gone.exe") }).to_string()));
        assert!(!has_launcher("{}") && !has_launcher("") && !has_launcher("{\"exe\":\"\"}"));
    }
}
