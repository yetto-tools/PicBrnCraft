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

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{OnceLock, RwLock};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Es,
    En,
}

static LANG: AtomicU8 = AtomicU8::new(0);

/// El texto en el idioma actual: `t!("español", "english")`.
/// Con un paquete de idioma activo (ver más abajo) se busca la traducción por el texto en español; si no está, sale el inglés.
macro_rules! t {
    ($es:literal, $en:literal $(,)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::Es => $es,
            $crate::i18n::Lang::En => $crate::i18n::pick($es, $en),
        }
    };
}

/// Como `format!`, con una plantilla por idioma y los mismos argumentos.
/// Un paquete de idioma puede traducir la plantilla con `{}`, `{0}` y `{nombre}`; sin formatos como `{:04X}`.
macro_rules! tf {
    ($es:literal, $en:literal $(, $($args:tt)*)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::Es => format!($es $(, $($args)*)?),
            $crate::i18n::Lang::En => match $crate::i18n::pack_text($es) {
                Some(template) => {
                    #[allow(unused_mut)]
                    let mut values = $crate::i18n::Args::default();
                    tf_args!(values; $($($args)*)?);
                    match $crate::i18n::fill(template, &values) {
                        Some(text) => text,
                        None => format!($en $(, $($args)*)?),
                    }
                }
                None => format!($en $(, $($args)*)?),
            },
        }
    };
}

/// Reúne los argumentos de `tf!` (posicionales y `nombre = valor`) para rellenar la plantilla de un paquete.
macro_rules! tf_args {
    ($values:ident;) => {};
    ($values:ident; $name:ident = $value:expr $(, $($rest:tt)*)?) => {
        $values.named(stringify!($name), show_arg!(&$value));
        tf_args!($values; $($($rest)*)?);
    };
    ($values:ident; $value:expr $(, $($rest:tt)*)?) => {
        $values.positional(show_arg!(&$value));
        tf_args!($values; $($($rest)*)?);
    };
}

pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == 1 {
        Lang::En
    } else {
        Lang::Es
    }
}

/// Pone uno de los dos idiomas incluidos y desactiva el paquete que hubiera.
fn set(l: Lang) {
    *ACTIVE.write().unwrap() = None;
    LANG.store((l == Lang::En) as u8, Ordering::Relaxed);
}

/// Pone un paquete de idioma. Lo que el paquete no traduce sale en inglés.
fn set_pack(pack: &'static Pack) {
    LANG.store(1, Ordering::Relaxed);
    *ACTIVE.write().unwrap() = Some(pack);
}

// ───────────────────────── Paquetes de idioma (archivos .json, sin recompilar) ─────────────────────────

/// Un idioma extra cargado de un archivo `.json`:
///
/// ```json
/// { "code": "fr-FR", "name": "Français", "texts": { "Programar": "Programmer", "Hecho": "" } }
/// ```
///
/// Cada texto se identifica por su versión en español (la clave); un valor vacío o ausente sale en inglés.
/// Se buscan en `lang\` junto al .exe y en `%APPDATA%\PicBrnCraft\idiomas\` (esta última manda con el mismo código).
/// `PicBrnCraft cli lang-template fr-FR "Français"` crea el archivo de partida con todos los textos.
pub struct Pack {
    pub code: String,
    pub name: String,
    texts: HashMap<String, &'static str>,
}

static ACTIVE: RwLock<Option<&'static Pack>> = RwLock::new(None);

/// Todos los textos del programa (español → inglés), sacados de `t!` y `tf!` al compilar (`build.rs`).
const STRINGS: &str = include_str!(concat!(env!("OUT_DIR"), "/strings.json"));

/// Los nombres de fusibles y opciones que vienen de los datos del chip, que también se pueden traducir en un paquete.
const DATA_LABELS: [(&str, &str); 9] = [
    ("Oscilador", "Oscillator"),
    ("Activado", "Enabled"),
    ("Activada", "Enabled"),
    ("Activo", "Enabled"),
    ("Habilitado", "Enabled"),
    ("Desactivado", "Disabled"),
    ("Desactivada", "Disabled"),
    ("Inactivo", "Disabled"),
    ("Protección código", "Code protection"),
];

/// Carpetas donde buscar paquetes, de menor a mayor prioridad.
fn pack_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("lang"))) {
        dirs.push(dir);
    }
    dirs.push(crate::settings::data_dir().join("idiomas"));
    dirs
}

/// Lee un paquete. `Err` dice qué le pasa al archivo.
fn read_pack(file: &Path) -> Result<Pack, String> {
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let code = json["code"].as_str().map(str::trim).filter(|c| !c.is_empty()).ok_or("falta \"code\"")?.to_string();
    if matches!(code.to_ascii_lowercase().split(['-', '_']).next(), Some("es" | "en")) {
        return Err("es y en ya vienen incluidos".into());
    }
    let name = json["name"].as_str().map(str::trim).filter(|n| !n.is_empty()).unwrap_or(&code).to_string();
    let texts = json["texts"]
        .as_object()
        .ok_or("falta \"texts\"")?
        .iter()
        .filter_map(|(es, tr)| {
            let tr = tr.as_str()?.trim_end_matches(['\r', '\n']);
            (!tr.is_empty()).then(|| (es.clone(), &*Box::leak(tr.to_string().into_boxed_str())))
        })
        .collect();
    Ok(Pack { code, name, texts })
}

/// Los paquetes encontrados (se leen una vez; un archivo nuevo se ve al reiniciar).
pub fn packs() -> &'static [&'static Pack] {
    static PACKS: OnceLock<Vec<&'static Pack>> = OnceLock::new();
    PACKS.get_or_init(|| {
        let mut found: Vec<&'static Pack> = Vec::new();
        for dir in pack_dirs() {
            let Ok(entries) = std::fs::read_dir(dir) else { continue };
            let mut files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")))
                .collect();
            files.sort();
            for file in files {
                match read_pack(&file) {
                    Ok(pack) => {
                        found.retain(|p| !p.code.eq_ignore_ascii_case(&pack.code));
                        found.push(Box::leak(Box::new(pack)));
                    }
                    Err(e) => eprintln!("Idioma ignorado / Language ignored: {}: {e}", file.display()),
                }
            }
        }
        found
    })
}

fn pack_by_code(code: &str) -> Option<&'static Pack> {
    let code = code.trim().replace('_', "-");
    packs().iter().copied().find(|p| p.code.eq_ignore_ascii_case(&code))
}

/// El código del paquete activo, si hay uno.
pub fn active_pack() -> Option<&'static str> {
    ACTIVE.read().unwrap().map(|p| p.code.as_str())
}

/// La traducción de un texto en el paquete activo.
pub fn pack_text(es: &str) -> Option<&'static str> {
    ACTIVE.read().unwrap().and_then(|p| p.texts.get(es).copied())
}

/// El texto de `t!` cuando no es español: el del paquete activo o, si no lo tiene, el inglés.
pub fn pick(es: &str, en: &'static str) -> &'static str {
    pack_text(es).unwrap_or(en)
}

/// El texto de un argumento de `tf!`: con `Display` si lo tiene y, si no (un `Option` mostrado con `{:?}`), con `Debug`.
/// Una plantilla de paquete con formato (`{:?}`) no se rellena de todos modos: usa el inglés.
macro_rules! show_arg {
    ($value:expr) => {{
        #[allow(unused_imports)]
        use $crate::i18n::{ViaDebug as _, ViaDisplay as _};
        (&$crate::i18n::Show($value)).show()
    }};
}

pub struct Show<'a, T: ?Sized>(pub &'a T);

pub trait ViaDisplay {
    fn show(&self) -> String;
}
impl<T: std::fmt::Display + ?Sized> ViaDisplay for Show<'_, T> {
    fn show(&self) -> String {
        self.0.to_string()
    }
}

pub trait ViaDebug {
    fn show(&self) -> String;
}
impl<T: std::fmt::Debug + ?Sized> ViaDebug for &Show<'_, T> {
    fn show(&self) -> String {
        format!("{:?}", self.0)
    }
}

/// Argumentos de un `tf!` ya convertidos a texto.
#[derive(Default)]
pub struct Args {
    positional: Vec<String>,
    named: Vec<(&'static str, String)>,
}

impl Args {
    pub fn positional(&mut self, value: String) {
        self.positional.push(value);
    }
    pub fn named(&mut self, name: &'static str, value: String) {
        self.named.push((name, value));
    }
}

/// Rellena la plantilla de un paquete: `{}` (en orden), `{0}` y `{nombre}`; `{{` y `}}` son llaves. `None` si
/// usa un formato (`{:04X}`) o un argumento que no existe: entonces `tf!` usa el inglés.
pub fn fill(template: &str, args: &Args) -> Option<String> {
    let mut out = String::with_capacity(template.len() + 16);
    let mut next = 0;
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let mut key = String::new();
                loop {
                    match chars.next()? {
                        '}' => break,
                        ch => key.push(ch),
                    }
                }
                let value = if key.is_empty() {
                    next += 1;
                    args.positional.get(next - 1)?
                } else if let Ok(i) = key.parse::<usize>() {
                    args.positional.get(i)?
                } else if key.chars().all(|ch| ch.is_alphanumeric() || ch == '_') {
                    &args.named.iter().find(|(n, _)| *n == key)?.1
                } else {
                    return None;
                };
                out.push_str(value);
            }
            _ => out.push(c),
        }
    }
    Some(out)
}

/// Plantilla para traducir: todos los textos del programa con su versión en inglés como punto de partida.
pub fn template(code: &str, name: &str) -> String {
    let mut texts: serde_json::Map<String, serde_json::Value> = serde_json::from_str(STRINGS).unwrap_or_default();
    for (es, en) in DATA_LABELS {
        texts.entry(es.to_string()).or_insert_with(|| en.into());
    }
    let json = serde_json::json!({ "code": code, "name": name, "texts": texts });
    serde_json::to_string_pretty(&json).unwrap_or_default()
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

/// Lo elegido a mano entre español e inglés; `None` es «automático» (el de Windows) o un paquete (`active_pack`).
pub fn choice() -> Option<Lang> {
    stored(&path())
}

/// Aplica un código: un paquete con ese código o, si no, `es`/`en`. `false` si no es ninguno.
fn apply(code: &str) -> bool {
    if let Some(pack) = pack_by_code(code) {
        set_pack(pack);
        true
    } else if let Some(l) = parse(code) {
        set(l);
        true
    } else {
        false
    }
}

/// Se llama al arrancar, antes de mostrar nada.
pub fn init() {
    let forced = std::env::var("PICBRNCRAFT_LANG").ok().is_some_and(|v| apply(&v));
    let saved = || std::fs::read_to_string(path()).ok().is_some_and(|t| apply(&t));
    if !forced && !saved() {
        set(system());
    }
}

/// Un nombre de fusible u opción que viene de los datos del chip (`chips.cid`, en español) tal como se muestra:
/// en inglés se traducen los nombres conocidos; el resto (WDT, HS, MCLRE...) ya es igual en los dos idiomas.
/// Solo para mostrar: la lógica (`fusehelp`, valores guardados) sigue usando el texto original.
pub fn label(name: &str) -> std::borrow::Cow<'_, str> {
    if lang() == Lang::Es {
        return name.into();
    }
    if let Some(text) = pack_text(name) {
        return text.into();
    }
    match name {
        "Oscilador" => "Oscillator",
        "Activado" | "Activada" | "Activo" | "Habilitado" => "Enabled",
        "Desactivado" | "Desactivada" | "Inactivo" | "Deshabilitado" => "Disabled",
        "Protección código" => "Code protection",
        "Protección EEPROM" => "EEPROM protection",
        _ => return name.into(),
    }
    .into()
}

/// Elige un paquete de idioma desde el menú y lo recuerda.
pub fn choose_pack(code: &str) -> std::io::Result<()> {
    let Some(pack) = pack_by_code(code) else {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, code.to_string()));
    };
    set_pack(pack);
    let file = path();
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(file, format!("{}\n", pack.code))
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

    fn args(positional: &[&str], named: &[(&'static str, &str)]) -> Args {
        let mut a = Args::default();
        positional.iter().for_each(|v| a.positional(v.to_string()));
        named.iter().for_each(|(n, v)| a.named(n, v.to_string()));
        a
    }

    #[test]
    fn a_pack_template_takes_positional_and_named_values() {
        let a = args(&["COM3", "7"], &[("e", "boom")]);
        assert_eq!(fill("Port {} : {e} ({1}) {{ok}}", &a).as_deref(), Some("Port COM3 : boom (7) {ok}"));
        assert_eq!(fill("{} {}", &a).as_deref(), Some("COM3 7"));
        assert_eq!(fill("sans arguments", &a).as_deref(), Some("sans arguments"));
        // Formatos, argumentos que faltan o llaves sin cerrar: no se rellena (tf! usa el inglés).
        assert_eq!(fill("{:04X}", &a), None);
        assert_eq!(fill("{nope}", &a), None);
        assert_eq!(fill("{} {} {}", &a), None);
        assert_eq!(fill("abierta {", &a), None);
    }

    #[test]
    fn the_template_lists_the_program_texts_and_the_data_labels() {
        let json: serde_json::Value = serde_json::from_str(&template("fr-FR", "Français")).unwrap();
        assert_eq!(json["code"], "fr-FR");
        let texts = json["texts"].as_object().unwrap();
        assert!(texts.len() > 500, "{} textos", texts.len());
        assert_eq!(texts["Listo"], "Ready");
        assert_eq!(texts["Oscilador"], "Oscillator");
        assert!(texts.keys().any(|k| k.contains('{')), "las plantillas de tf! también");
    }

    #[test]
    fn a_pack_file_needs_a_code_and_cannot_replace_the_built_in_languages() {
        let dir = std::env::temp_dir().join(format!("picbrncraft-pack-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: &str| {
            let f = dir.join(name);
            std::fs::write(&f, text).unwrap();
            read_pack(&f)
        };
        let ok = write("a.json", r#"{"code":"fr-FR","name":"Français","texts":{"Listo":"Prêt","Vacío":""}}"#).unwrap();
        assert_eq!((ok.code.as_str(), ok.name.as_str()), ("fr-FR", "Français"));
        assert_eq!(ok.texts.get("Listo").copied(), Some("Prêt"));
        assert!(!ok.texts.contains_key("Vacío"), "un valor vacío es «sin traducir»");
        assert!(write("b.json", r#"{"name":"x","texts":{}}"#).is_err());
        assert!(write("c.json", r#"{"code":"en-GB","texts":{}}"#).is_err());
        assert!(write("d.json", "no es json").is_err());
        let _ = std::fs::remove_dir_all(dir);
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
