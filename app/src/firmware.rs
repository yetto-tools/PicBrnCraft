//! Firmware del programador (el PIC16F628A que va dentro de la placa K128/K149/K150/K182)
//! y corrección de archivos HEX al estilo fixhex2.
//!
//! El análisis no ejecuta nada: decodifica las palabras PIC14 del HEX y busca
//! patrones fijos (ver MECHANICS.md): el byte de tipo que se envía tras la 'B'
//! al reiniciar, la cadena de protocolo ("P18A"), el último comando aceptado
//! y la palabra de configuración del 16F628A.

use crate::hexfile::{self, ByteMap};
use sha2::{Digest, Sha256};

/// Huellas de los firmwares conocidos (SHA-256 del contenido decodificado, no del texto).
const KNOWN: &[(&str, &str)] = &[
    ("K150 (epk150.hex, P18A, 2007)", "5cd25338171c2c0f67dc9a3c994348c2a4f6ae17bf25d3f160edb3b484dc3ca8"),
    ("K128 (epk128.hex, P18A, 2007)", "f9b60c64e1dc7402a73858d5510496411bd8d4d941af0b7f55b5e86eb5d52ba3"),
    ("K149-A (epk149a.hex, P18A, 2007)", "7e80fe6630c564d310cda906e1f242266d42a4210f002a55ca377d408ffae4ef"),
    ("K149-B a F (epk149bf.hex, P18A, 2007)", "080d7f5c5538c26872a921d21550c59b7d3edfc1bfd1ab706f019a0b7c3b0d26"),
    ("K182 (epk182.hex, P18A, 2007)", "18dd3141e5bd0e2ec9c4fa0269886c9999bc255bcce680218c3466fbfdd0c030"),
];

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct FirmwareReport {
    pub digest: String,
    pub known: Option<String>,
    pub words: usize,
    pub type_code: Option<u8>,
    pub protocol: Option<String>,
    pub max_command: Option<u8>,
    pub config: Option<u16>,
    pub eeprom_text: String,
    pub lines: Vec<String>,
}

/// SHA-256 de los bytes del HEX (dirección y valor), independiente del formato de las líneas.
pub fn content_digest(map: &ByteMap) -> String {
    let mut h = Sha256::new();
    for (a, b) in map {
        h.update(a.to_le_bytes());
        h.update([*b]);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn is_movlw(w: u16) -> Option<u8> {
    if (0x3000..=0x33FF).contains(&w) {
        Some(w as u8)
    } else {
        None
    }
}

/// `movwf TXREG` (registro 0x19 del 16F628A).
const MOVWF_TXREG: u16 = 0x0099;

pub fn analyze(map: &ByteMap) -> FirmwareReport {
    let digest = content_digest(map);
    let known = KNOWN.iter().find(|(_, d)| *d == digest).map(|(n, _)| n.to_string());
    // Memoria de programa: 2048 palabras (16F628A), palabras little-endian.
    let mut words = vec![0x3FFFu16; 2048];
    let mut used = 0;
    for i in 0..2048u32 {
        let lo = map.get(&(i * 2));
        let hi = map.get(&(i * 2 + 1));
        if lo.is_some() || hi.is_some() {
            words[i as usize] = (*lo.unwrap_or(&0xFF) as u16 | ((*hi.unwrap_or(&0x3F) as u16) << 8)) & 0x3FFF;
            used += 1;
        }
    }
    // Tipo de placa: movlw 'B'; movwf TXREG; movlw X; movwf TXREG (rutina de arranque).
    let mut type_code = None;
    for i in 0..words.len().saturating_sub(4) {
        if is_movlw(words[i]) == Some(b'B') && words[i + 1] == MOVWF_TXREG && words[i + 3] == MOVWF_TXREG {
            if let Some(x) = is_movlw(words[i + 2]) {
                type_code = Some(x);
                break;
            }
        }
    }
    // Caracteres enviados (movlw c seguido de movwf TXREG).
    let sends: Vec<(usize, u8)> =
        (0..words.len() - 1).filter(|&i| words[i + 1] == MOVWF_TXREG).filter_map(|i| is_movlw(words[i]).map(|c| (i, c))).collect();
    let mut protocol = None;
    for k in 0..sends.len().saturating_sub(3) {
        let group = &sends[k..k + 4];
        let close = group[3].0 - group[0].0 <= 12;
        let text: String = group.iter().map(|(_, c)| *c as char).collect();
        if close && text.starts_with('P') && text.chars().skip(1).all(|c| c.is_ascii_alphanumeric()) {
            protocol = Some(text);
            break;
        }
    }
    // Último comando: movf 0x37,w ; sublw N (el comando recibido se compara con N).
    let max_command =
        (0..words.len() - 1).find(|&i| words[i] == 0x0837 && (0x3C00..=0x3DFF).contains(&words[i + 1])).map(|i| words[i + 1] as u8);
    // Configuración en 0x2007 (bytes 0x400E/0x400F).
    let config = match (map.get(&0x400E), map.get(&0x400F)) {
        (Some(l), Some(h)) => Some(*l as u16 | ((*h as u16) << 8)),
        _ => None,
    };
    // EEPROM en 0x2100 (bytes 0x4200..), un byte por palabra.
    let mut eeprom_text = String::new();
    for i in 0..128u32 {
        if let Some(b) = map.get(&(0x4200 + i * 2)) {
            eeprom_text.push(if (0x20..0x7F).contains(b) { *b as char } else { '·' });
        }
    }

    let mut lines = vec![];
    lines.push(match &known {
        Some(n) => tf!("Firmware reconocido: {n}", "Known firmware: {n}", n = n),
        None => t!(
            "Firmware no reconocido (no coincide con ningún epk*.hex conocido)",
            "Firmware not recognized (does not match any known epk*.hex)"
        )
        .into(),
    });
    lines.push(tf!("Huella SHA-256 del contenido: {digest}", "SHA-256 of the content: {digest}", digest = digest));
    lines.push(tf!(
        "Memoria de programa usada: {used} de 2048 palabras (PIC16F628A)",
        "Program memory used: {used} of 2048 words (PIC16F628A)",
        used = used
    ));
    lines.push(match type_code {
        Some(t) => {
            tf!(
                "Al reiniciar envía 'B' y el tipo {t} → {}",
                "On reset it sends 'B' and type {t} → {}",
                crate::protocol::firmware_name(t),
                t = t
            )
        }
        None => t!("No se encontró la rutina de arranque ('B' + tipo)", "Start-up routine not found ('B' + type)").into(),
    });
    lines.push(match &protocol {
        Some(p) => tf!("Protocolo que responde: {p}", "Protocol it answers: {p}", p = p),
        None => t!("No se encontró la cadena de protocolo", "Protocol string not found").into(),
    });
    if let Some(n) = max_command {
        lines.push(tf!("Acepta comandos 0 a {n}; los mayores responden 'Q'", "Accepts commands 0 to {n}; higher ones answer 'Q'", n = n));
    }
    match config {
        Some(c) => {
            lines.push(tf!("Configuración 0x2007 = {c:04X}", "Configuration 0x2007 = {c:04X}", c = c));
            lines.extend(decode_628a_config(c).into_iter().map(|s| format!("   {s}")));
        }
        None => lines.push(t!("El HEX no trae palabra de configuración", "The HEX has no configuration word").into()),
    }
    if !eeprom_text.is_empty() {
        lines.push(tf!("Texto en la EEPROM: {}", "Text in EEPROM: {}", eeprom_text.trim_end_matches('·')));
    }
    lines.push(
        t!(
            "Se graba en un PIC16F628A con otro programador; la placa no puede grabar su propio chip.",
            "It is written to a PIC16F628A with another programmer; the board cannot program its own chip."
        )
        .into(),
    );
    FirmwareReport { digest, known, words: used, type_code, protocol, max_command, config, eeprom_text, lines }
}

/// Bits de la palabra de configuración del PIC16F628A (hoja de datos DS40044).
pub fn decode_628a_config(c: u16) -> Vec<String> {
    let fosc = ((c >> 2) & 0b100) | (c & 0b11);
    let osc = match fosc {
        0 => "LP",
        1 => "XT",
        2 => t!("HS (cristal de alta velocidad)", "HS (high-speed crystal)"),
        3 => "EC",
        4 => t!("INTOSC, RA6 E/S", "INTOSC, RA6 I/O"),
        5 => "INTOSC, RA6 CLKOUT",
        6 => t!("RC, RA6 E/S", "RC, RA6 I/O"),
        _ => "RC, RA6 CLKOUT",
    };
    let on = |b: bool| if b { t!("activado", "enabled") } else { t!("desactivado", "disabled") };
    vec![
        tf!("Oscilador: {osc}", "Oscillator: {osc}", osc = osc),
        tf!("Watchdog: {}", "Watchdog: {}", on(c & (1 << 2) != 0)),
        tf!("Power-up timer: {}", "Power-up timer: {}", on(c & (1 << 3) == 0)),
        tf!("MCLR: {}", "MCLR: {}", on(c & (1 << 5) != 0)),
        tf!("Brown-out: {}", "Brown-out: {}", on(c & (1 << 6) != 0)),
        tf!("Programación a bajo voltaje (LVP): {}", "Low-voltage programming (LVP): {}", on(c & (1 << 7) != 0)),
        tf!("Protección de EEPROM (CPD): {}", "EEPROM protection (CPD): {}", on(c & (1 << 8) == 0)),
        tf!(
            "Protección de código (CP): {}",
            "Code protection (CP): {}",
            if c & (1 << 13) == 0 {
                t!("ACTIVADA: el chip grabado no se puede leer de vuelta", "ENABLED: the written chip cannot be read back")
            } else {
                t!("desactivada", "disabled")
            }
        ),
    ]
}

/// Lo que hacía fixhex2 según el readme: deja todas las líneas con un número par de
/// bytes, alineadas a palabra, para que MicroBrn las acepte. Los bytes que faltan
/// para completar una palabra se rellenan con FF.
pub fn fix_hex(map: &ByteMap) -> (ByteMap, usize) {
    let mut out = map.clone();
    let mut filled = 0;
    for a in map.keys() {
        let partner = a ^ 1;
        if let std::collections::btree_map::Entry::Vacant(e) = out.entry(partner) {
            e.insert(0xFF);
            filled += 1;
        }
    }
    (out, filled)
}

/// Cuántas líneas de datos del texto tienen un número impar de bytes o empiezan en dirección impar.
pub fn odd_records(text: &str) -> usize {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix(':'))
        .filter(|h| h.len() >= 8)
        .filter(|h| {
            let n = u8::from_str_radix(&h[0..2], 16).unwrap_or(0);
            let addr = u16::from_str_radix(&h[2..6], 16).unwrap_or(0);
            let kind = &h[6..8];
            kind == "00" && (n % 2 == 1 || addr % 2 == 1)
        })
        .count()
}

pub fn fix_file(input: &std::path::Path, output: &std::path::Path) -> Result<String, String> {
    let text = std::fs::read_to_string(input).map_err(|e| format!("No se pudo leer {}: {e}", input.display()))?;
    let odd = odd_records(&text);
    let map = hexfile::parse_intel_hex(&text)?;
    let (fixed, filled) = fix_hex(&map);
    std::fs::write(output, hexfile::write_intel_hex(&fixed)).map_err(|e| tf!("No se pudo guardar: {e}", "Could not save: {e}", e = e))?;
    Ok(tf!(
        "{odd} líneas impares o desalineadas; {filled} bytes rellenados con FF; guardado {}",
        "{odd} odd or misaligned lines; {filled} bytes padded with FF; saved {}",
        output.display(),
        odd = odd,
        filled = filled
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_config_and_fixes_odd_lines() {
        let l = decode_628a_config(0x032A);
        assert!(l[0].contains("HS"));
        assert!(l.last().unwrap().contains("ACTIVADA"));
        let map = hexfile::parse_intel_hex(":03000000010203F7\n:00000001FF\n").unwrap();
        assert_eq!(odd_records(":03000000010203F7\n"), 1);
        let (fixed, filled) = fix_hex(&map);
        assert_eq!(filled, 1);
        assert_eq!(fixed[&3], 0xFF);
        assert!(odd_records(&hexfile::write_intel_hex(&fixed)) == 0);
    }
}
