//! PICkit 3 en modo MPLAB, por HID y sin MPLAB. Protocolo deducido de capturas del tráfico de un 16F887 y un 16F1829.
//! Leer vale para los PIC16F que se programan como el 16F887; borrar y programar, para esos dos; el 18F4550 solo se programa. Voltajes, tiempos y memorias
//! de cada chip salen de `pk3_device`.
//!
//! Cada mensaje: 2 bytes de orden y sus datos. En informes de 64 bytes; el primero lleva 60 de datos y en los
//! últimos 4 la longitud total. No cambia el firmware del PICkit 3: exige que ya tenga el de la familia del chip.

use crate::chipdb::Chip;
use crate::hexfile::Image;
use crate::ops::{Op, Outcome, ProgramOptions, Reporter};
use crate::pk3_device::{self, Device};
use crate::pk3_firmware;
use crate::protocol::Res;

pub const VID: u16 = 0x04D8;
pub const PID: u16 = 0x900A;
/// Familias de firmware en la respuesta de versiones (`PK3AP_07_…` = Midrange, `09` = Enhanced Midrange).
const MIDRANGE: u8 = 0x07;
const ENHANCED: u8 = 0x09;
const PIC18: u8 = 0x05;
/// Chips cuya grabación se ha comprobado.
const TESTED: [&str; 4] = ["16F887", "16F1829", "18F4550", "18F45K22"];

/// Borrar o programar este chip necesita que la persona lo acepte.
pub fn untested(chip: &str) -> bool {
    !TESTED.contains(&chip)
}
/// Palabras de programa por bloque de lectura.
const BLOCK: u32 = 0x300;

/// El chip y cómo alimentarlo y entrar en programación.
pub struct Target {
    device: Device,
    algorithm: [u16; 3],
    /// Firmware que tiene que tener cargado el PICkit 3.
    family: u8,
    /// El PICkit 3 alimenta el circuito (y entra con VDD primero); si no, VPP primero, como en las capturas.
    power: bool,
    /// VDD de la orden `63`, en octavos de voltio.
    vdd: u8,
}

impl Target {
    /// Comprueba que el voltaje pedido lo admitan el chip y el PICkit 3.
    fn new(device: Device, algorithm: [u16; 3], power: bool, volts: Option<f32>) -> Res<Target> {
        if !power && volts.is_some() {
            return Err(t!("--pk3-volts necesita --pk3-power", "--pk3-volts needs --pk3-power").into());
        }
        if !power && !device.vpp_first {
            return Err(t!(
                "Este chip no admite VPP primero: aliméntelo desde el PICkit 3 (--pk3-power)",
                "This chip has no VPP-first entry: power it from the PICkit 3 (--pk3-power)"
            )
            .into());
        }
        let vdd = if power { volts.unwrap_or(device.vdd_nominal) } else { device.vdd_max };
        let max = if power { device.vdd_max.min(5.0) } else { device.vdd_max };
        if vdd < device.vdd_min || vdd > max {
            return Err(tf!(
                "{vdd} V no sirve para este chip: admite de {} a {} V",
                "{vdd} V is not valid for this chip: it takes {} to {} V",
                device.vdd_min,
                max,
                vdd = vdd
            ));
        }
        Ok(Target { device, algorithm, family: MIDRANGE, power, vdd: (vdd * 8.0).round() as u8 })
    }
}

const ZONE_ROM: u16 = 1;
const ZONE_EEPROM: u16 = 2;
const ZONE_ID: u16 = 3;
const ZONE_CONFIG: u16 = 4;

/// Informes HID de 64 bytes; aparte para poder probar sin hardware.
pub trait Reports {
    fn write(&mut self, report: &[u8; 64]) -> Res<()>;
    fn read(&mut self) -> Res<[u8; 64]>;
    /// Desde aquí, escribir espera lo que haga falta.
    fn wait_on_write(&mut self) -> Res<()> {
        Ok(())
    }
    /// Vuelve a abrir el dispositivo.
    fn reopen(&mut self) -> Res<()> {
        Ok(())
    }
}

struct Usb {
    hid: hidapi::HidDevice,
    /// El mismo dispositivo abierto como archivo: su escritura no se rinde. hidapi abandona en Windows al cabo de 1 s,
    /// y mientras borra su firmware el PICkit 3 tarda más en aceptar datos.
    patient: Option<std::fs::File>,
}

impl Reports for Usb {
    /// Al terminar de cargar el firmware el PICkit 3 se reinicia en el USB: la conexión anterior ya no sirve.
    fn reopen(&mut self) -> Res<()> {
        let mut tries = 20;
        loop {
            match open() {
                Ok(fresh) => {
                    *self = fresh;
                    return Ok(());
                }
                Err(e) if tries == 0 => return Err(e),
                Err(_) => tries -= 1,
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }

    fn write(&mut self, report: &[u8; 64]) -> Res<()> {
        let mut with_id = [0u8; 65];
        with_id[1..].copy_from_slice(report);
        let fail = |e: String| tf!("Error al escribir al PICkit 3: {e}", "Error writing to the PICkit 3: {e}", e = e);
        match &mut self.patient {
            Some(file) => std::io::Write::write_all(file, &with_id).map_err(|e| fail(e.to_string())),
            None => self.hid.write(&with_id).map(drop).map_err(|e| fail(e.to_string())),
        }
    }

    fn read(&mut self) -> Res<[u8; 64]> {
        let mut report = [0u8; 64];
        match self.hid.read_timeout(&mut report, 10_000) {
            Ok(0) => Err(t!("El PICkit 3 no responde", "The PICkit 3 is not responding").into()),
            Ok(_) => Ok(report),
            Err(e) => Err(tf!("Error al leer del PICkit 3: {e}", "Error reading from the PICkit 3: {e}", e = e)),
        }
    }

    fn wait_on_write(&mut self) -> Res<()> {
        let fail = |e: String| {
            tf!("No se pudo abrir el PICkit 3 para cargar el firmware: {e}", "Could not open the PICkit 3 to load the firmware: {e}", e = e)
        };
        let info = self.hid.get_device_info().map_err(|e| fail(e.to_string()))?;
        let path = info.path().to_str().map_err(|e| fail(e.to_string()))?;
        self.patient = Some(std::fs::OpenOptions::new().read(true).write(true).open(path).map_err(|e| fail(e.to_string()))?);
        Ok(())
    }
}

/// Con `PICBRNCRAFT_PK3_LOG=archivo`, anota cada mensaje y cuándo pasó.
fn trace(direction: &str, data: &[u8]) {
    use std::io::Write;
    let Ok(path) = std::env::var("PICBRNCRAFT_PK3_LOG") else { return };
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let hex: String = data.iter().take(40).map(|b| format!("{b:02x} ")).collect();
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{ms} {direction} {} {hex}", data.len());
    }
}

fn open() -> Res<Usb> {
    let api = hidapi::HidApi::new().map_err(|e| e.to_string())?;
    let device = api.open(VID, PID).map_err(|e| {
        tf!(
            "No se pudo abrir el PICkit 3 (¿conectado? ¿lo está usando MPLAB?): {e}",
            "Could not open the PICkit 3 (plugged in? in use by MPLAB?): {e}",
            e = e
        )
    })?;
    Ok(Usb { hid: device, patient: None })
}

struct Pk3<R: Reports>(R);

impl<R: Reports> Pk3<R> {
    fn send(&mut self, data: &[u8]) -> Res<()> {
        trace(">", data);
        let mut report = [0u8; 64];
        let first = data.len().min(60);
        report[..first].copy_from_slice(&data[..first]);
        report[60..].copy_from_slice(&(data.len() as u32).to_le_bytes());
        self.0.write(&report)?;
        for chunk in data[first..].chunks(64) {
            let mut report = [0u8; 64];
            report[..chunk.len()].copy_from_slice(chunk);
            self.0.write(&report)?;
        }
        Ok(())
    }

    fn receive(&mut self) -> Res<Vec<u8>> {
        let reply = self.receive_quiet();
        match &reply {
            Ok(data) => trace("<", data),
            Err(e) => trace("!", e.as_bytes()),
        }
        reply
    }

    fn receive_quiet(&mut self) -> Res<Vec<u8>> {
        let report = self.0.read()?;
        let len = u32::from_le_bytes(report[60..].try_into().expect("4 bytes")) as usize;
        if len > 0x10000 {
            return Err(tf!("Respuesta del PICkit 3 no válida (largo {len})", "Invalid reply from the PICkit 3 (length {len})", len = len));
        }
        let mut data = report[..len.min(60)].to_vec();
        while data.len() < len {
            let report = self.0.read()?;
            data.extend_from_slice(&report[..(len - data.len()).min(64)]);
        }
        Ok(data)
    }

    /// Orden con una sola respuesta, que repite el código de la orden.
    fn ask(&mut self, data: &[u8]) -> Res<Vec<u8>> {
        self.send(data)?;
        let reply = self.receive()?;
        if reply.len() < 2 || reply[..2] != data[..2] {
            return Err(tf!("El PICkit 3 no respondió a la orden {:02X}", "The PICkit 3 did not answer command {:02X}", data[0]));
        }
        Ok(reply)
    }

    /// Orden que tarda: manda estados intermedios y termina con un mensaje que empieza en `00 00`.
    fn run(&mut self, data: &[u8]) -> Res<Vec<u8>> {
        self.send(data)?;
        for _ in 0..500 {
            let reply = self.receive()?;
            if reply.starts_with(&[0, 0]) {
                return Ok(reply);
            }
        }
        Err(tf!("La orden {:02X} del PICkit 3 no termina", "PICkit 3 command {:02X} does not finish", data[0]))
    }

    /// Reinicia la conversación y devuelve la respuesta de versiones. No enciende voltajes.
    fn hello(&mut self) -> Res<Vec<u8>> {
        self.send(&[0x2D, 0])?; // no responde
        self.ask(&[0x3F, 0])?;
        let versions = self.ask(&[0x41, 0])?;
        if versions.len() < 28 {
            return Err(t!("Respuesta de versiones incompleta", "Incomplete version reply").into());
        }
        Ok(versions)
    }

    /// Escribe en el PICkit 3 el firmware de `family`, como MPLAB: anuncio `23`, todo el firmware de una vez y,
    /// tras una pausa, `26`. `pause` es lo que tarda en volver.
    fn load_firmware(&mut self, loaded: u8, family: u8, image: &[u8], pause: std::time::Duration) -> Res<()> {
        // Sin firmware (familia 0, una carga interrumpida) solo está el cargador de arranque: va directo a `23`.
        if loaded != 0 {
            self.ask(&[0x49, 0])?;
            self.ask(&[0xA1, 0])?;
        }
        self.0.wait_on_write()?; // antes de nada: si falla, el PICkit 3 sigue intacto
        self.ask(&firmware_order())?;
        let mut message = image.to_vec();
        message.extend_from_slice(&0u16.wrapping_sub(word_sum(image)).to_le_bytes());
        self.run(&message)?;
        std::thread::sleep(pause);
        self.0.reopen()?;
        self.send(&[0x2D, 0])?;
        self.ask(&[0x3F, 0])?;
        self.run(&[0x26, 0])?;
        let versions = self.hello()?;
        if versions[10] != family {
            return Err(tf!(
                "El PICkit 3 no quedó con el firmware de familia {family:02}. Desconéctelo, vuelva a conectarlo y repita",
                "The PICkit 3 did not end up with the family {family:02} firmware. Unplug it, plug it back in and try again",
                family = family
            ));
        }
        Ok(())
    }

    /// Entrega al PICkit 3 los datos del chip.
    fn setup(&mut self, versions: &[u8], target: &Target) -> Res<()> {
        if versions[10] != target.family {
            let name = match target.family {
                ENHANCED => "Enhanced Midrange",
                PIC18 => "PIC18F",
                _ => "Midrange",
            };
            return Err(tf!(
                "El PICkit 3 tiene cargado el firmware de otra familia: hace falta el {name}",
                "The PICkit 3 has another family's firmware: the {name} one is needed",
                name = name
            ));
        }
        self.ask(&[0x49, 0])?;
        self.ask(&[0xA1, 0])?;
        // Repite la versión de la suite que el PICkit 3 ya tiene.
        self.ask(&[0x42, 0, 0, versions[25], versions[26], versions[27]])?;
        let block = target.device.block(target.algorithm, !target.power);
        let announced = (block.len() as u16 - 2).to_le_bytes();
        self.ask(&[0x40, 0, announced[0], announced[1]])?;
        self.run(&block)?;
        Ok(())
    }

    fn enter(&mut self, target: &Target) -> Res<()> {
        let script = if target.power { 0x17 } else { 0x14 };
        // El último número es el VDD en octavos de voltio (0x28 = 5,0 V).
        self.run(&[0x63, 0, 4, 0, script, 0, target.vdd, 0])?;
        Ok(())
    }

    fn leave(&mut self, target: &Target) -> Res<()> {
        let script = if target.power { 0x07 } else { 0x04 };
        self.run(&[0xA0, 0, 0, 0])?;
        self.run(&[0x63, 0, 4, 0, script, 0, target.vdd, 0])?;
        Ok(())
    }

    /// Lee `len` bytes de una zona, desde `start` hasta `end` (en unidades de la zona, ambas incluidas).
    fn read_zone(&mut self, zone: u16, start: u32, end: u32, len: u32) -> Res<Vec<u8>> {
        self.ask(&select(&[(zone, start, end)], 0))?;
        self.run(&[0x54, 0])?;
        let reply = self.ask(&block_order(0x61, zone, start, len))?;
        block_data(&reply, len as usize)
    }

    /// Escribe un tramo de una zona: se anuncia (`60`), se mandan los datos con su control y se graban (`51`).
    fn write_zone(&mut self, zone: u16, start: u32, end: u32, data: &[u8], flags: u32) -> Res<()> {
        self.ask(&block_order(0x60, zone, start, data.len() as u32))?;
        let mut message = data.to_vec();
        message.extend_from_slice(&0u16.wrapping_sub(word_sum(data)).to_le_bytes());
        self.run(&message)?;
        self.ask(&select(&[(zone, start, end)], flags))?;
        self.run(&[0x51, 0])?;
        Ok(())
    }

    /// Borra todo el chip. La calibración de fábrica no se escribe nunca.
    fn erase(&mut self, device: &Device) -> Res<()> {
        self.ask(&erase_order(device))?;
        self.run(&[0xA0, 0, 1, 0])?;
        self.run(&[0x53, 0])?;
        self.run(&[0xA0, 0, 0, 0])?;
        Ok(())
    }

    fn chip_id(&mut self) -> Res<u16> {
        self.run(&[0xA0, 0, 1, 0])?;
        let reply = self.run(&[0x70, 0])?;
        if reply.len() < 4 {
            return Err(t!("No se pudo leer el ID del chip", "Could not read the chip ID").into());
        }
        self.run(&[0xA0, 0, 0, 0])?;
        Ok(u16::from_le_bytes([reply[2], reply[3]]))
    }

    fn read_config(&mut self, device: &Device) -> Res<Vec<u16>> {
        let words = device.config_words() as u32;
        // En los 18F las zonas se cuentan en bytes, y la configuración tiene 16 bits útiles.
        let (end, mask) = if device.is_pic18() { (2 * words - 1, 0xFFFF) } else { (words - 1, 0x3FFF) };
        let data = self.read_zone(ZONE_CONFIG, 0, end, 2 * words)?;
        Ok(data.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]]) & mask).collect())
    }

    fn read_chip(&mut self, chip: &Chip, device: &Device, rep: &mut dyn Reporter) -> Res<Image> {
        let mut img = Image::blank(chip);
        let rom = device.rom_words;
        let blank = chip.family().word_mask();
        // Direcciones de zona por palabra de programa: en los 18F van en bytes.
        let scale = if device.is_pic18() { 2 } else { 1 };
        img.rom.resize(rom as usize, blank);
        for block in 0..rom.div_ceil(BLOCK) {
            let start = block * BLOCK;
            let end = (start + BLOCK).min(rom) - 1;
            rep.progress(0.2 + 0.7 * start as f32 / rom as f32, t!("Leyendo ROM", "Reading ROM"));
            let data = self.read_zone(ZONE_ROM, start * scale, (end + 1) * scale - 1, 2 * (end - start + 1))?;
            for (word, pair) in img.rom[start as usize..].iter_mut().zip(data.chunks_exact(2)) {
                *word = u16::from_le_bytes([pair[0], pair[1]]) & blank;
            }
        }
        if device.eeprom_bytes > 0 {
            rep.progress(0.92, t!("Leyendo EEPROM", "Reading EEPROM"));
            img.eeprom = self.read_zone(ZONE_EEPROM, 0, device.eeprom_bytes - 1, device.eeprom_bytes)?;
        }
        // ID de usuario: 4 palabras en los 16F; 8 bytes en los 18F.
        let id = self.read_zone(ZONE_ID, 0, if device.is_pic18() { 7 } else { 3 }, 8)?;
        let words: Vec<String> = if device.is_pic18() {
            img.id = id.clone();
            id.iter().map(|b| format!("{b:02X}")).collect()
        } else {
            img.id = id.chunks_exact(2).map(|pair| pair[0]).collect();
            // La imagen solo guarda el byte bajo de cada palabra: aquí se muestran enteras.
            id.chunks_exact(2).map(|pair| format!("{:04X}", u16::from_le_bytes([pair[0], pair[1]]) & 0x3FFF)).collect()
        };
        rep.log(&tf!("ID de usuario: {}", "User ID: {}", words.join(" ")));
        let config = self.read_config(device)?;
        // En los 16F1xxx las dos palabras son fusibles; en los 16F88x la segunda es la CONFIG2 informativa.
        if chip.enhanced() || device.is_pic18() {
            img.fuses = config;
        } else {
            img.fuses = vec![config[0]];
            img.config2 = config.get(1).copied();
        }
        Ok(img)
    }
}

/// Suma de las palabras de 16 bits (big-endian) que controla cada bloque de datos.
fn word_sum(data: &[u8]) -> u16 {
    data.chunks(2).fold(0, |a, w| a.wrapping_add(u16::from_be_bytes([w[0], *w.get(1).unwrap_or(&0)])))
}

/// Orden `60` (escribir) o `61` (leer) de `len` bytes de una zona desde `start`.
fn block_order(command: u8, zone: u16, start: u32, len: u32) -> Vec<u8> {
    let mut order = vec![command, 0];
    order.extend_from_slice(&zone.to_le_bytes());
    order.extend_from_slice(&start.to_le_bytes());
    order.extend_from_slice(&len.to_le_bytes());
    order
}

/// Orden `50`: qué zonas (y qué tramo de cada una) usa la orden siguiente. `flags` es lo que MPLAB pone al
/// escribir: 1 en el primer bloque de programa y 0x2000 en la configuración.
fn select(zones: &[(u16, u32, u32)], flags: u32) -> [u8; 76] {
    let mut order = [0u8; 76];
    order[..4].copy_from_slice(&[0x50, 0, 0x48, 0]);
    order[8..12].copy_from_slice(&flags.to_le_bytes());
    for &(zone, start, end) in zones {
        order[4] |= 1 << (zone - 1);
        let at = 12 + 8 * (zone as usize - 1);
        order[at..at + 4].copy_from_slice(&start.to_le_bytes());
        order[at + 4..at + 8].copy_from_slice(&end.to_le_bytes());
    }
    order
}

/// Orden `23`: dónde va el firmware y cuánto ocupa.
fn firmware_order() -> Vec<u8> {
    let mut order = vec![0x23, 0];
    order.extend_from_slice(&pk3_firmware::ADDRESS.to_le_bytes());
    order.extend_from_slice(&(pk3_firmware::LENGTH as u32).to_le_bytes());
    order
}

/// Zonas que borra `53`.
fn erase_order(device: &Device) -> [u8; 76] {
    let words = device.config_words() as u32;
    // En los 18F las zonas se cuentan en bytes.
    let (scale, id_end) = if device.is_pic18() { (2, 7) } else { (1, 3) };
    let mut zones = vec![(ZONE_ROM, 0, device.rom_words * scale - 1)];
    if device.eeprom_bytes > 0 {
        zones.push((ZONE_EEPROM, 0, device.eeprom_bytes - 1));
    }
    zones.push((ZONE_ID, 0, id_end));
    zones.push((ZONE_CONFIG, 0, words * scale - 1));
    let mut order = select(&zones, 0);
    order[48..52].copy_from_slice(&(device.test_words() * scale).saturating_sub(1).to_le_bytes()); // memoria de prueba, como MPLAB
    order
}

/// Datos de la respuesta `61 00 00 00 <datos> <suma>`.
fn block_data(reply: &[u8], len: usize) -> Res<Vec<u8>> {
    let bad = || t!("Bloque leído del PICkit 3 dañado", "Corrupt block read from the PICkit 3").to_string();
    if reply.len() != len + 6 || reply[2..4] != [0, 0] {
        return Err(bad());
    }
    let data = &reply[4..4 + len];
    if reply[4 + len..] != word_sum(data).to_le_bytes() {
        return Err(bad());
    }
    Ok(data.to_vec())
}

/// El chip está borrado: ni programa, ni EEPROM, ni configuración.
fn check_blank(chip: &Chip, device: &Device, got: &Image) -> Res<()> {
    let empty = chip.family().word_mask();
    // Un 18F borrado no tiene la configuración en unos: vale la del paquete de Microchip.
    let programmed_config = |(k, &fuse): (usize, &u16)| {
        if device.is_pic18() {
            fuse & device.config_mask(k) != device.config_default(k)
        } else {
            false
        }
    };
    // Un chip con calibración de fábrica (12F675) la tiene en la última palabra y en los bits BandGap aun recién borrado.
    let mut got = got.clone();
    let mut factory = 0;
    if chip.cal_word {
        got.rom.truncate(chip.rom_size as usize - 1);
        factory = 0x3000;
    }
    if got.used_rom_words(chip) > 0
        || got.used_eeprom_bytes() > 0
        || (!device.is_pic18() && got.fuses.iter().any(|&f| f | factory != empty))
        || got.fuses.iter().enumerate().any(programmed_config)
    {
        return Err(t!("El chip no está en blanco", "The chip is not blank").into());
    }
    Ok(())
}

fn check_match(chip: &Chip, want: &Image, got: &Image, rom: bool, eeprom: bool, fuses: bool, rep: &mut dyn Reporter) -> Res<()> {
    let errors = crate::ops::compare(chip, want, got, rom, eeprom, fuses);
    for error in &errors {
        rep.log(error);
    }
    match errors.first() {
        Some(first) => Err(tf!("La verificación falló: {}", "Verification failed: {}", first)),
        None => Ok(()),
    }
}

impl<R: Reports> Pk3<R> {
    /// Graba la imagen y la verifica sin salir del modo de programación, para que el programa no llegue a
    /// ejecutarse entre medias y cambie la EEPROM. La configuración va al final: su protección de código impediría
    /// releer el programa.
    fn program(&mut self, chip: &Chip, device: &Device, img: &Image, opts: &ProgramOptions, rep: &mut dyn Reporter) -> Res<()> {
        // En los 18F MPLAB no manda ninguna orden de borrado: borra la primera escritura de programa (marca 1).
        let pic18 = device.is_pic18();
        if opts.erase_first && !pic18 {
            rep.progress(0.2, t!("Borrando", "Erasing"));
            self.erase(device)?;
        }
        self.run(&[0xA0, 0, 1, 0])?;
        let row = u32::from(device.rows[0]).max(1);
        // En los 18F se escribe la memoria entera, como MPLAB; las zonas se cuentan en bytes.
        let used = match (opts.rom, pic18) {
            (false, _) => 0,
            (true, true) => device.rom_words,
            (true, false) => (img.used_rom_words(chip) as u32).next_multiple_of(row).min(device.rom_words),
        };
        let scale = if pic18 { 2 } else { 1 };
        for block in 0..used.div_ceil(BLOCK) {
            let start = block * BLOCK;
            let end = (start + BLOCK).min(used);
            rep.progress(0.25 + 0.3 * start as f32 / used as f32, t!("Programando ROM", "Writing ROM"));
            let blank = chip.family().word_mask();
            let data: Vec<u8> = (start..end).flat_map(|i| img.rom.get(i as usize).map_or(blank, |w| *w).to_le_bytes()).collect();
            self.write_zone(ZONE_ROM, start * scale, end * scale - 1, &data, u32::from(block == 0))?;
        }
        // La EEPROM va después del programa: entre órdenes el chip puede ejecutar lo ya grabado, y un programa a
        // medias puede escribir en cualquier parte de la EEPROM.
        let eeprom = opts.eeprom && img.used_eeprom_bytes() > 0;
        if eeprom {
            rep.progress(0.58, t!("Programando EEPROM", "Writing EEPROM"));
            self.write_zone(ZONE_EEPROM, 0, device.eeprom_bytes - 1, &img.eeprom, 0)?;
        }
        let id = img.id != Image::blank(chip).id;
        if id && pic18 {
            self.write_zone(ZONE_ID, 0, img.id.len() as u32 - 1, &img.id, 0)?;
        } else if id {
            rep.log(t!("Aviso: el ID no se graba con el PICkit 3", "Warning: the ID is not written with the PICkit 3"));
        }
        if opts.verify_after {
            rep.log(t!("Verificando", "Verifying"));
            let got = self.read_chip(chip, device, rep)?;
            check_match(
                chip,
                img,
                &got,
                opts.rom,
                eeprom || (!pic18 && opts.eeprom && opts.erase_first && chip.eeprom_size > 0),
                false,
                rep,
            )?;
            if id && pic18 && got.id != img.id {
                return Err(t!("La verificación falló: el ID no coincide", "Verification failed: the ID does not match").into());
            }
        }
        if opts.fuses {
            rep.progress(0.95, t!("Programando ID y fusibles", "Writing ID and fuses"));
            let words = if pic18 {
                img.fuses.clone()
            } else {
                let mut words = vec![img.fuses[0] & 0x3FFF];
                if device.config_words() > 1 {
                    words.push(if chip.enhanced() { img.fuses[1] & 0x3FFF } else { img.config2.unwrap_or(0x3FFF) });
                }
                words
            };
            let data: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            let end = if pic18 { data.len() } else { words.len() } as u32 - 1;
            self.write_zone(ZONE_CONFIG, 0, end, &data, 0x2000)?;
            if opts.verify_after {
                let read = self.read_config(device)?;
                let mut got = img.clone();
                got.fuses = read[..img.fuses.len().min(read.len())].to_vec();
                check_match(chip, img, &got, false, false, true, rep)?;
                if let (false, Some(want), Some(&have)) = (pic18, words.get(1), read.get(1)) {
                    let mask = device.config_mask(1);
                    if want & mask != have & mask {
                        return Err(tf!(
                            "La verificación falló: CONFIG2 es {have:04X} y se esperaba {:04X}",
                            "Verification failed: CONFIG2 is {have:04X}, expected {:04X}",
                            want,
                            have = have
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

fn session<R: Reports>(mut k: Pk3<R>, chip: &Chip, op: &Op, target: Option<Target>, rep: &mut dyn Reporter) -> Res<Outcome> {
    let mut out = Outcome { message: String::new(), image: None, firmware: None, chip_id: None };
    let versions = k.hello().map_err(|e| {
        tf!(
            "El PICkit 3 no respondió en modo MPLAB ({e}). Desconéctelo y vuelva a conectarlo; si usó «PICkit 3 Programmer» u otro programa, devuélvalo a modo MPLAB.",
            "The PICkit 3 did not answer in MPLAB mode ({e}). Unplug it and plug it back in; if you used 'PICkit 3 Programmer' or another program, put it back in MPLAB mode.",
            e = e
        )
    })?;
    let firmware = format!("{:02}.{:02}.{:02}", versions[11], versions[12], versions[13]);
    let family = versions[10];
    out.firmware = Some(format!("{family:02}/{firmware}"));
    rep.log(&tf!(
        "PICkit 3 en modo MPLAB: firmware de familia {family:02}, versión {firmware}",
        "PICkit 3 in MPLAB mode: family {family:02} firmware, version {firmware}",
        family = family,
        firmware = firmware
    ));
    if family == 0 {
        rep.log(t!(
            "El PICkit 3 está sin firmware de familia: elija el chip para cargárselo",
            "The PICkit 3 has no family firmware: pick the chip to load it"
        ));
    }
    let Some(target) = target else {
        out.message = t!("Conexión correcta con el PICkit 3", "PICkit 3 connection OK").into();
        return Ok(out);
    };
    k.setup(&versions, &target)?;
    // Como MPLAB: entrar, leer la configuración y salir antes de pedir el ID.
    let result = (|| {
        rep.progress(0.1, t!("Leyendo el ID", "Reading the ID"));
        k.enter(&target)?;
        k.run(&[0xA0, 0, 1, 0])?;
        k.read_config(&target.device)?;
        k.leave(&target)?;
        k.ask(&[0x20, 0])?;
        k.ask(&[0x3F, 0])?;
        let id = k.chip_id()?;
        k.ask(&[0x93, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0])?;
        if !chip.id_matches(id) {
            if id == 0 && target.device.is_pic18() {
                rep.log(t!(
                    "En un 18F ponga 100 nF entre cada par VDD–VSS y, si sigue sin responder en la base ZIF, use el cable ICSP",
                    "On an 18F put 100 nF across each VDD–VSS pair and, if it still does not answer in the ZIF base, use the ICSP cable"
                ));
            }
            return Err(tf!(
                "El chip no es un {}: su ID es {:04X} (0000 = no responde; revise el cableado y la alimentación)",
                "The chip is not a {}: its ID is {:04X} (0000 = no answer; check wiring and power)",
                chip.name,
                id
            ));
        }
        rep.log(&tf!("ID del dispositivo: {id:04X} (revisión {})", "Device ID: {id:04X} (revision {})", id & 0x1F, id = id));
        let device = &target.device;
        let mut image = None;
        match op {
            Op::Read => {
                k.run(&[0xA0, 0, 1, 0])?;
                image = Some(k.read_chip(chip, device, rep)?);
            }
            Op::Verify(want) => {
                k.run(&[0xA0, 0, 1, 0])?;
                let got = k.read_chip(chip, device, rep)?;
                check_match(chip, want, &got, true, chip.eeprom_size > 0, true, rep)?;
            }
            Op::Blank => {
                k.run(&[0xA0, 0, 1, 0])?;
                check_blank(chip, device, &k.read_chip(chip, device, rep)?)?;
            }
            Op::Erase { .. } => {
                rep.progress(0.2, t!("Borrando", "Erasing"));
                k.erase(device)?;
                // Se comprueba leyendo: el borrado no dice si funcionó.
                k.run(&[0xA0, 0, 1, 0])?;
                check_blank(chip, device, &k.read_chip(chip, device, rep)?)?;
            }
            Op::Program(img, opts) => k.program(chip, device, img, opts, rep)?,
            _ => {}
        }
        Ok((id, image))
    })();
    // Salir del modo de programación aunque algo haya fallado.
    if let Err(error) = k.leave(&target) {
        crate::diagnostics::event("WARN", "operation.cleanup", &format!("pk3 leave: {error}"));
    }
    let (id, image) = result?;
    out.chip_id = Some(id);
    out.message = match (op, &image) {
        (_, Some(img)) => {
            tf!("Lectura completa: {} palabras de ROM con datos", "Read complete: {} ROM words with data", img.used_rom_words(chip))
        }
        (Op::Program(_, o), _) if o.verify_after => t!("Chip programado y verificado", "Chip programmed and verified").into(),
        (Op::Program(..), _) => t!("Chip programado", "Chip programmed").into(),
        (Op::Verify(_), _) => {
            t!("Verificación correcta: el chip coincide con el archivo", "Verification OK: the chip matches the file").into()
        }
        (Op::Erase { .. }, _) => t!("Chip borrado", "Chip erased").into(),
        (Op::Blank, _) => t!("El chip está en blanco", "The chip is blank").into(),
        _ => tf!("ID del chip {:04X}: coincide con {}", "Chip ID {:04X}: matches {}", id, chip.name),
    };
    out.image = image;
    rep.progress(1.0, &out.message);
    Ok(out)
}

/// Lo que no se borra ni se programa, sin abrir el PICkit 3.
fn check_write(chip: &Chip, op: &Op, accept_untested: bool) -> Res<()> {
    if !matches!(op, Op::Program(..) | Op::Erase { .. }) {
        return Ok(());
    }
    if chip.cal_word || chip.band_gap {
        return Err(tf!(
            "El {} guarda calibración de fábrica y todavía no se conserva al borrar: con el PICkit 3 solo se lee",
            "The {} holds factory calibration that is not preserved yet: the PICkit 3 only reads it",
            chip.name
        ));
    }
    // En un 18F no hay orden de borrado aparte al programar: la primera escritura de programa borra.
    if let Op::Program(_, opts) = op {
        if chip.family() == crate::chipdb::CoreFamily::Bit16 && !(opts.erase_first && opts.rom) {
            return Err(t!(
                "En un 18F el PICkit 3 solo programa borrando antes y con la memoria de programa",
                "On an 18F the PICkit 3 only programs with erase first and program memory"
            )
            .into());
        }
    }
    if untested(&chip.name) && !accept_untested {
        return Err(tf!(
            "El {} está sin probar con el PICkit 3: hay que confirmarlo antes de borrarlo o programarlo",
            "The {} is untested with the PICkit 3: confirm before erasing or programming it",
            chip.name
        ));
    }
    Ok(())
}

pub fn run(chip: &Chip, op: &Op, power: bool, volts: Option<f32>, accept_untested: bool, rep: &mut dyn Reporter) -> Res<Outcome> {
    if matches!(op, Op::WriteCal(_) | Op::VoltageTest(_)) {
        return Err(tf!("«{}» todavía no está disponible con el PICkit 3", "'{}' is not available with the PICkit 3 yet", op.name()));
    }
    // El PICkit 3 no retiene el chip en reinicio entre órdenes: lo ya grabado se ejecuta mientras se graba el resto.
    if matches!(op, Op::Program(..)) {
        rep.log(t!(
            "Aviso: si el programa escribe en la EEPROM al arrancar, la grabación puede fallar (con MPLAB pasa igual)",
            "Warning: if the program writes the EEPROM at start-up, programming may fail (the same happens with MPLAB)"
        ));
    }
    // El chip y su voltaje se comprueban antes de abrir el PICkit 3.
    let target = if matches!(op, Op::Ping) {
        None
    } else {
        let algorithm = pk3_device::algorithm(&chip.name).ok_or_else(|| {
            tf!(
                "El {} no está entre los que PicBrnCraft maneja con el PICkit 3 (PIC16F y PIC18F; no los 18F J, Q ni los de línea base)",
                "The {} is not among those PicBrnCraft handles with the PICkit 3 (PIC16F and PIC18F; not the 18F J, Q or baseline parts)",
                chip.name
            )
        })?;
        check_write(chip, op, accept_untested)?;
        let device = pk3_device::load(&chip.name)?;
        if device.eeprom_bytes != chip.eeprom_size || device.rom_words != chip.rom_size {
            return Err(tf!(
                "Las memorias del {} no coinciden entre la lista de chips y el paquete de Microchip",
                "The {} memory sizes differ between the chip list and Microchip's pack",
                chip.name
            ));
        }
        if untested(&chip.name) {
            rep.log(&tf!("Aviso: el {} está sin probar con el PICkit 3", "Warning: the {} is untested with the PICkit 3", chip.name));
        }
        let mut target = Target::new(device, algorithm, power, volts)?;
        target.family = pk3_device::family(&chip.name).unwrap_or(MIDRANGE);
        rep.log(&tf!(
            "Se aplicará VDD {} V y VPP {} V, los del {}: el chip puesto tiene que ser ese",
            "VDD {} V and VPP {} V will be applied, those of the {}: the chip in place must be that one",
            f32::from(target.vdd) / 8.0,
            target.device.vpp[2],
            chip.name
        ));
        Some(target)
    };
    let mut k = Pk3(open()?);
    // «Probar conexión» no enciende voltajes, pero deja el PICkit 3 listo para el chip elegido.
    let wanted = target.as_ref().map(|t| t.family).or_else(|| pk3_device::family(&chip.name));
    if let Some(wanted) = wanted {
        let loaded = k.hello().map(|versions| versions[10]);
        // Sin respuesta aquí, `session` lo explica.
        if let Some(loaded) = loaded.ok().filter(|&family| family != wanted) {
            let image = pk3_firmware::load(wanted)?;
            rep.log(&tf!(
                "Cargando en el PICkit 3 el firmware de familia {family:02}: tarda unos 20 segundos y se reinicia solo; no lo desconecte",
                "Loading the family {family:02} firmware into the PICkit 3: takes about 20 seconds and it restarts by itself; do not unplug it",
                family = wanted
            ));
            rep.progress(0.05, t!("Cargando firmware del PICkit 3", "Loading PICkit 3 firmware"));
            rep.pk3_loading(true);
            let result = k.load_firmware(loaded, wanted, &image, std::time::Duration::from_secs(14));
            rep.pk3_loading(false);
            result?;
            rep.log(&tf!("PICkit 3 configurado para el {}", "PICkit 3 set up for the {}", chip.name));
        }
    }
    session(k, chip, op, target, rep)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct Fake {
        written: Vec<[u8; 64]>,
        replies: VecDeque<[u8; 64]>,
    }

    impl Reports for Fake {
        fn write(&mut self, report: &[u8; 64]) -> Res<()> {
            self.written.push(*report);
            Ok(())
        }
        fn read(&mut self) -> Res<[u8; 64]> {
            self.replies.pop_front().ok_or_else(|| "sin respuesta".into())
        }
    }

    #[test]
    fn long_messages_are_split_and_joined_like_mplab_does() {
        let data: Vec<u8> = (0..200u8).collect();
        let mut k = Pk3(Fake::default());
        k.send(&data).unwrap();
        assert_eq!(k.0.written.len(), 4);
        assert_eq!(k.0.written[0][..60], data[..60]);
        assert_eq!(k.0.written[0][60..], [200, 0, 0, 0]);
        assert_eq!(k.0.written[1][..], data[60..124]);
        k.0.replies = k.0.written.iter().copied().collect();
        assert_eq!(k.receive().unwrap(), data);
    }

    #[test]
    fn the_captured_version_reply_is_accepted() {
        // Respuesta a `41 00` tal como la dio el PICkit 3 (28 bytes, familia en el 10, suite en los tres últimos).
        let reply = [0x41, 0, 0x16, 0, 0, 0, 0, 1, 0x25, 3, 7, 1, 0x14, 0x35, 0xFF, 0xFF, 0xFF, 0xFF, 2, 0, 0, 0, 0, 0, 0, 1, 0x56, 9];
        let report = |data: &[u8]| {
            let mut r = [0u8; 64];
            r[..data.len()].copy_from_slice(data);
            r[60] = data.len() as u8;
            r
        };
        let mut k = Pk3(Fake::default());
        k.0.replies = [report(&[0x3F, 0]), report(&reply)].into();
        assert_eq!(k.hello().unwrap(), reply);
    }

    /// Respuestas tal como se capturaron del PICkit 3 (bloques de ID y configuración de un 16F887).
    #[test]
    fn captured_blocks_pass_the_check_and_a_changed_byte_does_not() {
        let config = [0x61, 0, 0, 0, 0xE4, 0x20, 0xFF, 0x3F, 0x5F, 0xE3];
        assert_eq!(block_data(&config, 4).unwrap(), [0xE4, 0x20, 0xFF, 0x3F]);
        let id = [0x61, 0, 0, 0, 0xFF, 0x3F, 0xFF, 0x3F, 0xFF, 0x3F, 0xFF, 0x3F, 0xFC, 0xFC];
        assert!(block_data(&id, 8).is_ok());
        let mut bad = config;
        bad[5] ^= 1;
        assert!(block_data(&bad, 4).is_err());
        // Al escribir va el complemento: `c4 23 ff 3f` salió seguido de `9e 3c`.
        assert_eq!(0u16.wrapping_sub(word_sum(&[0xC4, 0x23, 0xFF, 0x3F])).to_le_bytes(), [0x9E, 0x3C]);
    }

    /// Las órdenes `50` que MPLAB envió al borrar y al escribir el primer bloque de programa.
    #[test]
    fn factory_calibration_does_not_count_as_programmed() {
        let chips = crate::chipdb::builtin();
        let mut chip = chips.iter().find(|c| c.name == "16F887").unwrap().clone();
        let device = Device::default();
        let mut img = Image::blank(&chip);
        *img.rom.last_mut().unwrap() = 0x3444;
        img.fuses = vec![0x1FFF];
        assert!(check_blank(&chip, &device, &img).is_err());
        chip.cal_word = true;
        assert!(check_blank(&chip, &device, &img).is_ok());
        img.rom[0] = 0;
        assert!(check_blank(&chip, &device, &img).is_err());
    }

    #[test]
    fn untested_and_calibrated_chips_are_guarded_before_opening_the_pickit() {
        let mut chip = crate::chipdb::builtin().into_iter().find(|c| c.name == "16F887").unwrap();
        let erase = Op::Erase { check_id: true };
        assert!(check_write(&chip, &erase, false).is_ok());
        chip.name = "16F877A".into();
        assert!(check_write(&chip, &erase, false).is_err());
        assert!(check_write(&chip, &erase, true).is_ok());
        assert!(check_write(&chip, &Op::Read, false).is_ok());
        chip.cal_word = true;
        assert!(check_write(&chip, &erase, true).is_err());
        chip.cal_word = false;
        chip.core_type = "bit16_A".into();
        assert!(check_write(&chip, &erase, true).is_ok());
    }

    #[test]
    fn the_firmware_order_matches_the_capture() {
        assert_eq!(firmware_order(), [0x23, 0, 0x00, 0xF0, 0, 0, 0x00, 0x88, 0x02, 0x00]);
    }

    #[test]
    fn zone_selection_matches_the_capture() {
        let erase = select(&[(ZONE_ROM, 0, 0x1FFF), (ZONE_EEPROM, 0, 0xFF), (ZONE_ID, 0, 3), (ZONE_CONFIG, 0, 1)], 0);
        let set: Vec<(usize, u8)> = erase.iter().copied().enumerate().skip(4).filter(|b| b.1 != 0).collect();
        assert_eq!(set, [(4, 0x0F), (16, 0xFF), (17, 0x1F), (24, 0xFF), (32, 3), (40, 1)]);
        let first = select(&[(ZONE_ROM, 0, 0x2FF)], 1);
        assert_eq!(first[..20], [0x50, 0, 0x48, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0xFF, 2, 0, 0]);
    }
}
