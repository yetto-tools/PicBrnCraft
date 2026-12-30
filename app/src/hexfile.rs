//! Lectura y escritura de archivos Intel HEX y su traducción a la memoria de un PIC.
//!
//! Direcciones (en bytes del archivo HEX):
//! * 12/14 bits: palabra = dirección/2. ID en 0x2000-0x2003, fusibles en 0x2007..,
//!   EEPROM en 0x2100.. (un byte por palabra). En 12 bits los fusibles van en 0xFFF.
//! * 16 bits (18F): ROM en bytes, ID en 0x200000, fusibles en 0x300000 (palabras
//!   little-endian), EEPROM en 0xF00000.

use crate::chipdb::{Chip, CoreFamily};
use std::collections::BTreeMap;
use std::path::Path;

/// Contenido completo de un chip: lo que se programa o se leyó.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub rom: Vec<u16>,
    pub eeprom: Vec<u8>,
    /// Bytes de ID (4 para 12/14 bits, 8 para 18F).
    pub id: Vec<u8>,
    pub fuses: Vec<u16>,
    pub cal: Option<u16>,
    /// CONFIG2 (0x2008) de un 16F88x, del HEX o leída del chip. Solo informativa: la placa no la graba ni se compara.
    pub config2: Option<u16>,
    /// Palabra de calibración de fábrica (0x2009) de un 16F88x leída del chip (oscilador interno, POR y BOR). Solo informativa.
    pub cal2009: Option<u16>,
}

impl Image {
    pub fn blank(chip: &Chip) -> Image {
        let fam = chip.family();
        Image {
            rom: vec![fam.word_mask(); chip.rom_size as usize],
            eeprom: vec![0xFF; chip.eeprom_size as usize],
            id: vec![if fam == CoreFamily::Bit16 { 0xFF } else { 0x0F }; id_len(fam)],
            fuses: chip.blank_fuses(),
            cal: None,
            config2: None,
            cal2009: None,
        }
    }

    /// Cuántas palabras de ROM no están en blanco (para saber hasta dónde programar).
    pub fn used_rom_words(&self, chip: &Chip) -> usize {
        let blank = chip.family().word_mask();
        self.rom.iter().rposition(|&w| w != blank).map(|p| p + 1).unwrap_or(0)
    }

    /// Cuántas palabras de programa y bytes de EEPROM tienen datos (no en blanco): lo que ocupa, como en MPLAB.
    pub fn memory_use(&self, chip: &Chip) -> (usize, usize) {
        let blank = chip.family().word_mask();
        (self.rom.iter().filter(|&&w| w != blank).count(), self.eeprom.iter().filter(|&&b| b != 0xFF).count())
    }

    pub fn used_eeprom_bytes(&self) -> usize {
        self.eeprom.iter().rposition(|&b| b != 0xFF).map(|p| p + 1).unwrap_or(0)
    }
}

/// Direcciones de palabra de un chip de 14 bits en el HEX.
pub fn id_address(chip: &Chip) -> u32 {
    if chip.enhanced() {
        0x8000
    } else {
        0x2000
    }
}

pub fn config_address(chip: &Chip) -> u32 {
    id_address(chip) + 7
}

fn eeprom_address(chip: &Chip) -> u32 {
    if chip.enhanced() {
        0xF000
    } else {
        0x2100
    }
}

pub fn id_len(fam: CoreFamily) -> usize {
    if fam == CoreFamily::Bit16 {
        8
    } else {
        4
    }
}

/// Bytes sueltos de un archivo HEX: dirección → valor.
pub type ByteMap = BTreeMap<u32, u8>;

pub fn parse_intel_hex(text: &str) -> Result<ByteMap, String> {
    let mut map = ByteMap::new();
    let mut upper: u32 = 0;
    let mut segment: u32 = 0;
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let Some(hex) = line.strip_prefix(':') else {
            return Err(tf!("Línea {}: no empieza con ':'", "Line {}: does not start with ':'", n + 1));
        };
        if hex.len() < 10 || hex.len() % 2 != 0 {
            return Err(tf!("Línea {}: longitud inválida", "Line {}: invalid length", n + 1));
        }
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
            .collect::<Result<_, _>>()
            .map_err(|_| tf!("Línea {}: caracteres no hexadecimales", "Line {}: non-hexadecimal characters", n + 1))?;
        let len = bytes[0] as usize;
        if bytes.len() != len + 5 {
            return Err(tf!("Línea {}: el largo no coincide", "Line {}: length mismatch", n + 1));
        }
        let sum: u8 = bytes.iter().fold(0u8, |a, b| a.wrapping_add(*b));
        if sum != 0 {
            return Err(tf!("Línea {}: checksum incorrecto", "Line {}: bad checksum", n + 1));
        }
        let addr = ((bytes[1] as u32) << 8) | bytes[2] as u32;
        let kind = bytes[3];
        let data = &bytes[4..4 + len];
        match kind {
            0 => {
                let base = upper + segment;
                for (i, b) in data.iter().enumerate() {
                    map.insert(base + addr + i as u32, *b);
                }
            }
            1 => break,
            2 if len == 2 => {
                segment = (((data[0] as u32) << 8) | data[1] as u32) << 4;
                upper = 0;
            }
            4 if len == 2 => {
                upper = (((data[0] as u32) << 8) | data[1] as u32) << 16;
                segment = 0;
            }
            _ => {}
        }
    }
    Ok(map)
}

pub fn write_intel_hex(map: &ByteMap) -> String {
    let mut out = String::new();
    let mut upper: Option<u32> = None;
    let addrs: Vec<u32> = map.keys().copied().collect();
    let mut i = 0;
    while i < addrs.len() {
        let start = addrs[i];
        let mut chunk = vec![map[&start]];
        let mut j = i + 1;
        while j < addrs.len()
            && addrs[j] == start + chunk.len() as u32
            && chunk.len() < 16
            && (addrs[j] & 0xF) != 0
            && (addrs[j] >> 16) == (start >> 16)
        {
            chunk.push(map[&addrs[j]]);
            j += 1;
        }
        let up = start >> 16;
        if upper != Some(up) {
            let rec = [2u8, 0, 0, 4, (up >> 8) as u8, up as u8];
            out.push_str(&record(&rec));
            upper = Some(up);
        }
        let mut rec = vec![chunk.len() as u8, (start >> 8) as u8, start as u8, 0];
        rec.extend_from_slice(&chunk);
        out.push_str(&record(&rec));
        i = j;
    }
    out.push_str(":00000001FF\n");
    out
}

fn record(bytes: &[u8]) -> String {
    let sum = bytes.iter().fold(0u8, |a, b| a.wrapping_add(*b));
    let mut s = String::from(":");
    for b in bytes {
        s.push_str(&format!("{b:02X}"));
    }
    s.push_str(&format!("{:02X}\n", 0u8.wrapping_sub(sum)));
    s
}

fn word_at(map: &ByteMap, byte_addr: u32) -> Option<u16> {
    let lo = map.get(&byte_addr);
    let hi = map.get(&(byte_addr + 1));
    if lo.is_none() && hi.is_none() {
        return None;
    }
    Some((*lo.unwrap_or(&0xFF) as u16) | ((*hi.unwrap_or(&0xFF) as u16) << 8))
}

/// Estadística de lo que se encontró al traducir un HEX.
#[derive(Default, Debug, Clone)]
pub struct LoadReport {
    pub rom_words: usize,
    pub eeprom_bytes: usize,
    pub fuses_found: bool,
    pub id_found: bool,
    pub outside: usize,
    /// CONFIG2 (0x2008) presente en el HEX de un chip con una sola palabra de fusibles.
    pub config2: Option<u16>,
}

pub fn image_from_map(chip: &Chip, map: &ByteMap) -> (Image, LoadReport) {
    let mut img = Image::blank(chip);
    let mut rep = LoadReport::default();
    let fam = chip.family();
    let mask = fam.word_mask();
    match fam {
        CoreFamily::Bit16 => {
            for (&a, &b) in map.iter() {
                if a < chip.rom_size * 2 {
                    let w = (a / 2) as usize;
                    if a % 2 == 0 {
                        img.rom[w] = (img.rom[w] & 0xFF00) | b as u16;
                    } else {
                        img.rom[w] = (img.rom[w] & 0x00FF) | ((b as u16) << 8);
                    }
                    rep.rom_words += (a % 2 == 0) as usize;
                } else if (0x200000..0x200008).contains(&a) {
                    img.id[(a - 0x200000) as usize] = b;
                    rep.id_found = true;
                } else if (0x300000..0x300000 + 2 * img.fuses.len() as u32).contains(&a) {
                    let k = ((a - 0x300000) / 2) as usize;
                    if a % 2 == 0 {
                        img.fuses[k] = (img.fuses[k] & 0xFF00) | b as u16;
                    } else {
                        img.fuses[k] = (img.fuses[k] & 0x00FF) | ((b as u16) << 8);
                    }
                    rep.fuses_found = true;
                } else if a >= 0xF00000 && a < 0xF00000 + chip.eeprom_size {
                    img.eeprom[(a - 0xF00000) as usize] = b;
                    rep.eeprom_bytes += 1;
                } else {
                    rep.outside += 1;
                }
            }
        }
        _ => {
            let words: BTreeMap<u32, u16> = map
                .keys()
                .map(|a| a / 2)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .filter_map(|w| word_at(map, w * 2).map(|v| (w, v)))
                .collect();
            let cfg_word = match fam {
                CoreFamily::Bit12 => 0xFFF,
                _ => config_address(chip),
            };
            let (id_word, ee_word) = (id_address(chip), eeprom_address(chip));
            for (&w, &v) in words.iter() {
                if w < chip.rom_size {
                    img.rom[w as usize] = v & mask;
                    rep.rom_words += 1;
                } else if fam == CoreFamily::Bit14 && (id_word..id_word + 4).contains(&w) {
                    img.id[(w - id_word) as usize] = (v & 0xFF) as u8;
                    rep.id_found = true;
                } else if fam == CoreFamily::Bit12 && w >= chip.rom_size && w < chip.rom_size + 4 {
                    img.id[(w - chip.rom_size) as usize] = (v & 0xFF) as u8;
                    rep.id_found = true;
                } else if w >= cfg_word && w < cfg_word + img.fuses.len() as u32 {
                    img.fuses[(w - cfg_word) as usize] = v & mask;
                    rep.fuses_found = true;
                } else if fam == CoreFamily::Bit14 && w == 0x2008 {
                    rep.config2 = Some(v & mask);
                    img.config2 = rep.config2;
                } else if fam == CoreFamily::Bit14 && w >= ee_word && w < ee_word + chip.eeprom_size {
                    img.eeprom[(w - ee_word) as usize] = (v & 0xFF) as u8;
                    rep.eeprom_bytes += 1;
                } else {
                    rep.outside += 1;
                }
            }
        }
    }
    (img, rep)
}

/// «PIC16LF887» → «16F887»; `None` si la palabra no es el nombre de un PIC.
fn pic_name(word: &str) -> Option<String> {
    let w = word.to_ascii_uppercase();
    let w = w.strip_prefix("PIC").unwrap_or(&w).replacen("LF", "F", 1);
    let rest = ["10F", "12F", "12C", "16F", "16C", "18F"].iter().find_map(|p| w.strip_prefix(p))?;
    rest.starts_with(|c: char| c.is_ascii_digit()).then(|| w.clone())
}

/// El PIC para el que dice estar compilado el .hex: el del proyecto MPLAB X que lo contiene o, sin proyecto, el que
/// aparece en el nombre del archivo.
fn declared_chip(path: &Path) -> Option<String> {
    let project = path.ancestors().skip(1).find_map(|dir| std::fs::read_to_string(dir.join("nbproject/configurations.xml")).ok());
    if let Some(xml) = project {
        let device = xml.split("<targetDevice>").nth(1).and_then(|rest| rest.split('<').next());
        if let Some(name) = device.and_then(|d| pic_name(d.trim())) {
            return Some(name);
        }
    }
    path.file_stem()?.to_str()?.split(|c: char| !c.is_ascii_alphanumeric()).find_map(pic_name)
}

/// Por qué el .hex cargado no parece ser para `chip` (vacío si nada lo indica). Un HEX no lleva el nombre del PIC:
/// esto detecta los errores evidentes, no garantiza que sea el correcto.
pub fn target_problems(chip: &Chip, path: Option<&Path>, map: &ByteMap) -> Vec<String> {
    let mut problems = Vec::new();
    if let Some(declared) = path.and_then(declared_chip) {
        if pic_name(&chip.name) != Some(declared.clone()) {
            problems.push(tf!(
                "El programa está hecho para el PIC{declared} y el chip elegido es el {}",
                "The program was built for the PIC{declared} and the selected chip is the {}",
                chip.name,
                declared = declared
            ));
        }
    }
    let (_, rep) = image_from_map(chip, map);
    if rep.outside > 0 {
        problems.push(tf!(
            "{} datos del archivo no caben en la memoria del {} y no se grabarían",
            "{} values in the file do not fit in the {}'s memory and would not be written",
            rep.outside,
            chip.name
        ));
    }
    // Un HEX de 16F trae su configuración en 0x2007 (byte 0x400E), que en un 18F cae dentro del programa.
    if chip.family() == CoreFamily::Bit16 && !rep.fuses_found && map.contains_key(&0x400E) {
        problems.push(t!("Parece un programa de un PIC16, no de un PIC18", "It looks like a PIC16 program, not a PIC18 one").into());
    }
    problems
}

/// `full`: guardar también las zonas en blanco (toda la ROM y la EEPROM).
pub fn map_from_image(chip: &Chip, img: &Image, full: bool) -> ByteMap {
    let mut map = ByteMap::new();
    let fam = chip.family();
    let blank = fam.word_mask();
    let used = if full { img.rom.len() } else { img.used_rom_words(chip) };
    let ee_used = if full { img.eeprom.len() } else { img.used_eeprom_bytes() };
    let put_word = |map: &mut ByteMap, byte_addr: u32, w: u16| {
        map.insert(byte_addr, (w & 0xFF) as u8);
        map.insert(byte_addr + 1, (w >> 8) as u8);
    };
    for (i, &w) in img.rom.iter().enumerate().take(used) {
        if w != blank || i < used {
            put_word(&mut map, i as u32 * 2, w);
        }
    }
    match fam {
        CoreFamily::Bit16 => {
            for (i, &b) in img.id.iter().enumerate() {
                map.insert(0x200000 + i as u32, b);
            }
            for (i, &f) in img.fuses.iter().enumerate() {
                put_word(&mut map, 0x300000 + 2 * i as u32, f);
            }
            for (i, &b) in img.eeprom.iter().enumerate().take(ee_used) {
                map.insert(0xF00000 + i as u32, b);
            }
        }
        CoreFamily::Bit14 => {
            for (i, &b) in img.id.iter().enumerate() {
                put_word(&mut map, (id_address(chip) + i as u32) * 2, b as u16);
            }
            for (i, &f) in img.fuses.iter().enumerate() {
                put_word(&mut map, (config_address(chip) + i as u32) * 2, f);
            }
            for (i, &b) in img.eeprom.iter().enumerate().take(ee_used) {
                put_word(&mut map, (eeprom_address(chip) + i as u32) * 2, b as u16);
            }
        }
        CoreFamily::Bit12 => {
            for (i, &b) in img.id.iter().enumerate() {
                put_word(&mut map, (chip.rom_size + i as u32) * 2, b as u16);
            }
            for (i, &f) in img.fuses.iter().enumerate() {
                put_word(&mut map, (0xFFF + i as u32) * 2, f);
            }
        }
    }
    map
}

pub fn load_file(chip: &Chip, path: &std::path::Path) -> Result<(Image, LoadReport, ByteMap), String> {
    let text =
        std::fs::read_to_string(path).map_err(|e| tf!("No se pudo leer {}: {e}", "Could not read {}: {e}", path.display(), e = e))?;
    let map = parse_intel_hex(&text)?;
    let (img, rep) = image_from_map(chip, &map);
    Ok((img, rep, map))
}

/// "Fusionar": agrega los bytes de otro HEX encima del actual.
pub fn merge(base: &ByteMap, extra: &ByteMap) -> ByteMap {
    let mut m = base.clone();
    for (k, v) in extra {
        m.insert(*k, *v);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_for_another_pic_is_reported() {
        let chips = crate::chipdb::builtin();
        let chip = chips.iter().find(|c| c.name == "16F887").unwrap();
        let mut map = ByteMap::new();
        map.insert(0, 0);
        map.insert(1, 0);
        assert!(target_problems(chip, None, &map).is_empty());
        assert!(target_problems(chip, Some(Path::new("x/16LF887_blink.hex")), &map).is_empty());
        assert_eq!(target_problems(chip, Some(Path::new("x/18F45K22_BLINK.hex")), &map).len(), 1);
        map.insert(0x60_0000, 1);
        map.insert(0x60_0001, 1);
        assert_eq!(target_problems(chip, None, &map).len(), 1);
    }

    #[test]
    fn roundtrip_14bit() {
        let chips = crate::chipdb::builtin();
        let chip = chips.iter().find(|c| c.name == "16F887").unwrap();
        let mut img = Image::blank(chip);
        img.rom[0] = 0x2805;
        img.rom[5] = 0x1683;
        img.fuses[0] = 0x20F4;
        img.eeprom[0] = 0x12;
        let text = write_intel_hex(&map_from_image(chip, &img, false));
        let (back, rep) = image_from_map(chip, &parse_intel_hex(&text).unwrap());
        assert_eq!(back.rom[0], 0x2805);
        assert_eq!(back.rom[5], 0x1683);
        assert_eq!(back.fuses[0], 0x20F4);
        assert_eq!(back.eeprom[0], 0x12);
        assert!(rep.fuses_found);
    }

    #[test]
    fn config2_of_a_16f88x_is_kept_for_display_but_not_as_a_fuse() {
        let chips = crate::chipdb::builtin();
        let chip = chips.iter().find(|c| c.name == "16F887").unwrap();
        let mut map = ByteMap::new();
        // CONFIG1 en 0x2007 y CONFIG2 en 0x2008 (direcciones de byte = 2 × palabra, byte bajo primero).
        for (word, v) in [(0x2007u32, 0x20F4u16), (0x2008, 0x3EFF)] {
            map.insert(word * 2, (v & 0xFF) as u8);
            map.insert(word * 2 + 1, (v >> 8) as u8);
        }
        let (img, rep) = image_from_map(chip, &map);
        assert_eq!(img.fuses, vec![0x20F4], "CONFIG2 no es un fusible: la placa no la graba ni se compara");
        assert_eq!(img.config2, Some(0x3EFF));
        assert_eq!(rep.config2, Some(0x3EFF));
        assert_eq!(Image::blank(chip).config2, None);
    }
}
