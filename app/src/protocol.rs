//! Protocolo serie "P18A" del firmware del K150 (y K128/K149/K182 de la misma familia).
//!
//! Todo lo de aquí se dedujo del firmware `epk150.hex` (ver MECHANICS.md, con las
//! direcciones de cada rutina). El programa original microbrn.exe está comprimido
//! y no se pudo leer su código.

use crate::chipdb::{Chip, CoreFamily};
use std::time::Duration;

pub type Res<T> = Result<T, String>;

/// Un canal de bytes hacia el programador (puerto serie real o simulador).
pub trait Link: Send {
    fn write_all(&mut self, data: &[u8]) -> Res<()>;
    fn read_byte(&mut self, timeout: Duration) -> Res<u8>;
    fn set_dtr(&mut self, on: bool) -> Res<()>;
    fn clear_input(&mut self) -> Res<()>;
}

pub struct SerialLink {
    port: Box<dyn serialport::SerialPort>,
}

impl SerialLink {
    pub fn open(name: &str, baud: u32) -> Res<SerialLink> {
        let port = serialport::new(name, baud)
            .data_bits(serialport::DataBits::Eight)
            .parity(serialport::Parity::None)
            .stop_bits(serialport::StopBits::One)
            .flow_control(serialport::FlowControl::None)
            .timeout(Duration::from_millis(500))
            .open()
            .map_err(|e| tf!("No se pudo abrir {name}: {e}", "Could not open {name}: {e}", name = name, e = e))?;
        Ok(SerialLink { port })
    }
}

impl Link for SerialLink {
    fn write_all(&mut self, data: &[u8]) -> Res<()> {
        use std::io::Write;
        self.port.write_all(data).map_err(|e| tf!("Error al escribir en el puerto: {e}", "Error writing to the port: {e}", e = e))?;
        self.port.flush().map_err(|e| tf!("Error al vaciar el puerto: {e}", "Error flushing the port: {e}", e = e))
    }
    fn read_byte(&mut self, timeout: Duration) -> Res<u8> {
        use std::io::Read;
        let _ = self.port.set_timeout(timeout);
        let mut b = [0u8; 1];
        match self.port.read(&mut b) {
            Ok(1) => Ok(b[0]),
            Ok(_) => Err(t!("El programador no respondió (tiempo agotado)", "The programmer did not answer (timed out)").into()),
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {
                Err(t!("El programador no respondió (tiempo agotado)", "The programmer did not answer (timed out)").into())
            }
            Err(e) => Err(tf!("Error al leer del puerto: {e}", "Error reading from the port: {e}", e = e)),
        }
    }
    fn set_dtr(&mut self, on: bool) -> Res<()> {
        self.port.write_data_terminal_ready(on).map_err(|e| tf!("No se pudo cambiar DTR: {e}", "Could not change DTR: {e}", e = e))
    }
    fn clear_input(&mut self) -> Res<()> {
        self.port
            .clear(serialport::ClearBuffer::Input)
            .map_err(|e| tf!("No se pudo limpiar el puerto: {e}", "Could not clear the port: {e}", e = e))
    }
}

#[allow(dead_code)]
pub fn list_ports() -> Vec<String> {
    serialport::available_ports().map(|v| v.into_iter().map(|p| p.port_name).collect()).unwrap_or_default()
}

/// Un puerto serie con el chip USB-serie que lo maneja, si se reconoce.
#[derive(Clone, Debug)]
pub struct PortInfo {
    pub name: String,
    pub description: String,
    pub chip: String,
    pub advice: String,
}

/// Reconoce el chip USB-serie por su VID/PID (los que suelen traer las placas K150 y sus clones).
pub fn usb_chip(vid: u16, pid: u16) -> (String, String) {
    match (vid, pid) {
        (0x067B, 0x2303) => (
            "Prolific PL2303".into(),
            t!(
                "En esta PC funcionó el instalador v1.2.1.0 (driver 3.3.11.152 de 2010), que acepta los chips HXA/XA \
             y los clones. Los drivers nuevos (v1.7.0 de la carpeta y posteriores) los rechazan con el error 10 en \
             Windows 8 o más nuevo: evite que Windows Update cambie el driver.",
                "The v1.2.1.0 installer (driver 3.3.11.152 from 2010) worked on this PC; it accepts HXA/XA chips \
                 on Windows 8 or newer: keep Windows Update from replacing the driver."
            )
            .into(),
        ),
        (0x067B, 0x2304) => (
            "Prolific PL2303TB".into(),
            t!("Compatible con el driver v1.7.0 y Windows 8 o más nuevo.", "Works with driver v1.7.0 on Windows 8 or newer.").into(),
        ),
        (0x067B, _) => ("Prolific".into(), t!("Chip Prolific de otro modelo.", "Prolific chip of another model.").into()),
        (0x1A86, 0x7523) | (0x1A86, 0x5523) => (
            "WCH CH340/CH341".into(),
            t!("Driver de WCH (CH341SER); funciona en Windows 10/11.", "WCH driver (CH341SER); works on Windows 10/11.").into(),
        ),
        (0x1A86, 0x55D3) | (0x1A86, 0x55D4) => {
            ("WCH CH343/CH9102".into(), t!("Driver de WCH (CH343SER).", "WCH driver (CH343SER).").into())
        }
        (0x0403, _) => ("FTDI".into(), t!("Driver incluido en Windows.", "Driver included in Windows.").into()),
        (0x10C4, 0xEA60) => ("Silicon Labs CP210x".into(), t!("Driver de Silicon Labs.", "Silicon Labs driver.").into()),
        _ => (format!("USB {vid:04X}:{pid:04X}"), t!("Chip USB-serie no reconocido.", "Unrecognized USB-serial chip.").into()),
    }
}

pub fn list_ports_detailed() -> Vec<PortInfo> {
    let mut out = vec![];
    for p in serialport::available_ports().unwrap_or_default() {
        let (description, chip, advice) = match &p.port_type {
            serialport::SerialPortType::UsbPort(u) => {
                let (chip, advice) = usb_chip(u.vid, u.pid);
                let desc = [u.manufacturer.clone(), u.product.clone()].into_iter().flatten().collect::<Vec<_>>().join(" ");
                (desc, chip, advice)
            }
            serialport::SerialPortType::PciPort => {
                (t!("Puerto serie de la placa base", "Motherboard serial port").into(), "RS-232".into(), String::new())
            }
            serialport::SerialPortType::BluetoothPort => {
                ("Bluetooth".into(), "Bluetooth".into(), t!("No es el programador.", "Not the programmer.").into())
            }
            serialport::SerialPortType::Unknown => (
                t!("sin datos USB", "no USB data").into(),
                t!("no USB", "not USB").into(),
                t!("Probablemente Bluetooth o virtual: no es el programador.", "Probably Bluetooth or virtual: not the programmer.").into(),
            ),
        };
        out.push(PortInfo { name: p.port_name, description, chip, advice });
    }
    out
}

/// Comandos del firmware (tabla de saltos en 0x035 de epk150.hex).
#[allow(dead_code)]
pub mod cmd {
    pub const NOP: u8 = 0;
    pub const EXIT: u8 = 1;
    pub const ECHO: u8 = 2;
    pub const INIT_VARS: u8 = 3;
    pub const VPP_ON: u8 = 4;
    pub const VPP_OFF: u8 = 5;
    pub const VPP_CYCLE: u8 = 6;
    pub const PROGRAM_ROM: u8 = 7;
    pub const PROGRAM_EEPROM: u8 = 8;
    pub const PROGRAM_ID_FUSES: u8 = 9;
    pub const PROGRAM_CAL: u8 = 10;
    pub const READ_ROM: u8 = 11;
    pub const READ_EEPROM: u8 = 12;
    pub const READ_CONFIG: u8 = 13;
    pub const ERASE: u8 = 14;
    pub const ROM_BLANK: u8 = 15;
    pub const EEPROM_BLANK: u8 = 16;
    pub const PROGRAM_18F_FUSES: u8 = 17;
    pub const WAIT_CHIP_IN: u8 = 18;
    pub const WAIT_CHIP_OUT: u8 = 19;
    pub const VERSION: u8 = 20;
    pub const PROTOCOL: u8 = 21;
}

pub fn firmware_name(code: u8) -> &'static str {
    match code {
        0 => "K128",
        1 => "K149-A",
        2 => "K149-B",
        3 => "K150",
        5 => "K182",
        _ => t!("desconocido", "unknown"),
    }
}

/// Configuración leída con el comando 13 ('C' + 26 bytes).
#[derive(Clone, Debug, Default)]
pub struct ChipConfig {
    pub chip_id: u16,
    pub id: [u8; 8],
    pub fuses: [u16; 7],
    pub cal: u16,
}

pub struct K150<L: Link> {
    pub link: L,
    pub firmware: u8,
    pub timeout: Duration,
}

impl<L: Link> K150<L> {
    pub fn new(link: L) -> Self {
        K150 { link, firmware: 0xFF, timeout: Duration::from_millis(3000) }
    }

    fn rd(&mut self) -> Res<u8> {
        self.link.read_byte(self.timeout)
    }

    fn rd_n(&mut self, n: usize) -> Res<Vec<u8>> {
        (0..n).map(|_| self.rd()).collect()
    }

    fn expect(&mut self, want: u8, what: &str) -> Res<()> {
        let got = self.rd().map_err(|e| format!("{what}: {e}"))?;
        if got == want {
            Ok(())
        } else {
            Err(tf!("{what}: se esperaba '{}' y llegó {}", "{what}: expected '{}' and got {}", want as char, show_byte(got), what = what))
        }
    }

    /// Reinicia la placa con un pulso en DTR; responde 'B' y el tipo de firmware (0x0D5).
    pub fn reset(&mut self, dtr_positive: bool) -> Res<u8> {
        self.link.clear_input()?;
        self.link.set_dtr(dtr_positive)?;
        std::thread::sleep(Duration::from_millis(100));
        self.link.set_dtr(!dtr_positive)?;
        std::thread::sleep(Duration::from_millis(100));
        // Puede haber basura antes de la 'B'.
        for _ in 0..8 {
            let b = self.link.read_byte(Duration::from_millis(1500)).map_err(|e| {
                tf!(
                    "Reinicio: {e}. ¿Está conectada la placa y es el puerto correcto?",
                    "Reset: {e}. Is the board plugged in and is this the right port?",
                    e = e
                )
            })?;
            if b == b'B' {
                self.firmware = self.rd()?;
                return Ok(self.firmware);
            }
        }
        Err(t!("Reinicio: no llegó la 'B' de la placa", "Reset: the board's 'B' never arrived").into())
    }

    /// Entra al modo de comandos ('P' → 'P') y envía el número de comando.
    pub fn start(&mut self, command: u8) -> Res<()> {
        self.link.write_all(b"P")?;
        self.expect(b'P', t!("Inicio de comando", "Command start"))?;
        self.link.write_all(&[command])
    }

    /// Envía un comando estando ya en modo de comandos.
    pub fn send(&mut self, command: u8) -> Res<()> {
        self.link.write_all(&[command])
    }

    /// Sale del modo de comandos (comando 1 → 'Q').
    pub fn end(&mut self) -> Res<()> {
        self.link.write_all(&[cmd::EXIT])?;
        self.expect(b'Q', t!("Fin de comandos", "End of commands"))
    }

    #[allow(dead_code)]
    pub fn echo(&mut self, b: u8) -> Res<bool> {
        self.send(cmd::ECHO)?;
        self.link.write_all(&[b])?;
        Ok(self.rd()? == b)
    }

    /// Comando 3: once bytes con los datos del chip → 'I'.
    pub fn init_vars(&mut self, chip: &Chip) -> Res<()> {
        let bytes = init_bytes(chip);
        self.send(cmd::INIT_VARS)?;
        self.link.write_all(&bytes)?;
        self.expect(b'I', t!("Configurar chip", "Configure chip"))
    }

    pub fn vpp_on(&mut self) -> Res<()> {
        self.send(cmd::VPP_ON)?;
        self.expect(b'V', t!("Encender voltajes", "Voltages on"))
    }

    pub fn vpp_off(&mut self) -> Res<()> {
        self.send(cmd::VPP_OFF)?;
        self.expect(b'v', t!("Apagar voltajes", "Voltages off"))
    }

    pub fn vpp_cycle(&mut self) -> Res<()> {
        self.send(cmd::VPP_CYCLE)?;
        self.expect(b'V', t!("Reiniciar voltajes", "Cycle voltages"))
    }

    pub fn erase(&mut self) -> Res<()> {
        self.send(cmd::ERASE)?;
        let old = self.timeout;
        self.timeout = Duration::from_secs(10);
        let r = self.rd();
        self.timeout = old;
        match r? {
            b'Y' => Ok(()),
            other => Err(tf!("Borrar: respuesta inesperada {}", "Erase: unexpected reply {}", show_byte(other))),
        }
    }

    /// Comando 7: la cuenta de palabras debe ser múltiplo de 16 (bloques de 32 bytes).
    pub fn program_rom(&mut self, words: &[u16], progress: &mut dyn FnMut(usize, usize)) -> Res<()> {
        let count = words.len();
        self.send(cmd::PROGRAM_ROM)?;
        self.link.write_all(&[(count >> 8) as u8, count as u8])?;
        self.expect(b'Y', t!("Programar ROM", "Write ROM"))?;
        let mut data = Vec::with_capacity(count * 2);
        for w in words {
            data.push((w >> 8) as u8);
            data.push((w & 0xFF) as u8);
        }
        let mut sent = 0;
        for chunk in data.chunks(32) {
            self.link.write_all(chunk)?;
            sent += chunk.len() / 2;
            // El firmware contesta 'Y' a cada bloque; si una palabra no se grabó, contesta 'N' + dirección + valor leído
            // en lugar de la 'Y'. Hay que leer esos 4 bytes: si no, quedan en la línea y desordenan lo que sigue.
            match self.rd().map_err(|e| format!("{}: {e}", t!("Programar ROM (bloque)", "Write ROM (block)")))? {
                b'Y' => {}
                b'N' => return Err(self.rom_failure()),
                other => {
                    return Err(tf!(
                        "{what}: se esperaba 'Y' y llegó {}",
                        "{what}: expected 'Y' and got {}",
                        show_byte(other),
                        what = t!("Programar ROM (bloque)", "Write ROM (block)")
                    ))
                }
            }
            progress(sent, count);
        }
        match self.rd()? {
            b'P' => Ok(()),
            b'N' => Err(self.rom_failure()),
            other => Err(tf!("Programar ROM: respuesta inesperada {}", "Write ROM: unexpected reply {}", show_byte(other))),
        }
    }

    /// Tras una 'N' de la grabación de ROM: dirección de la palabra que falló y lo que se leyó del chip.
    fn rom_failure(&mut self) -> String {
        let r = self.rd_n(4).unwrap_or_default();
        if r.len() == 4 {
            let addr = ((r[0] as u16) << 8) | r[1] as u16;
            let got = ((r[2] as u16) << 8) | r[3] as u16;
            tf!(
                "Programar ROM falló en la dirección {addr:04X} (se leyó {got:04X}); el chip queda borrado",
                "Writing ROM failed at address {addr:04X} (read {got:04X}); the chip is left erased",
                addr = addr,
                got = got
            )
        } else {
            t!("Programar ROM falló; el chip queda borrado", "Writing ROM failed; the chip is left erased").into()
        }
    }

    /// Comando 8: pares de bytes con 'Y', más un par extra al final → 'P'.
    pub fn program_eeprom(&mut self, data: &[u8], progress: &mut dyn FnMut(usize, usize)) -> Res<()> {
        let mut data = data.to_vec();
        if data.len() % 2 == 1 {
            data.push(0xFF);
        }
        let count = data.len();
        self.send(cmd::PROGRAM_EEPROM)?;
        self.link.write_all(&[(count >> 8) as u8, count as u8])?;
        self.expect(b'Y', t!("Programar EEPROM", "Write EEPROM"))?;
        for (i, pair) in data.chunks(2).enumerate() {
            self.link.write_all(pair)?;
            self.expect(b'Y', t!("Programar EEPROM (byte)", "Write EEPROM (byte)"))?;
            progress((i + 1) * 2, count);
        }
        self.link.write_all(&[0, 0])?;
        self.expect(b'P', t!("Programar EEPROM (final)", "Write EEPROM (end)"))
    }

    /// Comando 9 (o 17 en 18F): 24 bytes = "00" + 8 de ID + 7 palabras de fusibles.
    pub fn program_id_fuses(&mut self, chip: &Chip, id: &[u8], fuses: &[u16]) -> Res<()> {
        let body = id_fuse_bytes(chip, id, fuses);
        let c = if chip.family() == CoreFamily::Bit16 { cmd::PROGRAM_18F_FUSES } else { cmd::PROGRAM_ID_FUSES };
        self.send(c)?;
        self.link.write_all(&body)?;
        match self.rd()? {
            b'Y' => Ok(()),
            other => Err(tf!("Programar fusibles falló (respuesta {})", "Writing fuses failed (reply {})", show_byte(other))),
        }
    }

    /// Comando 10: calibración y fusible → 'Y', 'C' (falla calibración) o 'F' (falla fusible).
    pub fn program_cal(&mut self, cal: u16, fuse: u16) -> Res<()> {
        self.send(cmd::PROGRAM_CAL)?;
        self.link.write_all(&[(cal >> 8) as u8, cal as u8, (fuse >> 8) as u8, fuse as u8])?;
        match self.rd()? {
            b'Y' => Ok(()),
            b'C' => Err(t!("No se pudo programar la calibración", "Could not write the calibration").into()),
            b'F' => Err(t!("No se pudo programar el fusible", "Could not write the fuse").into()),
            other => Err(tf!("Calibración: respuesta inesperada {}", "Calibration: unexpected reply {}", show_byte(other))),
        }
    }

    /// Comando 11: dos bytes por palabra (alto primero) hasta el tamaño de ROM.
    pub fn read_rom(&mut self, words: usize, progress: &mut dyn FnMut(usize, usize)) -> Res<Vec<u16>> {
        self.send(cmd::READ_ROM)?;
        let mut out = Vec::with_capacity(words);
        for i in 0..words {
            let hi = self.rd().map_err(|e| tf!("Leer ROM: {e}", "Read ROM: {e}", e = e))?;
            let lo = self.rd().map_err(|e| tf!("Leer ROM: {e}", "Read ROM: {e}", e = e))?;
            out.push(((hi as u16) << 8) | lo as u16);
            if i % 64 == 63 || i + 1 == words {
                progress(i + 1, words);
            }
        }
        Ok(out)
    }

    pub fn read_eeprom(&mut self, size: usize, progress: &mut dyn FnMut(usize, usize)) -> Res<Vec<u8>> {
        self.send(cmd::READ_EEPROM)?;
        let mut out = Vec::with_capacity(size);
        for i in 0..size {
            out.push(self.rd().map_err(|e| tf!("Leer EEPROM: {e}", "Read EEPROM: {e}", e = e))?);
            if i % 32 == 31 || i + 1 == size {
                progress(i + 1, size);
            }
        }
        Ok(out)
    }

    /// Comando 13: 'C' + ID del chip (LE) + 8 bytes de ID + 7 fusibles (LE) + calibración (LE).
    pub fn read_config(&mut self) -> Res<ChipConfig> {
        self.send(cmd::READ_CONFIG)?;
        self.expect(b'C', t!("Leer configuración", "Read configuration"))?;
        let b = self.rd_n(26)?;
        let le = |i: usize| (b[i] as u16) | ((b[i + 1] as u16) << 8);
        let mut c = ChipConfig { chip_id: le(0), cal: le(24), ..Default::default() };
        c.id.copy_from_slice(&b[2..10]);
        for (k, fuse) in c.fuses.iter_mut().enumerate() {
            *fuse = le(10 + 2 * k);
        }
        Ok(c)
    }

    /// Comando 15: 'B' mientras avanza; 'Y' en blanco, 'N' o 'C' si no.
    pub fn rom_blank(&mut self, chip: &Chip) -> Res<Result<(), char>> {
        let hi = (chip.family().word_mask() >> 8) as u8;
        self.send(cmd::ROM_BLANK)?;
        self.link.write_all(&[hi])?;
        loop {
            match self.rd()? {
                b'B' => continue,
                b'Y' => return Ok(Ok(())),
                b'N' => return Ok(Err('N')),
                b'C' => return Ok(Err('C')),
                other => return Err(tf!("Blank ROM: respuesta inesperada {}", "Blank ROM: unexpected reply {}", show_byte(other))),
            }
        }
    }

    pub fn eeprom_blank(&mut self) -> Res<bool> {
        self.send(cmd::EEPROM_BLANK)?;
        match self.rd()? {
            b'Y' => Ok(true),
            b'N' => Ok(false),
            other => Err(tf!("Blank EEPROM: respuesta inesperada {}", "Blank EEPROM: unexpected reply {}", show_byte(other))),
        }
    }

    pub fn version(&mut self) -> Res<u8> {
        self.send(cmd::VERSION)?;
        self.rd()
    }

    pub fn protocol(&mut self) -> Res<String> {
        self.send(cmd::PROTOCOL)?;
        let b = self.rd_n(4)?;
        Ok(String::from_utf8_lossy(&b).to_string())
    }
}

pub fn show_byte(b: u8) -> String {
    if b.is_ascii_graphic() {
        format!("'{}' (0x{b:02X})", b as char)
    } else {
        format!("0x{b:02X}")
    }
}

/// Los once bytes del comando 3 (variables en 0x20..0x2A del firmware).
pub fn init_bytes(chip: &Chip) -> [u8; 11] {
    let (power, fast) = chip.power_code();
    let mut flags = 0u8;
    if chip.cal_word {
        flags |= 1;
    }
    if chip.band_gap {
        flags |= 2;
    }
    // Como MicroBrn (0x478D9B): bit 2 con el núcleo 1 (BIT16_A).
    if chip.core_type_code() == 1 {
        flags |= 4;
    }
    if fast {
        flags |= 8;
    }
    // bit 4: escribir la 2ª palabra de configuración (solo lo mira la rutina 0x306 de bit14_C). MicroBrn lo pone
    // solo para 16F737/747/767 (y repite «16F767» donde iría 16F777): son los BIT14_C con FUSE2 de chipdata.cid.
    if chip.core_type_code() == 7 && chip.lists.iter().any(|l| l.fuse == 1) {
        flags |= 0x10;
    }
    let rom = chip.rom_size.min(0xFFFF) as u16;
    let ee = chip.eeprom_size.min(0xFFFF) as u16;
    [
        (rom >> 8) as u8,
        rom as u8,
        (ee >> 8) as u8,
        ee as u8,
        chip.core_type_code(),
        flags,
        chip.program_delay,
        power,
        chip.erase_mode,
        chip.program_tries.max(1),
        chip.panel_sizing,
    ]
}

pub fn id_fuse_bytes(chip: &Chip, id: &[u8], fuses: &[u16]) -> [u8; 24] {
    let mut body = [0xFFu8; 24];
    body[0] = b'0';
    body[1] = b'0';
    let n = if chip.family() == CoreFamily::Bit16 { 8 } else { 4 };
    for i in 0..n {
        body[2 + i] = *id.get(i).unwrap_or(&0xFF);
    }
    for k in 0..7 {
        let f = *fuses.get(k).unwrap_or(&0xFFFF);
        body[10 + 2 * k] = (f & 0xFF) as u8;
        body[11 + 2 * k] = (f >> 8) as u8;
    }
    body
}
