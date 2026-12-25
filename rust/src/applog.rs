//! Small support log: %APPDATA%\SiR RGB Commander\app.log (kept under 512 KB; the previous one is app.old.log).
use std::io::Write;
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

fn dir() -> std::path::PathBuf {
    std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("SiR RGB Commander")
}

pub fn path() -> std::path::PathBuf { dir().join("app.log") }

pub fn log(msg: &str) {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let p = path();
    if std::fs::metadata(&p).map(|m| m.len() > 512 * 1024).unwrap_or(false) { let _ = std::fs::rename(&p, dir().join("app.old.log")); }
    let _ = std::fs::create_dir_all(dir());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "{} {}", crate::hardware::chrono_now(), msg);
    }
}

/// Records panics (from any thread) in the log before the default handler runs.
pub fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        log(&format!("PANIC in thread '{thread}': {info}"));
        prev(info);
    }));
}
