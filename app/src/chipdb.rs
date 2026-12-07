//! Base de datos de chips en el formato de texto `chipdata.cid` del K150.
//!
//! Cada chip es un bloque `Clave=Valor` que empieza en `CHIPname=` y termina en
//! una línea vacía, más líneas `LISTn FUSEm "Nombre" "Opción"=HEX ...` que
//! describen los fusibles. Ver MECHANICS.md.

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoreFamily {
    Bit12,
    Bit14,
    Bit16,
}

impl CoreFamily {
    pub fn word_mask(self) -> u16 {
        match self {
            CoreFamily::Bit12 => 0x0FFF,
            CoreFamily::Bit14 => 0x3FFF,
            CoreFamily::Bit16 => 0xFFFF,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            CoreFamily::Bit12 => "12 bits",
            CoreFamily::Bit14 => "14 bits",
            CoreFamily::Bit16 => "16 bits (18F)",
        }
    }
}

#[derive(Clone, Debug)]
pub struct FuseOption {
    pub name: String,
    pub value: u16,
}

#[derive(Clone, Debug)]
pub struct FuseList {
    /// Índice de palabra de fusibles (0 = FUSE1).
    pub fuse: usize,
    pub name: String,
    pub options: Vec<FuseOption>,
}

impl FuseList {
    /// Bits que distinguen las opciones de esta lista.
    pub fn mask(&self) -> u16 {
        let mut and = 0xFFFFu16;
        let mut or = 0u16;
        for o in &self.options {
            and &= o.value;
            or |= o.value;
        }
        and ^ or
    }

    /// Opción cuyo patrón coincide con el valor actual de la palabra.
    pub fn selected(&self, word: u16) -> Option<usize> {
        let m = self.mask();
        self.options.iter().position(|o| (o.value & m) == (word & m))
    }

    /// Aplica una opción a la palabra: limpia los bits de la lista y pone los de la opción.
    pub fn apply(&self, word: u16, option: usize) -> u16 {
        let m = self.mask();
        match self.options.get(option) {
            Some(o) => (word & !m) | (o.value & m),
            None => word,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Chip {
    pub name: String,
    pub include: bool,
    /// Texto `KITSRUS.COM=` (encapsulado: 8pin, 14pin, 18pin, 28Npin, 40pin, 0pin).
    pub socket: String,
    pub erase_mode: u8,
    pub flash: bool,
    pub power_sequence: String,
    pub program_delay: u8,
    pub program_tries: u8,
    pub panel_sizing: u8,
    pub core_type: String,
    pub rom_size: u32,
    pub eeprom_size: u32,
    pub fuse_blank: Vec<u16>,
    pub cp_warn: bool,
    pub cal_word: bool,
    pub band_gap: bool,
    pub icsp_only: bool,
    pub chip_id: u16,
    pub lists: Vec<FuseList>,
    /// Chip agregado por la persona (lista propia `user_chips.cid`), no de la lista base.
    pub user: bool,
}

impl Chip {
    pub fn family(&self) -> CoreFamily {
        let c = self.core_type.to_ascii_lowercase();
        if c.starts_with("bit16") {
            CoreFamily::Bit16
        } else if c.starts_with("bit12") || c == "newf12b" {
            CoreFamily::Bit12
        } else {
            CoreFamily::Bit14
        }
    }

    /// Número de núcleo que espera el firmware (tablas en 0x050/0x05D/0x07E/0x09D de epk150.hex).
    /// Es la tabla de MicroBrn (Microbrn.exe del EP2, 0x477A7C): compara CoreType en mayúsculas y lo que no
    /// reconoce, NEWF12B incluido, va a 11. El firmware lo confirma: 8 y 11 usan las mismas rutinas
    /// (Flash de 12 bits: BIT12_B y NEWF12B), y 0–2 siguen a picpro (0 = 18F6x2x, 2 = 18Fxx2/xx8).
    pub fn core_type_code(&self) -> u8 {
        match self.core_type.to_ascii_lowercase().as_str() {
            "bit16_c" => 0,
            "bit16_a" => 1,
            "bit16_b" => 2,
            "bit14_g" => 3,
            "bit12_a" => 4,
            "bit14_a" => 5,
            "bit14_b" => 6,
            "bit14_c" => 7,
            "bit12_b" => 8,
            "bit14_e" => 9,
            "bit14_f" => 10,
            "bit14_h" => 12,
            // NEWF12B, BIT14_D y cualquier otro nombre.
            _ => 11,
        }
    }

    /// Secuencia de encendido para el firmware (0..4) y si lleva retardo Vcc/Vpp.
    pub fn power_code(&self) -> (u8, bool) {
        match self.power_sequence.to_ascii_lowercase().as_str() {
            "vcc" => (0, false),
            "vccvpp1" => (1, false),
            "vccvpp2" => (2, false),
            "vpp1vcc" => (3, false),
            "vpp2vcc" => (4, false),
            "vccfastvpp1" => (1, true),
            "vccfastvpp2" => (2, true),
            // Nombres propios de esta app (el firmware los admite: secuencia 3/4 con bit 3).
            "vpp1fastvcc" => (3, true),
            "vpp2fastvcc" => (4, true),
            _ => (1, false),
        }
    }

    /// Chips 16F882..16F887: el firmware P18A no escribe su CONFIG2 (0x2008).
    pub fn is_16f88x(&self) -> bool {
        let n = self.name.to_ascii_uppercase();
        n.len() == 6 && n.starts_with("16F88") && matches!(n.as_bytes()[5], b'2'..=b'7')
    }

    /// CONFIG2 de un 16F88x sin cambios respecto al borrado: BOR4V (bit 8) y WRT (bits 10 y 9) en 1. Los demás bits no cuentan.
    pub fn config2_is_default(&self, c2: u16) -> bool {
        c2 & 0x0700 == 0x0700
    }

    /// CONFIG2 en palabras: BOR4V (bit 8) y WRT (bits 10 y 9). El rango protegido solo se da donde está comprobado
    /// (16F886 y 16F887); en los demás se remite a la hoja de datos.
    pub fn config2_text(&self, c2: u16) -> String {
        let bor = if c2 & 0x0100 != 0 { t!("4,0 V", "4.0 V") } else { t!("2,1 V", "2.1 V") };
        let wrt = (c2 >> 9) & 3;
        let range = match (self.name.to_ascii_uppercase().as_str(), wrt) {
            (_, 3) => t!("sin protección", "no protection"),
            ("16F886" | "16F887", 2) => t!("protege 0000–00FF", "protects 0000–00FF"),
            ("16F886" | "16F887", 1) => t!("protege 0000–07FF", "protects 0000–07FF"),
            ("16F886" | "16F887", _) => t!("protege 0000–0FFF", "protects 0000–0FFF"),
            _ => t!("con protección (ver la hoja de datos)", "protected (see the datasheet)"),
        };
        tf!(
            "Brown-out a {bor} (BOR4V) · protección de escritura de la Flash: {range} (WRT = {wrt:02b})",
            "Brown-out at {bor} (BOR4V) · Flash write protection: {range} (WRT = {wrt:02b})",
            bor = bor,
            range = range,
            wrt = wrt
        )
    }

    pub fn fuse_count(&self) -> usize {
        let from_lists = self.lists.iter().map(|l| l.fuse + 1).max().unwrap_or(0);
        from_lists.max(self.fuse_blank.len()).max(1)
    }

    pub fn blank_fuses(&self) -> Vec<u16> {
        let n = self.fuse_count();
        let mut v = self.fuse_blank.clone();
        let def = self.family().word_mask();
        v.resize(n, def);
        v
    }

    pub fn has_chip_id(&self) -> bool {
        self.chip_id != 0xFFFF && self.chip_id != 0
    }

    /// Compara el ID leído del chip ignorando los 5 bits de revisión.
    pub fn id_matches(&self, read: u16) -> bool {
        (read & 0xFFE0) == (self.chip_id & 0xFFE0)
    }

    /// Familia para agrupar en las listas: "16F887" → "16F", "12CE518" → "12CE".
    pub fn family_group(&self) -> String {
        let digits = self.name.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            return "Otros".into();
        }
        let letters = self.name[digits..].chars().take_while(char::is_ascii_alphabetic).count();
        self.name[..digits + letters].to_ascii_uppercase()
    }

    pub fn pins(&self) -> u32 {
        let digits: String = self.socket.chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse().unwrap_or(0)
    }

    /// Pin del zócalo ZIF de 40 donde va el pin 1 del chip (dibujos del original, ver MECHANICS.md).
    pub fn socket_pin1(&self) -> Option<u32> {
        match self.pins() {
            40 | 28 => Some(1),
            18 => Some(2),
            14 | 8 => Some(13),
            _ => None,
        }
    }

    pub fn description(&self) -> String {
        tf!(
            "{}: ROM {} palabras, EEPROM {} bytes, núcleo {} ({})",
            "{}: ROM {} words, EEPROM {} bytes, core {} ({})",
            self.name,
            self.rom_size,
            self.eeprom_size,
            self.core_type,
            self.family().label()
        )
    }
}

fn parse_hex(s: &str) -> u32 {
    u32::from_str_radix(s.trim(), 16).unwrap_or(0)
}

fn parse_yn(s: &str) -> bool {
    matches!(s.trim().chars().next(), Some('Y') | Some('y') | Some('1'))
}

/// Separa `"WDT" "Enabled"=3FFF "Disabled"=3FFB` en (nombre, opciones).
fn parse_list_tail(tail: &str) -> Option<(String, Vec<FuseOption>)> {
    let mut chars = tail.chars().peekable();
    let mut tokens: Vec<(String, Option<u16>)> = Vec::new();
    while let Some(&c) = chars.peek() {
        if c == '"' {
            chars.next();
            let mut s = String::new();
            for c in chars.by_ref() {
                if c == '"' {
                    break;
                }
                s.push(c);
            }
            let mut val = None;
            if chars.peek() == Some(&'=') {
                chars.next();
                let mut h = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_ascii_hexdigit() {
                        h.push(c);
                        chars.next();
                    } else {
                        break;
                    }
                }
                val = u16::from_str_radix(&h, 16).ok();
            }
            tokens.push((s, val));
        } else {
            chars.next();
        }
    }
    let mut it = tokens.into_iter();
    let (name, _) = it.next()?;
    let options: Vec<FuseOption> = it.filter_map(|(n, v)| v.map(|value| FuseOption { name: n, value })).collect();
    if options.is_empty() {
        None
    } else {
        Some((name, options))
    }
}

fn new_chip(name: &str) -> Chip {
    Chip {
        name: name.trim().to_string(),
        include: true,
        socket: String::new(),
        erase_mode: 0,
        flash: true,
        power_sequence: "VccVpp1".into(),
        program_delay: 10,
        program_tries: 1,
        panel_sizing: 0,
        core_type: "bit14_B".into(),
        rom_size: 0,
        eeprom_size: 0,
        fuse_blank: vec![],
        cp_warn: false,
        cal_word: false,
        band_gap: false,
        icsp_only: false,
        chip_id: 0xFFFF,
        lists: vec![],
        user: false,
    }
}

pub fn parse(text: &str) -> Vec<Chip> {
    let mut chips = Vec::new();
    let mut cur: Option<Chip> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("CHIPname=") {
            if let Some(c) = cur.take() {
                chips.push(c);
            }
            cur = Some(new_chip(rest));
            continue;
        }
        let Some(chip) = cur.as_mut() else { continue };
        if line.starts_with("LIST") {
            // LISTn FUSEm "..." ...
            let mut parts = line.splitn(3, char::is_whitespace);
            let _list = parts.next();
            let fuse = parts.next().unwrap_or("FUSE1");
            let tail = parts.next().unwrap_or("");
            let fidx = fuse.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<usize>().unwrap_or(1).saturating_sub(1);
            if let Some((name, options)) = parse_list_tail(tail) {
                chip.lists.push(FuseList { fuse: fidx, name, options });
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        match k.trim().to_ascii_lowercase().as_str() {
            "include" => chip.include = parse_yn(v),
            "kitsrus.com" => chip.socket = v.to_string(),
            "erasemode" => chip.erase_mode = v.parse().unwrap_or(0),
            "flashchip" => chip.flash = parse_yn(v),
            "powersequence" => chip.power_sequence = v.to_string(),
            "programdelay" => chip.program_delay = v.parse().unwrap_or(10),
            "programflag2" | "programtries" => chip.program_tries = v.parse().unwrap_or(1),
            "panelsizing" => chip.panel_sizing = v.parse().unwrap_or(0),
            "coretype" => chip.core_type = v.to_string(),
            "romsize" => chip.rom_size = parse_hex(v),
            "eepromsize" => chip.eeprom_size = parse_hex(v),
            "fuseblank" => chip.fuse_blank = v.split_whitespace().filter_map(|w| u16::from_str_radix(w, 16).ok()).collect(),
            "cpwarn" => chip.cp_warn = parse_yn(v),
            "calword" => chip.cal_word = parse_yn(v),
            "bandgap" => chip.band_gap = parse_yn(v),
            "icsponly" => chip.icsp_only = parse_yn(v),
            "chipid" => chip.chip_id = u16::from_str_radix(v, 16).unwrap_or(0xFFFF),
            _ => {}
        }
    }
    if let Some(c) = cur.take() {
        chips.push(c);
    }
    chips
}

pub fn load(path: &Path) -> Result<Vec<Chip>, String> {
    let bytes = std::fs::read(path).map_err(|e| tf!("No se pudo leer {}: {e}", "Could not read {}: {e}", path.display(), e = e))?;
    let text = String::from_utf8_lossy(&bytes);
    let chips = parse(&text);
    if chips.is_empty() {
        return Err(tf!("{} no contiene chips (CHIPname=)", "{} contains no chips (CHIPname=)", path.display()));
    }
    Ok(chips)
}

/// La lista de chips propia de PicBrnCraft (%APPDATA%\PicBrnCraft\chips.cid). Es la única que se lee
/// al arrancar; las de MicroBrn solo se usan una vez para importarlas.
pub fn own_db_path() -> std::path::PathBuf {
    crate::settings::data_dir().join("chips.cid")
}

/// Copia una lista de chips (formato chipdata.cid) como lista propia de PicBrnCraft.
pub fn import(from: &Path) -> Result<Vec<Chip>, String> {
    let chips = load(from)?;
    let to = own_db_path();
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| tf!("No se pudo crear {}: {e}", "Could not create {}: {e}", dir.display(), e = e))?;
    }
    let bytes = std::fs::read(from).map_err(|e| tf!("No se pudo leer {}: {e}", "Could not read {}: {e}", from.display(), e = e))?;
    let header = format!(
        "; Lista de chips de PicBrnCraft. Importada de {} ({} chips).\r\n; Se puede editar: un bloque CHIPname=... por chip.\r\n\r\n",
        from.display(),
        chips.len()
    );
    let mut out = header.into_bytes();
    out.extend_from_slice(&bytes);
    std::fs::write(&to, out).map_err(|e| tf!("No se pudo guardar {}: {e}", "Could not save {}: {e}", to.display(), e = e))?;
    Ok(chips)
}

/// Lugares donde puede estar un chipdata.cid de MicroBrn para importarlo la primera vez.
pub fn default_paths() -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            v.push(dir.join("chipdata.cid"));
            v.push(dir.join("..").join("chipdata.cid"));
            v.push(dir.join("..").join("..").join("chipdata.cid"));
        }
    }
    v.push(std::path::PathBuf::from("chipdata.cid"));
    if let Ok(home) = std::env::var("USERPROFILE") {
        v.push(
            Path::new(&home)
                .join("Downloads")
                .join("PROGRAMER K150 PIC")
                .join("K150 Software")
                .join("PIC Programmer Software")
                .join("chipdata.cid"),
        );
    }
    v
}

/// Lista pequeña incluida en el programa, por si no se encuentra un chipdata.cid.
pub fn builtin() -> Vec<Chip> {
    parse(crate::builtin_chips::TEXT)
}

// ---------------- Chips propios (los que la lista base no tiene) ----------------

/// Valores que acepta cada campo, para los menús del editor.
pub const CORE_TYPES: [&str; 13] = [
    "bit12_A", "bit12_B", "NewF12B", "bit14_A", "bit14_B", "bit14_C", "bit14_D", "bit14_E", "bit14_F", "bit14_G", "bit16_A", "bit16_B",
    "bit16_C",
];
pub const POWER_SEQUENCES: [&str; 7] = ["Vcc", "VccVpp1", "VccVpp2", "Vpp1Vcc", "Vpp2Vcc", "VccFastVpp1", "VccFastVpp2"];
pub const SOCKETS: [&str; 7] = ["8pin", "14pin", "18pin", "28Npin", "28Wpin", "40pin", "0pin"];

/// Archivo con los chips agregados por la persona. Se lee después de la lista base y sus
/// chips reemplazan a los de igual nombre.
pub fn user_db_path() -> std::path::PathBuf {
    crate::settings::data_dir().join("user_chips.cid")
}

pub fn load_user() -> Vec<Chip> {
    let path = user_db_path();
    let Ok(bytes) = std::fs::read(&path) else { return vec![] };
    let mut chips = parse(&String::from_utf8_lossy(&bytes));
    for c in chips.iter_mut() {
        c.user = true;
    }
    chips
}

pub fn save_user(chips: &[Chip]) -> Result<(), String> {
    let path = user_db_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| tf!("No se pudo crear {}: {e}", "Could not create {}: {e}", dir.display(), e = e))?;
    }
    let mut text = String::from(
        "; Chips propios de PicBrnCraft (los que la lista base no tiene o que se corrigieron).\r\n\
         ; Mismo formato que chipdata.cid. Se puede editar desde Opciones → Chips propios.\r\n\r\n",
    );
    for c in chips {
        text.push_str(&c.to_cid_block().replace('\n', "\r\n"));
        text.push_str("\r\n");
    }
    std::fs::write(&path, text).map_err(|e| tf!("No se pudo guardar {}: {e}", "Could not save {}: {e}", path.display(), e = e))
}

/// Une la lista base con los chips propios (los propios reemplazan a los de igual nombre).
pub fn merge(mut base: Vec<Chip>, user: Vec<Chip>) -> Vec<Chip> {
    for u in user {
        match base.iter().position(|c| c.name.eq_ignore_ascii_case(&u.name)) {
            Some(i) => base[i] = u,
            None => base.push(u),
        }
    }
    base
}

/// En palabras, qué opciones de la palabra de fusibles `k` cambian entre `want` y `got`:
/// "MCLRE: Activado › Desactivado".
pub fn fuse_differences(chip: &Chip, k: usize, want: u16, got: u16) -> Vec<String> {
    chip.lists
        .iter()
        .filter(|l| l.fuse == k)
        .filter_map(|l| {
            let (a, b) = (l.selected(want), l.selected(got));
            if a == b {
                return None;
            }
            let name =
                |i: Option<usize>| i.map(|i| l.options[i].name.clone()).unwrap_or_else(|| t!("(otro valor)", "(other value)").into());
            Some(format!("{}: {} › {}", l.name, name(a), name(b)))
        })
        .collect()
}

/// Las líneas LISTn FUSEm de una lista de fusibles, como en chipdata.cid.
pub fn lists_to_text(lists: &[FuseList]) -> String {
    let mut out = String::new();
    for (i, l) in lists.iter().enumerate() {
        out.push_str(&format!("LIST{} FUSE{} \"{}\"", i + 1, l.fuse + 1, l.name));
        for o in &l.options {
            out.push_str(&format!(" \"{}\"={:04X}", o.name, o.value));
        }
        out.push('\n');
    }
    out
}

/// Lee líneas LIST...; devuelve las listas y cuántas líneas no se entendieron.
pub fn lists_from_text(text: &str) -> (Vec<FuseList>, usize) {
    let lines: Vec<&str> = text.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    let chips = parse(&format!("CHIPname=X\n{}", lines.join("\n")));
    let lists = chips.into_iter().next().map(|c| c.lists).unwrap_or_default();
    let bad = lines.len().saturating_sub(lists.len());
    (lists, bad)
}

impl Chip {
    /// Un chip en blanco para empezar a llenarlo en el editor.
    pub fn empty(name: &str) -> Chip {
        let mut c = new_chip(name);
        c.socket = "40pin".into();
        c.erase_mode = 2;
        c.program_delay = 50;
        c.fuse_blank = vec![0x3FFF];
        c.user = true;
        c
    }

    /// El bloque de texto de este chip en formato chipdata.cid.
    pub fn to_cid_block(&self) -> String {
        let yn = |b: bool| if b { "Y" } else { "N" };
        let mut s = String::new();
        s.push_str(&format!("CHIPname={}\n", self.name));
        s.push_str(&format!("INCLUDE={}\n", yn(self.include)));
        s.push_str(&format!("KITSRUS.COM={}\n", self.socket));
        s.push_str(&format!("EraseMode={}\n", self.erase_mode));
        s.push_str(&format!("FlashChip={}\n", yn(self.flash)));
        s.push_str(&format!("PowerSequence={}\n", self.power_sequence));
        s.push_str(&format!("ProgramDelay={}\n", self.program_delay));
        s.push_str(&format!("ProgramFlag2={}\n", self.program_tries));
        s.push_str(&format!("PanelSizing={}\n", self.panel_sizing));
        s.push_str(&format!("CoreType={}\n", self.core_type));
        s.push_str(&format!("ROMsize={:06X}\n", self.rom_size));
        s.push_str(&format!("EEPROMsize={:08X}\n", self.eeprom_size));
        let blank: Vec<String> = self.fuse_blank.iter().map(|f| format!("{f:04X}")).collect();
        s.push_str(&format!("FUSEblank={}\n", blank.join(" ")));
        s.push_str(&format!("CPwarn={}\n", yn(self.cp_warn)));
        s.push_str(&format!("CALword={}\n", yn(self.cal_word)));
        s.push_str(&format!("BandGap={}\n", yn(self.band_gap)));
        s.push_str(&format!("ICSPonly={}\n", yn(self.icsp_only)));
        s.push_str(&format!("ChipID={:04X}\n", self.chip_id));
        s.push_str(&lists_to_text(&self.lists));
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_chips_by_family() {
        for (name, group) in [("16F887", "16F"), ("12CE518", "12CE"), ("18F2550", "18F"), ("10F200", "10F"), ("MIO", "Otros")] {
            assert_eq!(Chip::empty(name).family_group(), group, "{name}");
        }
    }

    #[test]
    fn core_codes_follow_microbrn() {
        for (core, code) in [
            ("bit16_C", 0),
            ("bit16_A", 1),
            ("bit16_B", 2),
            ("bit14_G", 3),
            ("bit12_A", 4),
            ("bit14_A", 5),
            ("bit14_B", 6),
            ("bit14_C", 7),
            ("bit12_B", 8),
            ("bit14_E", 9),
            ("bit14_F", 10),
            ("NewF12B", 11),
            ("newf12b", 11),
            ("bit14_D", 11),
            ("bit14_H", 12),
        ] {
            let mut c = Chip::empty("X");
            c.core_type = core.into();
            assert_eq!(c.core_type_code(), code, "{core}");
        }
    }

    #[test]
    fn flag_bits_follow_microbrn() {
        let with = |name: &str, core: &str, fuse2: bool| {
            let mut text = format!("CHIPname={name}\nCoreType={core}\nROMsize=1000\nLIST1 FUSE1 \"A\" \"x\"=3FFF \"y\"=3FFE\n");
            if fuse2 {
                text.push_str("LIST2 FUSE2 \"B\" \"x\"=3FFF \"y\"=3FFD\n");
            }
            crate::protocol::init_bytes(&parse(&text)[0])[5]
        };
        assert_eq!(with("16F777", "bit14_C", true) & 0x10, 0x10, "BIT14_C con FUSE2");
        assert_eq!(with("16F88", "bit14_G", true) & 0x10, 0, "MicroBrn no lo pone en BIT14_G");
        assert_eq!(with("16F877A", "bit14_C", false) & 0x10, 0);
        assert_eq!(with("18FX", "bit16_A", false) & 4, 4);
        assert_eq!(with("18F452", "bit16_B", false) & 4, 0);
    }

    #[test]
    fn explains_fuse_differences() {
        let base = builtin();
        let c = base.iter().find(|c| c.name == "16F887").unwrap();
        let d = fuse_differences(c, 0, 0x3FFF, 0x20D4);
        let text = d.join("; ");
        assert!(text.contains("Oscilador: EXTRC_CLKOUT › INTRC_IO"), "{text}");
        assert!(text.contains("MCLRE: Activado › Desactivado"), "{text}");
        assert!(text.contains("WDT: Activado › Desactivado"), "{text}");
    }

    #[test]
    fn chip_block_roundtrip() {
        let base = builtin();
        let c = base.iter().find(|c| c.name == "16F887").unwrap();
        let again = parse(&c.to_cid_block());
        assert_eq!(again.len(), 1);
        let a = &again[0];
        assert_eq!(a.rom_size, c.rom_size);
        assert_eq!(a.eeprom_size, c.eeprom_size);
        assert_eq!(a.chip_id, c.chip_id);
        assert_eq!(a.core_type, c.core_type);
        assert_eq!(a.lists.len(), c.lists.len());
        assert_eq!(a.lists[0].options[1].value, c.lists[0].options[1].value);
        let (lists, bad) = lists_from_text(&lists_to_text(&c.lists));
        assert_eq!((lists.len(), bad), (c.lists.len(), 0));
    }

    #[test]
    fn config2_is_described_from_bor4v_and_wrt() {
        let chips = builtin();
        let c887 = chips.iter().find(|c| c.name == "16F887").unwrap();
        assert!(c887.config2_is_default(0x3FFF) && c887.config2_is_default(0x07FF), "los bits no usados no cuentan");
        assert!(!c887.config2_is_default(0x3EFF), "BOR4V = 0");
        assert!(!c887.config2_is_default(0x3DFF), "WRT = 10");
        // Las pruebas corren en español.
        assert!(c887.config2_text(0x3FFF).contains("4,0 V") && c887.config2_text(0x3FFF).contains("sin protección"));
        assert!(c887.config2_text(0x3EFF).contains("2,1 V"));
        assert!(c887.config2_text(0x3DFF).contains("0000–00FF"));
        assert!(c887.config2_text(0x3BFF).contains("0000–07FF"));
        assert!(c887.config2_text(0x39FF).contains("0000–0FFF"));
        // Donde el rango no está comprobado se remite a la hoja de datos en vez de inventarlo.
        let c882 = chips.iter().find(|c| c.name == "16F882").unwrap();
        assert!(c882.config2_text(0x3DFF).contains("hoja de datos"));
    }
}
