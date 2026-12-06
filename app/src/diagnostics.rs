//! Registro local por proceso. Es independiente de la consola y de la salida JSON de la CLI.

use serde_json::json;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

struct Session {
    path: PathBuf,
    file: Mutex<File>,
}

static SESSION: OnceLock<Session> = OnceLock::new();

pub fn init(mode: &str) {
    let dir = crate::settings::data_dir().join("logs");
    let now = chrono::Utc::now();
    let path = dir.join(format!("{}-{}-{mode}.jsonl", now.format("%Y%m%dT%H%M%S%.9fZ"), std::process::id()));
    let result = fs::create_dir_all(dir).and_then(|()| OpenOptions::new().append(true).create_new(true).open(&path));
    match result {
        Ok(file) => {
            let _ = SESSION.set(Session { path, file: Mutex::new(file) });
        }
        Err(error) => {
            eprintln!("PicBrnCraft diagnostics: {error}");
            return;
        }
    }
    event(
        "INFO",
        "session.start",
        &format!(
            "version={} build={} mode={mode} os={} arch={}",
            env!("CARGO_PKG_VERSION"),
            option_env!("PICBRNCRAFT_BUILD").filter(|b| !b.is_empty()).unwrap_or("-"),
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
    );
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let location = panic.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let message =
            panic.payload().downcast_ref::<String>().map(String::as_str).or_else(|| panic.payload().downcast_ref::<&str>().copied());
        event("ERROR", "panic", &format!("{location} {}", message.unwrap_or("")));
        previous(panic);
    }));
}

/// Carpeta donde quedan los registros de todas las sesiones.
pub fn dir() -> PathBuf {
    crate::settings::data_dir().join("logs")
}

/// Abre la carpeta de registros en el Explorador (la crea si aún no existe).
pub fn open_dir() {
    let dir = dir();
    let _ = fs::create_dir_all(&dir);
    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
}

pub fn path() -> Option<&'static Path> {
    SESSION.get().map(|session| session.path.as_path())
}

pub fn event(level: &str, event: &str, message: &str) {
    if let Some(session) = SESSION.get() {
        if let Ok(mut file) = session.file.lock() {
            if let Err(error) = write_event(&mut *file, level, event, message) {
                eprintln!("PicBrnCraft diagnostics: {error}");
            }
        }
    }
}

fn write_event(file: &mut impl Write, level: &str, event: &str, message: &str) -> io::Result<()> {
    let entry = json!({
        "time": chrono::Utc::now().to_rfc3339(),
        "level": level,
        "event": event,
        "message": message,
    });
    writeln!(file, "{entry}")
}
