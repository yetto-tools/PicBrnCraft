//! Idiomas de la interfaz: español (es-GT, el principal) e inglés (en-US).
//!
//! Cada texto lleva sus dos versiones juntas, así no puede faltar una:
//!
//! ```ignore
//! ui.button(t!("Programar", "Program"));
//! tf!("{n} chips", "{n} chips");   // como `format!`
//! ```
//!
//! El idioma sale, por este orden, de `PICBRNCRAFT_LANG` (`es` o `en`), de lo elegido en el menú «🌐 Idioma · Language»
//! (`%APPDATA%\PicBrnCraft\idioma.txt`) o del idioma de Windows. Va en su propio archivo y no en `config.json`
//! porque una copia anterior del programa (la de la extensión de VS Code) lo reescribe sin los campos que no conoce.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Es,
    En,
}

static LANG: AtomicU8 = AtomicU8::new(0);

/// El texto en el idioma actual: `t!("español", "english")`.
macro_rules! t {
    ($es:literal, $en:literal $(,)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::Es => $es,
            $crate::i18n::Lang::En => $en,
        }
    };
}

/// Como `format!`, con una plantilla por idioma y los mismos argumentos.
macro_rules! tf {
    ($es:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::Es => format!($es $(, $arg)*),
            $crate::i18n::Lang::En => format!($en $(, $arg)*),
        }
    };
}

pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == 1 {
        Lang::En
    } else {
        Lang::Es
    }
}

fn set(l: Lang) {
    LANG.store((l == Lang::En) as u8, Ordering::Relaxed);
}

/// `es`, `es-GT`, `en_US`... Cualquier otra cosa no es una elección.
fn parse(text: &str) -> Option<Lang> {
    let code = text.trim().to_ascii_lowercase();
    match code.split(['-', '_']).next() {
        Some("es") => Some(Lang::Es),
        Some("en") => Some(Lang::En),
        _ => None,
    }
}

/// El idioma de un LANGID de Windows: inglés solo si lo es; cualquier otro, el principal.
fn from_langid(id: u16) -> Lang {
    const ENGLISH: u16 = 0x09;
    if id & 0x3FF == ENGLISH {
        Lang::En
    } else {
        Lang::Es
    }
}

/// El idioma en que Windows muestra sus menús.
fn system() -> Lang {
    #[cfg(windows)]
    {
        // SAFETY: sin argumentos ni punteros.
        from_langid(unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() })
    }
    #[cfg(not(windows))]
    {
        std::env::var("LANG").ok().and_then(|v| parse(&v)).unwrap_or(Lang::Es)
    }
}

fn path() -> PathBuf {
    crate::settings::data_dir().join("idioma.txt")
}

fn stored(file: &Path) -> Option<Lang> {
    std::fs::read_to_string(file).ok().and_then(|t| parse(&t))
}

/// Lo elegido a mano; `None` es «automático» (el de Windows).
pub fn choice() -> Option<Lang> {
    stored(&path())
}

/// Se llama al arrancar, antes de mostrar nada.
pub fn init() {
    let forced = std::env::var("PICBRNCRAFT_LANG").ok().and_then(|v| parse(&v));
    set(forced.or_else(choice).unwrap_or_else(system));
}

/// Cambia el idioma desde el menú y lo recuerda. `None` vuelve al de Windows.
pub fn choose(choice: Option<Lang>) -> std::io::Result<()> {
    set(choice.unwrap_or_else(system));
    let file = path();
    match choice {
        None => match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
        Some(l) => {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(file, if l == Lang::En { "en-US\n" } else { "es-GT\n" })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_codes_and_falls_back_to_spanish() {
        for code in ["es", "es-GT", "es_MX", " ES-es \n"] {
            assert_eq!(parse(code), Some(Lang::Es), "{code}");
        }
        assert_eq!(parse("en-US"), Some(Lang::En));
        assert_eq!(parse("fr-FR"), None);
        // LANGID: es-GT 0x100A, es-ES 0x0C0A, en-US 0x0409, en-GB 0x0809, fr-FR 0x040C
        assert_eq!(from_langid(0x100A), Lang::Es);
        assert_eq!(from_langid(0x0C0A), Lang::Es);
        assert_eq!(from_langid(0x0409), Lang::En);
        assert_eq!(from_langid(0x0809), Lang::En);
        assert_eq!(from_langid(0x040C), Lang::Es, "otro idioma: el principal");
    }

    #[test]
    fn a_missing_or_unknown_choice_is_automatic() {
        let file = std::env::temp_dir().join(format!("picbrncraft-idioma-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&file);
        assert_eq!(stored(&file), None);
        std::fs::write(&file, "en-US\n").unwrap();
        assert_eq!(stored(&file), Some(Lang::En));
        std::fs::write(&file, "klingon").unwrap();
        assert_eq!(stored(&file), None);
        let _ = std::fs::remove_file(file);
    }
}
