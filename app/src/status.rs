//! Indicadores de estado: si el adaptador del K150 está conectado, qué driver de
//! Windows lo maneja (con su versión) y cuándo se cargó y grabó el último firmware.
//! La detección es pasiva (solo enumera USB y puertos); "listo" lo confirma un ping.

use crate::settings::Settings;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Presence {
    /// El adaptador (puerto COM elegido, PL2303 por USB o simulador) está conectado.
    pub present: bool,
    /// Qué se encontró: "COM3 · Prolific PL2303", "USB 067B:2303"...
    pub label: String,
    /// Driver de Windows y versión: "Ser2pl (ser2pl64.sys 3.3.11.152)".
    pub driver: String,
    /// Aviso sobre el driver (por ejemplo, que falta WinUSB).
    pub driver_note: String,
    /// Adaptador USB-serie encontrado (VID, PID, servicio de Windows), aunque no tenga puerto
    /// COM (por ejemplo, si ya usa WinUSB). Sirve para elegir y cambiar su driver.
    pub adapter: Option<(u16, u16, String)>,
}

/// Fabricantes de chips USB-serie que suelen llevar el K150 y sus clones.
const SERIAL_VIDS: [u16; 4] = [0x067B, 0x1A86, 0x0403, 0x10C4];

/// Lo que el hilo de detección necesita saber de los ajustes.
#[derive(Clone, Debug, PartialEq)]
pub struct ProbeConfig {
    pub port: String,
    pub simulate: bool,
    pub usb_direct: bool,
    pub pk3: bool,
}

impl ProbeConfig {
    pub fn from(s: &Settings) -> Self {
        ProbeConfig { port: s.port.clone(), simulate: s.simulate, usb_direct: s.usb_direct, pk3: s.pk3() }
    }
}

/// Recuerda la versión de cada driver para no leer el archivo en cada vuelta.
#[derive(Default)]
pub struct Prober {
    versions: HashMap<String, String>,
}

impl Prober {
    pub fn probe(&mut self, cfg: &ProbeConfig) -> Presence {
        let mut p = self.probe_inner(cfg);
        if !cfg.simulate && !cfg.pk3 {
            p.adapter = find_adapter(cfg);
        }
        p
    }

    fn probe_inner(&mut self, cfg: &ProbeConfig) -> Presence {
        if cfg.simulate {
            return Presence {
                present: true,
                label: t!("programador simulado", "simulated programmer").into(),
                driver: t!("ninguno (simulador interno)", "none (built-in simulator)").into(),
                driver_note: String::new(),
                adapter: None,
            };
        }
        let usb = list_usb();
        if cfg.pk3 {
            let present = usb.iter().any(|d| d.vid == crate::pk3::VID && d.pid == crate::pk3::PID);
            return Presence {
                present,
                label: if present { "PICkit 3".into() } else { t!("no hay ningún PICkit 3 conectado", "no PICkit 3 is connected").into() },
                driver: if present { t!("HID del sistema", "system HID").into() } else { "—".into() },
                driver_note: String::new(),
                adapter: None,
            };
        }
        if cfg.usb_direct {
            let found = usb.iter().find(|d| d.vid == crate::pl2303::VID && crate::pl2303::PIDS.contains(&d.pid));
            return match found {
                Some(d) => {
                    let winusb = d.driver.eq_ignore_ascii_case("winusb");
                    Presence {
                        present: true,
                        label: format!("USB {:04X}:{:04X} {}", d.vid, d.pid, d.product),
                        driver: if winusb {
                            t!("WinUSB + driver propio de PicBrnCraft", "WinUSB + PicBrnCraft built-in driver").into()
                        } else {
                            self.describe(&d.driver)
                        },
                        driver_note: if winusb {
                            String::new()
                        } else {
                            t!(
                                "Windows usa el driver del fabricante: use \"Usar puerto COM\" o instale WinUSB",
                                "Windows uses the vendor driver: use \"Use COM port\" or install WinUSB"
                            )
                            .into()
                        },
                        adapter: None,
                    }
                }
                None => Presence {
                    present: false,
                    label: t!("no hay ningún PL2303 conectado", "no PL2303 is connected").into(),
                    driver: "—".into(),
                    driver_note: String::new(),
                    adapter: None,
                },
            };
        }
        let ports = serialport::available_ports().unwrap_or_default();
        let Some(p) = ports.iter().find(|p| p.port_name.eq_ignore_ascii_case(&cfg.port)) else {
            return Presence {
                present: false,
                label: tf!("{} no está conectado", "{} is not connected", cfg.port),
                driver: "—".into(),
                driver_note: String::new(),
                adapter: None,
            };
        };
        match &p.port_type {
            serialport::SerialPortType::UsbPort(u) => {
                let (chip, _) = crate::protocol::usb_chip(u.vid, u.pid);
                let same: Vec<&UsbDev> = usb.iter().filter(|d| d.vid == u.vid && d.pid == u.pid).collect();
                // Por número de serie si coincide; si no (el PL2303 no tiene), el primero igual.
                let dev = same
                    .iter()
                    .find(|d| !d.serial.is_empty() && u.serial_number.as_deref() == Some(d.serial.as_str()))
                    .or_else(|| same.first())
                    .copied();
                let driver = match dev {
                    Some(d) if !d.driver.is_empty() => self.describe(&d.driver),
                    _ => t!("desconocido", "unknown").into(),
                };
                Presence { present: true, label: format!("{} · {chip}", p.port_name), driver, driver_note: String::new(), adapter: None }
            }
            serialport::SerialPortType::PciPort => Presence {
                present: true,
                label: tf!("{} · puerto serie de la placa base", "{} · motherboard serial port", p.port_name),
                driver: self.describe("Serial"),
                driver_note: String::new(),
                adapter: None,
            },
            _ => Presence {
                present: true,
                label: tf!("{} · no USB (Bluetooth o virtual)", "{} · not USB (Bluetooth or virtual)", p.port_name),
                driver: "—".into(),
                driver_note: t!("este puerto probablemente no es el programador", "this port is probably not the programmer").into(),
                adapter: None,
            },
        }
    }

    /// "Ser2pl" → "Ser2pl (ser2pl64.sys 3.3.11.152)".
    fn describe(&mut self, service: &str) -> String {
        if service.is_empty() {
            return t!("desconocido", "unknown").into();
        }
        let key = service.to_ascii_lowercase();
        if let Some(v) = self.versions.get(&key) {
            return v.clone();
        }
        let text = match driver_file(service) {
            Some(path) => {
                let file = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                match std::fs::read(&path).ok().and_then(|b| file_version(&b)) {
                    Some(v) => format!("{service} ({file} {v})"),
                    None => format!("{service} ({file})"),
                }
            }
            None => service.to_string(),
        };
        self.versions.insert(key, text.clone());
        text
    }
}

/// El adaptador del puerto elegido; si no está (por ejemplo, porque ya usa WinUSB y no tiene
/// puerto COM), el primer chip USB-serie conocido conectado, prefiriendo el PL2303.
fn find_adapter(cfg: &ProbeConfig) -> Option<(u16, u16, String)> {
    let usb = list_usb();
    let port_id = serialport::available_ports().ok().and_then(|ports| {
        ports.into_iter().find(|p| p.port_name.eq_ignore_ascii_case(&cfg.port)).and_then(|p| match p.port_type {
            serialport::SerialPortType::UsbPort(u) => Some((u.vid, u.pid)),
            _ => None,
        })
    });
    let pick = |d: &UsbDev| Some((d.vid, d.pid, d.driver.clone()));
    if let Some((vid, pid)) = port_id {
        if let Some(d) = usb.iter().find(|d| d.vid == vid && d.pid == pid) {
            return pick(d);
        }
    }
    usb.iter()
        .find(|d| d.vid == crate::pl2303::VID && crate::pl2303::PIDS.contains(&d.pid))
        .or_else(|| usb.iter().find(|d| SERIAL_VIDS.contains(&d.vid)))
        .and_then(pick)
}

struct UsbDev {
    vid: u16,
    pid: u16,
    serial: String,
    product: String,
    driver: String,
}

fn list_usb() -> Vec<UsbDev> {
    let Ok(devs) = nusb::list_devices() else { return vec![] };
    devs.map(|d| UsbDev {
        vid: d.vendor_id(),
        pid: d.product_id(),
        serial: d.serial_number().unwrap_or("").to_string(),
        product: d.product_string().unwrap_or("").to_string(),
        driver: driver_name(&d),
    })
    .collect()
}

#[cfg(windows)]
fn driver_name(d: &nusb::DeviceInfo) -> String {
    d.driver().unwrap_or("").to_string()
}

#[cfg(not(windows))]
fn driver_name(_d: &nusb::DeviceInfo) -> String {
    String::new()
}

/// Archivo .sys del servicio, según el registro (Services\<nombre>\ImagePath).
#[cfg(windows)]
fn driver_file(service: &str) -> Option<PathBuf> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let key = winreg::RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!("SYSTEM\\CurrentControlSet\\Services\\{service}")).ok()?;
    let image: String = key.get_value("ImagePath").ok()?;
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let lower = image.to_ascii_lowercase();
    let path = if let Some(rest) = lower.strip_prefix("\\systemroot\\") {
        format!("{root}\\{}", &image[image.len() - rest.len()..])
    } else if let Some(rest) = image.strip_prefix("\\??\\") {
        rest.to_string()
    } else if lower.starts_with("system32\\") {
        format!("{root}\\{image}")
    } else {
        image
    };
    Some(PathBuf::from(path))
}

#[cfg(not(windows))]
fn driver_file(_service: &str) -> Option<PathBuf> {
    None
}

/// Lee "FileVersion" del recurso de versión (texto UTF-16 del archivo).
fn file_version(bytes: &[u8]) -> Option<String> {
    let key: Vec<u8> = "FileVersion\0".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    let pos = bytes.windows(key.len()).position(|w| w == key.as_slice())?;
    let mut i = pos + key.len();
    // Saltar el relleno hasta el valor.
    while i + 1 < bytes.len() && bytes[i] == 0 && bytes[i + 1] == 0 {
        i += 2;
    }
    let mut units = vec![];
    while i + 1 < bytes.len() {
        let u = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        if u == 0 || units.len() > 40 {
            break;
        }
        units.push(u);
        i += 2;
    }
    let s = String::from_utf16_lossy(&units);
    let s = s.split_whitespace().next().unwrap_or("").to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

pub fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Fecha y hora local: "26/11/2026 10:35:12".
pub fn fmt_time(secs: i64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_opt(secs, 0) {
        chrono::LocalResult::Single(t) => t.format("%d/%m/%Y %H:%M:%S").to_string(),
        _ => "—".into(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_file_version() {
        let mut b = vec![1u8, 2, 3];
        for s in ["FileVersion\0", "\0", "3.3.11.152 built by: x\0"] {
            b.extend(s.encode_utf16().flat_map(|c| c.to_le_bytes()));
        }
        assert_eq!(super::file_version(&b).as_deref(), Some("3.3.11.152"));
    }
}
