//! Importa chips desde los paquetes DFP de Microchip (`.atpack`, que son zips con un `edc/<CHIP>.PIC`
//! en XML por dispositivo). De ahí salen lo que sí dice la hoja de datos: ID, ROM, EEPROM, palabras
//! de configuración con sus campos y opciones, y los tiempos de programación. Lo propio de la
//! placa K150 (núcleo, modo de borrado, encendido, zócalo) **no** está en el DFP: sale de un chip
//! parecido (`--like`) o de los chips que comparten la misma especificación de programación
//! (`edc:psid`) cuando todos coinciden. Sin plantilla el chip se escribe oculto (INCLUDE=N).
//!
//! Un chip que la placa no puede programar con seguridad (VDD máximo menor que los 5 V de la placa,
//! sin entrada por alto voltaje en MCLR, o núcleo «enhanced» sin soporte P18A) también se escribe
//! oculto, con el motivo, y no se guarda en la lista propia.

use crate::chipdb::{Chip, CoreFamily, FuseList, FuseOption};
use roxmltree::{Document, Node};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const EDC: &str = "http://crownking/edc";

/// Tensión de VDD que da la placa K150 (supuesto: no está medida en el repositorio).
pub const BOARD_VDD: f32 = 5.0;
/// La K150 aplica unos 13 V en MCLR: un chip que admita menos de esto se dañaría (los K de 18F admiten 9 V).
pub const BOARD_MIN_VPP: f32 = 12.0;

/// Un campo de un registro de configuración (`DCRFieldDef`).
#[derive(Debug, Clone)]
pub struct CfgField {
    pub name: String,
    /// Categoría («Watchdog Timer Enable bit»).
    pub desc: String,
    pub shift: u32,
    /// (nombre, máscara y valor de la condición `(field & m) == v`).
    pub options: Vec<(String, u32, u32)>,
    /// Texto de cada opción, en el mismo orden («WDT enabled»).
    pub option_desc: Vec<String>,
    /// Opciones cuya condición no tiene la forma `(field & m) == v`.
    pub skipped: usize,
}

/// Un registro de configuración (`DCRDef`): un byte en los 18F, una palabra en los demás.
#[derive(Debug, Clone)]
pub struct CfgDef {
    /// Nombre del registro («CONFIG1»).
    pub name: String,
    pub addr: u32,
    pub implemented: u16,
    pub default: u16,
    pub fields: Vec<CfgField>,
}

#[derive(Debug, Clone, Default)]
pub struct Device {
    /// Nombre sin el prefijo `PIC` (como en chipdata.cid).
    pub name: String,
    pub arch: String,
    pub psid: String,
    pub devid: Option<u16>,
    /// ROM en palabras de instrucción.
    pub rom_words: u32,
    pub eeprom_bytes: u32,
    pub memtech: String,
    /// Patas del encapsulado por defecto del paquete.
    pub pins: usize,
    pub vdd_min: Option<f32>,
    pub vdd_max: Option<f32>,
    pub vpp: Option<(f32, f32, f32)>,
    pub high_voltage_mclr: bool,
    /// Esperas de programación en µs, por operación (pgm, cfg, eedata, erase…).
    pub wait_us: BTreeMap<String, u32>,
    pub cfg: Vec<CfgDef>,
    pub has_cal_zone: bool,
    pub has_bandgap_zone: bool,
}

impl Device {
    pub fn family(&self) -> CoreFamily {
        match self.arch.as_str() {
            "18xxxx" => CoreFamily::Bit16,
            "16c5x" => CoreFamily::Bit12,
            _ => CoreFamily::Bit14,
        }
    }
}

fn attr<'a>(n: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    n.attribute((EDC, name))
}

fn num(s: &str) -> Option<u32> {
    let s = s.trim();
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => u32::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

fn child<'a>(n: Node<'a, 'a>, tag: &str) -> Option<Node<'a, 'a>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == tag)
}

fn children<'a>(n: Node<'a, 'a>, tag: &'a str) -> impl Iterator<Item = Node<'a, 'a>> {
    n.children().filter(move |c| c.is_element() && c.tag_name().name() == tag)
}

/// `(field & 0xE) == 0xC` → (0xE, 0xC).
pub fn parse_when(s: &str) -> Option<(u32, u32)> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let rest = s.strip_prefix("(field&")?;
    let (mask, val) = rest.split_once(")==")?;
    Some((num(mask)?, num(val)?))
}

/// Lee un `PIC<nombre>.PIC` completo.
pub fn parse_pic(xml: &str) -> Result<Device, String> {
    let doc = Document::parse_with_options(xml, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() })
        .map_err(|e| tf!("XML ilegible: {e}", "Unreadable XML: {e}", e = e))?;
    let root = doc.root_element();
    let mut d = Device {
        name: attr(root, "name").unwrap_or("").trim_start_matches("PIC").to_string(),
        arch: attr(root, "arch").unwrap_or("").to_string(),
        psid: attr(root, "psid").unwrap_or("").to_string(),
        ..Default::default()
    };
    if let Some(list) = doc.descendants().find(|n| n.is_element() && n.tag_name().name() == "PinList") {
        d.pins = children(list, "Pin").count();
    }
    if d.name.is_empty() {
        return Err(t!("El archivo no tiene el nombre del chip (edc:name)", "The file has no chip name (edc:name)").into());
    }
    if let Some(p) = child(root, "Programming") {
        d.memtech = attr(p, "memtech").unwrap_or("").to_string();
        for w in children(p, "ProgrammingWaitTime") {
            if let (Some(op), Some(t), Some(u)) = (attr(w, "progop"), attr(w, "time").and_then(num), attr(w, "timeunits")) {
                let us = match u {
                    "ms" => t * 1000,
                    "s" => t * 1_000_000,
                    _ => t,
                };
                d.wait_us.insert(op.to_string(), us);
            }
        }
    }
    if let Some(pw) = child(root, "Power") {
        d.high_voltage_mclr = attr(pw, "hashighvoltagemclr2") == Some("true") || attr(pw, "hashighvoltagemclr") == Some("true");
        let f = |n: Node, k: &str| attr(n, k).and_then(|v| v.parse::<f32>().ok());
        d.vdd_min = child(pw, "VDD").and_then(|v| f(v, "minvoltage"));
        d.vdd_max = child(pw, "VDD").and_then(|v| f(v, "maxvoltage"));
        d.vpp = child(pw, "VPP").and_then(|v| Some((f(v, "minvoltage")?, f(v, "defaultvoltage")?, f(v, "maxvoltage")?)));
    }
    let Some(space) = child(root, "ProgramSpace") else {
        return Err(t!("El archivo no tiene ProgramSpace", "The file has no ProgramSpace").into());
    };
    let span = |tag: &str| -> u32 {
        children(space, tag)
            .filter_map(|s| Some(attr(s, "endaddr").and_then(num)?.saturating_sub(attr(s, "beginaddr").and_then(num)?)))
            .sum()
    };
    let code = span("CodeSector");
    d.rom_words = if d.arch == "18xxxx" { code / 2 } else { code };
    d.eeprom_bytes = span("EEDataSector");
    d.has_cal_zone = child(space, "CalDataZone").is_some();
    d.has_bandgap_zone = child(space, "BandGapZone").is_some();
    if let Some(id) = child(space, "DeviceIDSector") {
        d.devid = attr(id, "value").and_then(num).map(|v| (v & 0xFFFF) as u16);
    }
    if let Some(cf) = child(space, "ConfigFuseSector") {
        for def in cf.descendants().filter(|n| n.is_element() && n.tag_name().name() == "DCRDef") {
            let mut fields = Vec::new();
            // Solo el primer modo (DS.0): los demás son vistas alternativas del mismo registro.
            let mode = def
                .descendants()
                .filter(|n| n.is_element() && n.tag_name().name() == "DCRMode")
                .find(|m| attr(*m, "id") == Some("DS.0"))
                .or_else(|| def.descendants().find(|n| n.is_element() && n.tag_name().name() == "DCRMode"));
            if let Some(mode) = mode {
                let mut cursor = 0u32;
                for ch in mode.children().filter(|c| c.is_element()) {
                    match ch.tag_name().name() {
                        "AdjustPoint" => cursor += attr(ch, "offset").and_then(num).unwrap_or(0),
                        "DCRFieldDef" => {
                            let width = attr(ch, "nzwidth").and_then(num).unwrap_or(1);
                            let mut options = Vec::new();
                            let mut skipped = 0;
                            let mut option_desc = Vec::new();
                            for s in children(ch, "DCRFieldSemantic") {
                                match attr(s, "when").and_then(parse_when) {
                                    Some((m, v)) => {
                                        options.push((attr(s, "cname").unwrap_or("").to_string(), m, v));
                                        option_desc.push(attr(s, "desc").unwrap_or("").to_string());
                                    }
                                    None => skipped += 1,
                                }
                            }
                            let name = attr(ch, "cname").unwrap_or("").to_string();
                            let desc = attr(ch, "desc").unwrap_or("").to_string();
                            fields.push(CfgField { name, desc, shift: cursor, options, option_desc, skipped });
                            cursor += width;
                        }
                        _ => {}
                    }
                }
            }
            d.cfg.push(CfgDef {
                name: attr(def, "cname").unwrap_or("").to_string(),
                addr: attr(def, "_addr").and_then(num).unwrap_or(0),
                implemented: attr(def, "impl").and_then(num).unwrap_or(0) as u16,
                default: attr(def, "default").and_then(num).unwrap_or(0) as u16,
                fields,
            });
        }
        d.cfg.sort_by_key(|c| c.addr);
    }
    Ok(d)
}

// ---------------- Fuentes: .atpack, carpetas y archivos .PIC ----------------

#[derive(Clone, Debug)]
enum Loc {
    File(PathBuf),
    Zip(PathBuf, String),
}

/// Los `.PIC` que hay en una fuente, por nombre de chip (sin `PIC`).
pub struct Source {
    entries: BTreeMap<String, Loc>,
}

fn pic_name(file: &str) -> Option<String> {
    let base = file.rsplit(['/', '\\']).next()?;
    let (stem, ext) = base.rsplit_once('.')?;
    (ext.eq_ignore_ascii_case("pic") && !stem.to_ascii_uppercase().starts_with("AC"))
        .then(|| stem.to_ascii_uppercase().trim_start_matches("PIC").to_string())
}

fn walk(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth > 0 {
                walk(&p, depth - 1, out);
            }
        } else {
            out.push(p);
        }
    }
}

impl Source {
    /// `path`: un `.atpack`, un `.PIC`, una carpeta con `.atpack` o un paquete ya descomprimido.
    pub fn open(path: &Path) -> Result<Source, String> {
        let mut files = Vec::new();
        if path.is_dir() {
            walk(path, 3, &mut files);
        } else if path.is_file() {
            files.push(path.to_path_buf());
        } else {
            return Err(tf!("No existe {}", "{} does not exist", path.display()));
        }
        files.sort();
        let mut entries = BTreeMap::new();
        for f in files {
            let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if ext == "pic" {
                if let Some(n) = pic_name(&f.to_string_lossy()) {
                    entries.entry(n).or_insert(Loc::File(f.clone()));
                }
            } else if ext == "atpack" || ext == "zip" {
                let file = std::fs::File::open(&f).map_err(|e| format!("{}: {e}", f.display()))?;
                let zip = zip::ZipArchive::new(file).map_err(|e| format!("{}: {e}", f.display()))?;
                for name in zip.file_names().filter_map(|n| n.ok().map(|n| n.to_string())).collect::<Vec<_>>() {
                    if name.to_ascii_lowercase().starts_with("edc/") {
                        if let Some(n) = pic_name(&name) {
                            entries.entry(n).or_insert(Loc::Zip(f.clone(), name));
                        }
                    }
                }
            }
        }
        if entries.is_empty() {
            return Err(tf!("No hay archivos .PIC (edc) en {}", "No .PIC (edc) files in {}", path.display()));
        }
        Ok(Source { entries })
    }

    pub fn names(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    #[cfg(test)]
    pub fn has(&self, name: &str) -> bool {
        self.entries.contains_key(&norm(name))
    }

    /// El XML `edc` de un chip.
    pub fn xml(&self, name: &str) -> Result<String, String> {
        use std::io::Read;
        match self.entries.get(&norm(name)) {
            None => Err(tf!("{name} no está en la fuente", "{name} is not in the source", name = name)),
            Some(Loc::File(p)) => std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display())),
            Some(Loc::Zip(p, inner)) => {
                let file = std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
                let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
                let mut f = zip.by_name(inner).map_err(|e| e.to_string())?;
                let mut s = String::new();
                f.read_to_string(&mut s).map_err(|e| e.to_string())?;
                Ok(s)
            }
        }
    }

    pub fn device(&self, name: &str) -> Result<Device, String> {
        parse_pic(&self.xml(name)?)
    }

    /// `edc:psid` de cada chip (solo lee el encabezado de cada archivo).
    pub fn psids(&self) -> BTreeMap<String, String> {
        let mut m = BTreeMap::new();
        for name in self.entries.keys() {
            if let Ok(text) = self.xml(name) {
                let head = &text[..text.len().min(2000)];
                if let Some(i) = head.find("edc:psid=\"") {
                    let rest = &head[i + 10..];
                    if let Some(j) = rest.find('"') {
                        m.insert(name.clone(), rest[..j].to_string());
                    }
                }
            }
        }
        m
    }
}

fn norm(name: &str) -> String {
    name.to_ascii_uppercase().trim_start_matches("PIC").to_string()
}

// ---------------- Del DFP a un chip de la lista ----------------

/// Por qué la placa no puede programar este chip con seguridad (None = sin objeciones).
pub fn refusal(d: &Device) -> Option<String> {
    if d.arch == "16Exxx" {
        return Some(
            t!(
                "núcleo «enhanced mid-range» (configuración en 0x8007): el firmware P18A no tiene un núcleo para él; los datos son solo de referencia",
                "enhanced mid-range core (configuration at 0x8007): the P18A firmware has no core for it; the data is for reference only"
            )
            .into(),
        );
    }
    if let Some(v) = d.vdd_max {
        if v < BOARD_VDD {
            return Some(tf!(
                "VDD máximo {v:.1} V: la placa da {b:.0} V y dañaría el chip",
                "Maximum VDD {v:.1} V: the board supplies {b:.0} V and would damage the chip",
                v = v,
                b = BOARD_VDD
            ));
        }
    }
    if let Some((_, _, max)) = d.vpp {
        if max > 0.0 && max < BOARD_MIN_VPP {
            return Some(tf!(
                "La placa K150 no puede programar este chip: admite como máximo {v:.0} V en la pata MCLR y la placa aplica unos 13 V, que lo dañarían",
                "The K150 board cannot program this chip: its MCLR pin takes {v:.0} V at most and the board applies about 13 V, which would damage it",
                v = max
            ));
        }
    }
    if !d.high_voltage_mclr {
        return Some(
            t!(
                "sin entrada a programación por alto voltaje en MCLR (solo LVP): la placa usa VPP alto",
                "no high-voltage MCLR programming entry (LVP only): the board uses high VPP"
            )
            .into(),
        );
    }
    None
}

/// Lo que se hereda de un chip parecido: todo lo que el DFP no dice.
#[derive(Clone, Debug, Default)]
pub struct Template {
    pub from: String,
    pub core_type: Option<String>,
    pub erase_mode: Option<u8>,
    pub power_sequence: Option<String>,
    pub socket: Option<String>,
    pub program_delay: Option<u8>,
    pub flash: Option<bool>,
    pub cal_word: bool,
    pub band_gap: bool,
    pub blank_words: Option<usize>,
}

impl Template {
    pub fn from_chip(c: &Chip) -> Template {
        Template {
            from: c.name.clone(),
            core_type: Some(c.core_type.clone()),
            erase_mode: Some(c.erase_mode),
            power_sequence: Some(c.power_sequence.clone()),
            socket: Some(c.socket.clone()),
            program_delay: Some(c.program_delay),
            flash: Some(c.flash),
            cal_word: c.cal_word,
            band_gap: c.band_gap,
            blank_words: Some(c.fuse_blank.len()),
        }
    }

    /// Plantilla de un grupo de chips con la misma especificación de programación: cada dato solo
    /// se hereda si todos los del grupo lo comparten.
    pub fn from_group(chips: &[&Chip]) -> Option<Template> {
        let first = chips.first()?;
        let same = |f: &dyn Fn(&Chip) -> String| chips.iter().all(|c| f(c) == f(first));
        let mut t = Template { from: chips.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "), ..Default::default() };
        if same(&|c| c.core_type.clone()) {
            t.core_type = Some(first.core_type.clone());
        }
        if same(&|c| c.erase_mode.to_string()) {
            t.erase_mode = Some(first.erase_mode);
        }
        if same(&|c| c.power_sequence.to_ascii_lowercase()) {
            t.power_sequence = Some(first.power_sequence.clone());
        }
        if same(&|c| c.flash.to_string()) {
            t.flash = Some(first.flash);
        }
        if same(&|c| c.program_delay.to_string()) {
            t.program_delay = Some(first.program_delay);
        }
        if same(&|c| c.fuse_blank.len().to_string()) {
            t.blank_words = Some(first.fuse_blank.len());
        }
        t.cal_word = chips.iter().all(|c| c.cal_word);
        t.band_gap = chips.iter().all(|c| c.band_gap);
        Some(t)
    }
}

/// `ProgramDelay` (unidades de ≈98,7 µs) que cubre la espera más larga del DFP, redondeado hacia arriba.
pub fn delay_estimate(d: &Device) -> Option<u8> {
    let us = ["pgm", "cfg", "eedata"].iter().filter_map(|k| d.wait_us.get(*k)).max()?;
    Some(((*us as f32 / 98.7).ceil() as u32).clamp(1, 255) as u8)
}

fn word_base(f: CoreFamily) -> u16 {
    f.word_mask()
}

/// Palabras de configuración del chip: (índice de palabra, campos con su posición dentro de la palabra).
fn config_words(d: &Device) -> Vec<(u32, Vec<CfgField>, u16, u16)> {
    if d.cfg.is_empty() {
        return vec![];
    }
    if d.family() == CoreFamily::Bit16 {
        let base = d.cfg[0].addr & !1;
        let mut words: BTreeMap<u32, (Vec<CfgField>, u16, u16)> = BTreeMap::new();
        for c in &d.cfg {
            let idx = (c.addr - base) / 2;
            let sh = if c.addr & 1 == 1 { 8 } else { 0 };
            let e = words.entry(idx).or_default();
            for f in &c.fields {
                let mut f = f.clone();
                f.shift += sh;
                e.0.push(f);
            }
            e.1 |= c.implemented << sh;
            e.2 |= c.default << sh;
        }
        let n = words.keys().max().map(|m| m + 1).unwrap_or(0);
        (0..n).map(|i| words.remove(&i).map(|(f, im, de)| (i, f, im, de)).unwrap_or((i, vec![], 0, 0))).collect()
    } else {
        d.cfg.iter().enumerate().map(|(i, c)| (i as u32, c.fields.clone(), c.implemented, c.default)).collect()
    }
}

/// Listas de fusibles del DFP en el formato de chipdata.cid, y los avisos de lo que no se pudo leer.
pub fn fuse_lists(d: &Device, max_words: Option<usize>) -> (Vec<FuseList>, Vec<String>) {
    let base = word_base(d.family());
    let mut lists = Vec::new();
    let mut notes = Vec::new();
    for (idx, fields, _, _) in config_words(d) {
        if max_words.is_some_and(|m| idx as usize >= m) {
            continue;
        }
        for f in fields {
            if f.name.to_ascii_uppercase().starts_with("RES") || f.options.is_empty() {
                continue;
            }
            if f.skipped > 0 {
                notes.push(tf!(
                    "{n}: {k} opción(es) con una condición que no se entiende, se omiten",
                    "{n}: {k} option(s) with a condition that is not understood, skipped",
                    n = f.name,
                    k = f.skipped
                ));
            }
            let mut options: Vec<FuseOption> = Vec::new();
            for (name, m, v) in &f.options {
                // Los bits que la condición no mira (valores «x») quedan en 1, como en blanco.
                let value = (base & !((*m << f.shift) as u16)) | ((*v << f.shift) as u16 & (*m << f.shift) as u16);
                if options.iter().any(|o| o.value == value) {
                    continue;
                }
                let label = if name.is_empty() { format!("0x{v:X}") } else { name.clone() };
                options.push(FuseOption { name: label, value });
            }
            if options.len() >= 2 {
                lists.push(FuseList { fuse: idx as usize, name: f.name.clone(), options });
            }
        }
    }
    (lists, notes)
}

/// Palabras «en blanco»: el valor `default` del DFP, que es el «Default/Unprogrammed Value» de la hoja de
/// datos (comprobado contra la tabla 24-1 de DS39689F en los PIC18F2221/2321/4221/4321). `chipdata.cid`
/// pone en 1 todos los bits implementados en los 18F, lo que deja activos XINST y DEBUG.
pub fn blank_words(d: &Device) -> Vec<u16> {
    config_words(d).into_iter().map(|(_, _, _, default)| default).collect()
}

/// Resultado de importar un chip.
pub struct Imported {
    pub chip: Chip,
    pub notes: Vec<String>,
    /// Si no es None, el chip queda oculto (INCLUDE=N) y no se guarda en la lista propia.
    pub blocked: Option<String>,
    /// Falta saber cómo programarlo: hace falta un chip parecido del que copiarlo.
    pub needs_template: bool,
}

pub fn to_chip(d: &Device, tpl: Option<&Template>, socket: Option<&str>) -> Imported {
    let mut notes = Vec::new();
    let mut c = Chip::empty(&d.name);
    c.user = true;
    c.rom_size = d.rom_words;
    c.eeprom_size = d.eeprom_bytes;
    c.chip_id = d.devid.unwrap_or(0xFFFF);
    c.flash = d.memtech.eq_ignore_ascii_case("ee");
    c.socket = String::new();
    c.program_delay = delay_estimate(d).unwrap_or(10);
    notes.push(tf!(
        "ProgramDelay {} es un estimado: la espera más larga del DFP (pgm, cfg, eedata) entre 98,7 µs",
        "ProgramDelay {} is an estimate: the longest DFP wait (pgm, cfg, eedata) over 98.7 µs",
        c.program_delay
    ));
    let mut missing: Vec<&str> = Vec::new();
    if let Some(t) = tpl {
        notes.push(tf!("Plantilla de: {}", "Template from: {}", t.from));
        match &t.core_type {
            Some(v) => c.core_type = v.clone(),
            None => missing.push("CoreType"),
        }
        match t.erase_mode {
            Some(v) => c.erase_mode = v,
            None => missing.push("EraseMode"),
        }
        match &t.power_sequence {
            Some(v) => c.power_sequence = v.clone(),
            None => missing.push("PowerSequence"),
        }
        if let Some(v) = t.flash {
            if v != c.flash {
                notes.push(tf!(
                    "El DFP dice memoria «{m}» y la plantilla Flash={f}: se usa lo del DFP",
                    "The DFP says memory “{m}” and the template Flash={f}: the DFP value is used",
                    m = d.memtech,
                    f = v
                ));
            }
        }
        if let Some(delay) = t.program_delay {
            if delay > c.program_delay {
                c.program_delay = delay;
                notes.push(tf!(
                    "ProgramDelay sube a {delay}, el de la plantilla (mayor que el estimado)",
                    "ProgramDelay raised to {delay}, the template's (larger than the estimate)",
                    delay = delay
                ));
            } else if delay < c.program_delay {
                notes.push(tf!(
                    "El estimado ({e}) es mayor que el ProgramDelay de la plantilla ({delay}): se usa el estimado, que cubre la espera más larga del DFP",
                    "The estimate ({e}) is larger than the template's ProgramDelay ({delay}): the estimate is used, it covers the longest DFP wait",
                    e = c.program_delay,
                    delay = delay
                ));
            }
        }
        c.cal_word = t.cal_word;
        c.band_gap = t.band_gap;
        c.socket = t.socket.clone().unwrap_or_default();
    } else {
        missing.extend(["CoreType", "EraseMode", "PowerSequence"]);
    }
    if let Some(s) = socket {
        c.socket = s.to_string();
    } else if tpl.is_some() && !c.socket.is_empty() {
        notes.push(t!(
            "El encapsulado (zócalo) se copió de la plantilla: confírmelo con --socket (el DFP solo da los pines del encapsulado por defecto)",
            "The package (socket) was copied from the template: confirm it with --socket (the DFP only gives the pins of the default package)"
        )
        .into());
    }
    if c.socket.is_empty() {
        c.socket = "0pin".into();
        missing.push("KITSRUS.COM");
    }
    if (d.has_cal_zone || d.has_bandgap_zone) && tpl.is_some() {
        notes.push(
            t!(
                "El DFP tiene zona de calibración o BandGap: revise CALword y BandGap",
                "The DFP has a calibration or BandGap zone: check CALword and BandGap"
            )
            .into(),
        );
    }
    let words = tpl.and_then(|t| t.blank_words).filter(|n| *n > 0);
    let mut blank = blank_words(d);
    if blank.is_empty() {
        blank.push(word_base(d.family()));
        notes.push(
            t!("El DFP no trae palabras de configuración: se usa todo en 1", "The DFP has no configuration words: all ones are used")
                .into(),
        );
    }
    if let Some(n) = words {
        if blank.len() > n {
            notes.push(tf!(
                "El DFP tiene {a} palabra(s) de configuración y la plantilla {n}: se dejan {n} (la placa no graba las demás)",
                "The DFP has {a} configuration word(s) and the template {n}: {n} are kept (the board does not write the rest)",
                a = blank.len(),
                n = n
            ));
            blank.truncate(n);
        }
    }
    c.fuse_blank = blank;
    let (lists, mut fuse_notes) = fuse_lists(d, Some(c.fuse_blank.len()));
    c.lists = lists;
    notes.append(&mut fuse_notes);
    if d.family() == CoreFamily::Bit16 {
        notes.push(
            t!(
                "FUSEblank: valor «Default/Unprogrammed» del DFP, el de la tabla de configuración de la hoja de datos (chipdata.cid suele traer todo en 1, que activa XINST y DEBUG)",
                "FUSEblank: the DFP's “Default/Unprogrammed” value, the one in the datasheet configuration table (chipdata.cid usually has all ones, which enables XINST and DEBUG)"
            )
            .into(),
        );
    }
    let mut blocked = refusal(d);
    if blocked.is_none() && !missing.is_empty() {
        blocked = Some(if missing == ["KITSRUS.COM"] {
            t!(
                "falta el encapsulado (zócalo): indíquelo con --socket (8pin, 14pin, 18pin, 28Npin, 28Wpin, 40pin; 0pin si no cabe en el zócalo)",
                "the package (socket) is missing: give it with --socket (8pin, 14pin, 18pin, 28Npin, 28Wpin, 40pin; 0pin if it does not fit the socket)"
            )
            .to_string()
        } else {
            tf!(
                "sin plantilla para: {}. Use --like CHIP con un chip de la misma especificación de programación",
                "no template for: {}. Use --like CHIP with a chip of the same programming specification",
                missing.join(", ")
            )
        });
    }
    if blocked.is_some() {
        c.include = false;
    }
    let needs_template = missing.iter().any(|m| *m != "KITSRUS.COM");
    Imported { chip: c, notes, blocked, needs_template }
}

/// Zócalo según las patas del encapsulado.
pub fn socket_for(pins: usize) -> Option<&'static str> {
    match pins {
        8 => Some("8pin"),
        14 => Some("14pin"),
        18 => Some("18pin"),
        28 => Some("28Npin"),
        40 => Some("40pin"),
        _ => None,
    }
}

/// Un chip que la K150 no puede (o no se sabe cómo) programar, pero el PICkit 3 sí: queda en la lista solo para él.
/// Devuelve si lo cambió.
pub fn adapt_for_pk3(d: &Device, imported: &mut Imported) -> bool {
    // Si solo falta el zócalo basta elegirlo; no hay que quitarle la K150.
    if imported.blocked.is_none() || (refusal(d).is_none() && !imported.needs_template) {
        return false;
    }
    let core = match crate::pk3_device::family(&d.name) {
        Some(5) => "bit16_A",
        Some(7) => "bit14_G",
        Some(9) => "enhanced14",
        _ => return false,
    };
    let chip = &mut imported.chip;
    chip.core_type = core.into();
    // La imagen de un 16F de gama media guarda un fusible: la CONFIG2 va aparte.
    if core == "bit14_G" {
        chip.fuse_blank.truncate(1);
        chip.lists.retain(|l| l.fuse == 0);
    }
    chip.cal_word = d.has_cal_zone;
    chip.band_gap = d.has_bandgap_zone;
    if chip.socket == "0pin" {
        chip.socket = socket_for(d.pins).unwrap_or("0pin").into();
    }
    chip.include = true;
    chip.pk3_only = true;
    imported.blocked = None;
    imported.needs_template = false;
    true
}

/// Diferencias entre un chip que ya existe y lo que dice el DFP (ID, ROM, EEPROM, blanco, campos).
pub fn diff(existing: &Chip, new: &Chip) -> Vec<String> {
    let mut v = Vec::new();
    if existing.chip_id != new.chip_id {
        v.push(format!("ChipID: {:04X} › {:04X}", existing.chip_id, new.chip_id));
    }
    if existing.rom_size != new.rom_size {
        v.push(format!("ROMsize: {} › {} ({})", existing.rom_size, new.rom_size, t!("palabras", "words")));
    }
    if existing.eeprom_size != new.eeprom_size {
        v.push(format!("EEPROMsize: {} › {} ({})", existing.eeprom_size, new.eeprom_size, t!("bytes", "bytes")));
    }
    if existing.fuse_blank != new.fuse_blank {
        let f = |b: &[u16]| b.iter().map(|w| format!("{w:04X}")).collect::<Vec<_>>().join(" ");
        v.push(format!("FUSEblank: {} › {}", f(&existing.fuse_blank), f(&new.fuse_blank)));
    }
    let masks = |c: &Chip| {
        let mut m: Vec<(usize, u16)> = c.lists.iter().map(|l| (l.fuse, l.mask())).collect();
        m.sort();
        m.dedup();
        m
    };
    let (a, b) = (masks(existing), masks(new));
    for x in a.iter().filter(|x| !b.contains(x)) {
        v.push(tf!(
            "campo de FUSE{} con máscara {:04X} solo en la lista actual",
            "FUSE{} field with mask {:04X} only in the current list",
            x.0 + 1,
            x.1
        ));
    }
    for x in b.iter().filter(|x| !a.contains(x)) {
        v.push(tf!("campo de FUSE{} con máscara {:04X} solo en el DFP", "FUSE{} field with mask {:04X} only in the DFP", x.0 + 1, x.1));
    }
    v
}

/// El bloque de chipdata.cid con el origen y los avisos como comentarios (`;`).
pub fn render(imp: &Imported, source_note: &str) -> String {
    let mut s = String::new();
    s.push_str(&format!("; {source_note}\n"));
    if let Some(b) = &imp.blocked {
        s.push_str(&format!("; {} {b}\n", t!("OCULTO, NO PROGRAMAR:", "HIDDEN, DO NOT PROGRAM:")));
    }
    for n in &imp.notes {
        s.push_str(&format!("; {n}\n"));
    }
    s.push_str(&imp.chip.to_cid_block());
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chip_with_a_low_vpp_limit_is_never_offered_to_the_board() {
        let chip = |max| Device { vdd_max: Some(5.5), vpp: Some((7.5, max, max)), high_voltage_mclr: true, ..Default::default() };
        assert!(refusal(&chip(9.0)).is_some());
        assert!(refusal(&chip(13.25)).is_none());
    }

    /// Un `.PIC` mínimo escrito a mano con la misma estructura que los de Microchip (no es una copia).
    fn fixture(arch: &str, vdd_max: &str) -> String {
        format!(
            r#"<?xml version='1.0'?>
<edc:PIC xmlns:edc="http://crownking/edc" edc:arch="{arch}" edc:name="PIC99F123" edc:procid="0x1" edc:psid="777">
  <edc:Power edc:hashighvoltagemclr2="true">
    <edc:VPP edc:defaultvoltage="12.000" edc:maxvoltage="12.500" edc:minvoltage="9.500"/>
    <edc:VDD edc:maxvoltage="{vdd_max}" edc:minvoltage="2.0"/>
  </edc:Power>
  <edc:Programming edc:memtech="ee" edc:tries="1">
    <edc:ProgrammingWaitTime edc:progop="pgm" edc:time="2500" edc:timeunits="us"/>
    <edc:ProgrammingWaitTime edc:progop="cfg" edc:time="2500" edc:timeunits="us"/>
    <edc:ProgrammingWaitTime edc:progop="eedata" edc:time="8000" edc:timeunits="us"/>
  </edc:Programming>
  <edc:ProgramSpace>
    <edc:CodeSector edc:beginaddr="0x0" edc:endaddr="0x800"/>
    <edc:CodeSector edc:beginaddr="0x800" edc:endaddr="0x1000"/>
    <edc:DeviceIDSector edc:beginaddr="0x2006" edc:endaddr="0x2007" edc:mask="0x3fe0" edc:value="0x2080"/>
    <edc:ConfigFuseSector edc:beginaddr="0x2007" edc:endaddr="0x2009">
      <edc:DCRDef edc:cname="CONFIG1" edc:default="0x3fff" edc:impl="0x3fff" edc:_addr="0x2007">
        <edc:DCRModeList>
          <edc:DCRMode edc:id="DS.0">
            <edc:DCRFieldDef edc:cname="FOSC" edc:mask="0x7" edc:nzwidth="0x3">
              <edc:DCRFieldSemantic edc:cname="HS" edc:when="(field &amp; 0x7) == 0x2"/>
              <edc:DCRFieldSemantic edc:cname="XT" edc:when="(field &amp; 0x7) == 0x1"/>
              <edc:DCRFieldSemantic edc:cname="RC" edc:when="(field &amp; 0x6) == 0x4"/>
            </edc:DCRFieldDef>
            <edc:DCRFieldDef edc:cname="WDTE" edc:mask="0x1" edc:nzwidth="0x1">
              <edc:DCRFieldSemantic edc:cname="ON" edc:when="(field &amp; 0x1) == 0x1"/>
              <edc:DCRFieldSemantic edc:cname="OFF" edc:when="(field &amp; 0x1) == 0x0"/>
            </edc:DCRFieldDef>
            <edc:AdjustPoint edc:offset="1"/>
            <edc:DCRFieldDef edc:cname="RES" edc:mask="0x1" edc:nzwidth="0x1">
              <edc:DCRFieldSemantic edc:cname="" edc:when="(field &amp; 0x1) == 0x0"/>
            </edc:DCRFieldDef>
            <edc:DCRFieldDef edc:cname="BBSIZ" edc:mask="0x3" edc:nzwidth="0x2">
              <edc:DCRFieldSemantic edc:cname="BB512" edc:when="(field &amp; 0x3) == 0x3"/>
              <edc:DCRFieldSemantic edc:cname="" edc:when="(field &amp; 0x3) == 0x2"/>
              <edc:DCRFieldSemantic edc:cname="BB256" edc:when="(field &amp; 0x3) == 0x0"/>
            </edc:DCRFieldDef>
          </edc:DCRMode>
        </edc:DCRModeList>
      </edc:DCRDef>
    </edc:ConfigFuseSector>
    <edc:EEDataSector edc:beginaddr="0x2100" edc:endaddr="0x2200"/>
  </edc:ProgramSpace>
</edc:PIC>"#
        )
    }

    #[test]
    fn parses_condition_forms() {
        assert_eq!(parse_when("(field & 0xe) == 0xc"), Some((0xE, 0xC)));
        assert_eq!(parse_when("(field&0x1)==0x0"), Some((1, 0)));
        assert_eq!(parse_when("field > 3"), None);
    }

    #[test]
    fn reads_memory_id_and_timing() {
        let d = parse_pic(&fixture("16xxxx", "5.5")).unwrap();
        assert_eq!(d.name, "99F123");
        assert_eq!((d.rom_words, d.eeprom_bytes, d.devid), (0x1000, 0x100, Some(0x2080)));
        // 8000 µs de EEPROM / 98,7 µs = 81,05 → 82.
        assert_eq!(delay_estimate(&d), Some(82));
        assert_eq!(blank_words(&d), vec![0x3FFF]);
    }

    #[test]
    fn builds_fuse_lists_from_conditions() {
        let d = parse_pic(&fixture("16xxxx", "5.5")).unwrap();
        let (lists, notes) = fuse_lists(&d, None);
        assert!(notes.is_empty());
        let names: Vec<&str> = lists.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["FOSC", "WDTE", "BBSIZ"], "el campo RES no se importa");
        let fosc = &lists[0];
        // RC mira solo 2 bits: el bit que no mira queda en 1.
        let v: Vec<(String, u16)> = fosc.options.iter().map(|o| (o.name.clone(), o.value)).collect();
        assert_eq!(v, [("HS".into(), 0x3FFA), ("XT".into(), 0x3FF9), ("RC".into(), 0x3FFD)]);
        // WDTE queda en el bit 3 (tras FOSC de 3 bits) y BBSIZ en los bits 7:6 (tras un AdjustPoint y RES).
        assert_eq!(lists[1].mask(), 0x0008);
        assert_eq!(lists[2].mask(), 0x00C0);
        let bb: Vec<(String, u16)> = lists[2].options.iter().map(|o| (o.name.clone(), o.value)).collect();
        assert_eq!(bb[0].0, "BB512");
        assert_eq!(bb[1].0, "0x2", "un valor sin nombre se rotula con su hex");
    }

    #[test]
    fn pairs_18f_config_bytes_into_words_with_the_unprogrammed_value() {
        // CONFIG4L en 0x300006 (palabra 0) y CONFIG5L/H en 0x300008/9 (palabra 1), como en el PIC18F2221.
        let xml = r#"<?xml version='1.0'?>
<edc:PIC xmlns:edc="http://crownking/edc" edc:arch="18xxxx" edc:name="PIC18F9999" edc:psid="1">
  <edc:Power edc:hashighvoltagemclr2="true"><edc:VDD edc:maxvoltage="5.5"/></edc:Power>
  <edc:ProgramSpace>
    <edc:CodeSector edc:beginaddr="0x0" edc:endaddr="0x8000"/>
    <edc:ConfigFuseSector edc:beginaddr="0x300006" edc:endaddr="0x30000a">
      <edc:DCRDef edc:cname="CONFIG4L" edc:default="0x85" edc:impl="0xfd" edc:_addr="0x300006"/>
      <edc:DCRDef edc:cname="CONFIG5L" edc:default="0x3" edc:impl="0x3" edc:_addr="0x300008"/>
      <edc:DCRDef edc:cname="CONFIG5H" edc:default="0xc0" edc:impl="0xc0" edc:_addr="0x300009"/>
    </edc:ConfigFuseSector>
  </edc:ProgramSpace>
</edc:PIC>"#;
        let d = parse_pic(xml).unwrap();
        assert_eq!(d.rom_words, 0x4000, "en 18F el DFP da bytes");
        assert_eq!(blank_words(&d), vec![0x0085, 0xC003]);
    }

    #[test]
    fn refuses_what_the_board_would_damage() {
        assert!(refusal(&parse_pic(&fixture("16xxxx", "5.5")).unwrap()).is_none());
        assert!(refusal(&parse_pic(&fixture("16xxxx", "3.6")).unwrap()).unwrap().contains("3.6"));
        assert!(refusal(&parse_pic(&fixture("16Exxx", "5.5")).unwrap()).is_some());
        let mut d = parse_pic(&fixture("16xxxx", "5.5")).unwrap();
        d.high_voltage_mclr = false;
        assert!(refusal(&d).is_some());
    }

    #[test]
    fn needs_a_template_or_it_is_hidden() {
        let d = parse_pic(&fixture("16xxxx", "5.5")).unwrap();
        let none = to_chip(&d, None, None);
        assert!(!none.chip.include);
        assert!(none.blocked.unwrap().contains("CoreType"));
        let like = Chip::empty("16F887");
        let tpl = Template::from_chip(&like);
        let ok = to_chip(&d, Some(&tpl), Some("40pin"));
        assert!(ok.blocked.is_none() && ok.chip.include);
        assert_eq!(ok.chip.socket, "40pin");
        // El retardo del DFP (82) supera al de la plantilla (50).
        assert_eq!(ok.chip.program_delay, 82);
        let blocked = to_chip(&parse_pic(&fixture("16xxxx", "3.6")).unwrap(), Some(&tpl), Some("40pin"));
        assert!(blocked.blocked.is_some() && !blocked.chip.include);
    }

    #[test]
    fn group_template_keeps_only_what_everyone_agrees_on() {
        let mut a = Chip::empty("A");
        a.power_sequence = "VccVpp1".into();
        let mut b = Chip::empty("B");
        b.power_sequence = "VccVpp2".into();
        let t = Template::from_group(&[&a, &b]).unwrap();
        assert_eq!(t.core_type.as_deref(), Some("bit14_B"));
        assert_eq!(t.power_sequence, None);
    }

    /// Con los paquetes descomprimidos o `.atpack` (PICBRNCRAFT_DFP=ruta): 16F887 y 18F2550 reproducen la lista.
    #[test]
    fn real_packs_match_the_builtin_chips() {
        let Some(path) = std::env::var_os("PICBRNCRAFT_DFP") else { return };
        let src = Source::open(Path::new(&path)).unwrap();
        for chip in crate::chipdb::builtin().iter().filter(|c| src.has(&c.name)) {
            let d = src.device(&chip.name).unwrap();
            assert_eq!(d.devid.map(|v| v & 0xFFE0), Some(chip.chip_id & 0xFFE0), "{} ID", chip.name);
            assert_eq!(d.rom_words, chip.rom_size, "{} ROM", chip.name);
            assert_eq!(d.eeprom_bytes, chip.eeprom_size, "{} EEPROM", chip.name);
            let (lists, _) = fuse_lists(&d, Some(chip.fuse_blank.len()));
            let masks = |l: &[FuseList]| {
                let mut m: Vec<(usize, u16)> = l.iter().map(|x| (x.fuse, x.mask())).collect();
                m.sort();
                m
            };
            for (f, m) in masks(&chip.lists) {
                assert!(masks(&lists).contains(&(f, m)), "{}: falta el campo FUSE{} {:04X}", chip.name, f + 1, m);
            }
        }
    }
}
