//! Driver propio del Prolific PL2303 en modo usuario (sin el driver de Prolific).
//!
//! Windows necesita que el adaptador use el driver genérico WinUSB (incluido en
//! Windows, ver la guía en la app). Después esta app habla con el chip por USB:
//! comandos de fabricante para iniciarlo, la petición de clase CDC SET_LINE_CODING
//! (0x20) para 19200 8N1, SET_CONTROL_LINE_STATE (0x22) para DTR/RTS y los
//! endpoints bulk 0x02 (salida) y 0x83 (entrada).
//!
//! La secuencia de arranque y apertura copia el comportamiento del driver que sí
//! funciona con esta placa: ser2pl64.sys 3.3.11.152 (Prolific, 2010, instalador
//! v1.2.1.0), estudiado en sus funciones (direcciones entre paréntesis; ver
//! MECHANICS.md). No se copió código: solo las peticiones USB que envía.
//! Así no importa la revisión del chip (HXA/XA o clones).

use crate::protocol::{Link, Res};
use futures_lite::future;
use nusb::transfer::{Control, ControlType, Queue, Recipient, RequestBuffer};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const VID: u16 = 0x067B;
pub const PIDS: [u16; 2] = [0x2303, 0x2304];

const EP_OUT: u8 = 0x02;
const EP_IN: u8 = 0x83;
const TIMEOUT: Duration = Duration::from_millis(1000);

#[derive(Clone, Debug)]
pub struct UsbAdapter {
    pub vid: u16,
    pub pid: u16,
    pub product: String,
    pub serial: String,
    pub bcd_device: u16,
    /// Driver de Windows que tiene ahora (Ser2pl = Prolific, WinUSB = listo para la app).
    pub driver: String,
}

impl UsbAdapter {
    pub fn ready(&self) -> bool {
        self.driver.eq_ignore_ascii_case("winusb") || self.driver.is_empty()
    }
}

impl UsbAdapter {
    /// Revisión según bcdDevice (como el driver de Linux: 0x300 = HX/HXA, 0x400 = HXD, 0x500 = TA...).
    pub fn revision(&self) -> &'static str {
        match self.bcd_device {
            0x0100..=0x02FF => t!("H (muy antiguo)", "H (very old)"),
            0x0300 => t!("HX / HXA / XA o clon", "HX / HXA / XA or clone"),
            0x0400 => "HXD / EA / RA / SA",
            0x0500 => "TA",
            0x0605 => "TB",
            _ => "otra",
        }
    }
}

/// PL2303 conectados que esta app puede abrir (los que ya usan WinUSB).
pub fn list() -> Vec<UsbAdapter> {
    let Ok(devs) = nusb::list_devices() else { return vec![] };
    devs.filter(|d| d.vendor_id() == VID && PIDS.contains(&d.product_id()))
        .map(|d| UsbAdapter {
            vid: d.vendor_id(),
            pid: d.product_id(),
            product: d.product_string().unwrap_or("PL2303").to_string(),
            serial: d.serial_number().unwrap_or("").to_string(),
            bcd_device: d.device_version(),
            driver: driver_of(&d),
        })
        .collect()
}

/// Escribir un registro del chip: valor = número de registro, índice = dato (0x1BE10).
fn write_reg(iface: &nusb::Interface, reg: u16, data: u8) -> Res<()> {
    vendor_write(iface, reg, data as u16)
}

/// Leer un registro del chip: valor = registro | 0x80 (0x1BECC).
fn read_reg(iface: &nusb::Interface, reg: u16) -> Res<u8> {
    vendor_read(iface, reg | 0x80)
}

/// Leer un byte de la EEPROM del adaptador (0x1C694): escribir 0x0404 con la dirección,
/// esperar ~5 ms y consultar el estado 0x8484 (0x1C818), y leer el dato en 0x8383.
fn eeprom_read(iface: &nusb::Interface, addr: u16) -> Res<u8> {
    vendor_write(iface, 0x0404, addr)?;
    std::thread::sleep(Duration::from_millis(5));
    vendor_read(iface, 0x8484)?;
    vendor_read(iface, 0x8383)
}

#[cfg(windows)]
fn driver_of(d: &nusb::DeviceInfo) -> String {
    d.driver().unwrap_or("").to_string()
}

#[cfg(not(windows))]
fn driver_of(_d: &nusb::DeviceInfo) -> String {
    String::new()
}

pub struct Pl2303Link {
    iface: nusb::Interface,
    rx: Queue<RequestBuffer>,
    buf: VecDeque<u8>,
    dtr: bool,
}

fn vendor_read(iface: &nusb::Interface, value: u16) -> Res<u8> {
    let mut b = [0u8; 1];
    iface
        .control_in_blocking(
            Control { control_type: ControlType::Vendor, recipient: Recipient::Device, request: 0x01, value, index: 0 },
            &mut b,
            TIMEOUT,
        )
        .map_err(|e| {
            tf!("PL2303: lectura de fabricante {value:04X} falló: {e}", "PL2303: vendor read {value:04X} failed: {e}", value = value, e = e)
        })?;
    Ok(b[0])
}

fn vendor_write(iface: &nusb::Interface, value: u16, index: u16) -> Res<()> {
    iface
        .control_out_blocking(
            Control { control_type: ControlType::Vendor, recipient: Recipient::Device, request: 0x01, value, index },
            &[],
            TIMEOUT,
        )
        .map(|_| ())
        .map_err(|e| {
            tf!(
                "PL2303: escritura de fabricante {value:04X} falló: {e}",
                "PL2303: vendor write {value:04X} failed: {e}",
                value = value,
                e = e
            )
        })
}

impl Pl2303Link {
    pub fn open(baud: u32) -> Res<Pl2303Link> {
        let info = nusb::list_devices()
            .map_err(|e| tf!("No se pudo listar USB: {e}", "Could not list USB devices: {e}", e = e))?
            .find(|d| d.vendor_id() == VID && PIDS.contains(&d.product_id()))
            .ok_or(t!(
                "No se encontró ningún PL2303 con WinUSB. Conecte la placa y cambie su driver a WinUSB \
                 (Puerto serie › Guía del driver propio).",
                "No PL2303 with WinUSB found. Plug in the board and switch its driver to WinUSB \
                 (Serial port › Built-in driver guide)."
            ))?;
        let legacy = info.device_version() < 0x0300 && info.device_version() != 0;
        let device = info.open().map_err(|e| {
            tf!(
                "No se pudo abrir el PL2303 ({e}). ¿Sigue con el driver de Prolific? Debe usar WinUSB.",
                "Could not open the PL2303 ({e}). Is it still on the Prolific driver? It must use WinUSB.",
                e = e
            )
        })?;
        let iface = device.claim_interface(0).map_err(|e| {
            let d = driver_of(&info);
            if !d.is_empty() && !d.eq_ignore_ascii_case("winusb") {
                tf!(
                    "El PL2303 está conectado pero usa el driver \"{d}\" (Prolific). Cámbielo a WinUSB \
                     siguiendo la Guía del driver propio y vuelva a probar.",
                    "The PL2303 is connected but uses the \"{d}\" driver (Prolific). Switch it to WinUSB \
                     following the built-in driver guide and try again.",
                    d = d
                )
            } else {
                tf!("No se pudo usar la interfaz del PL2303: {e}", "Could not use the PL2303 interface: {e}", e = e)
            }
        })?;

        // ---- Arranque del dispositivo, como ser2pl64.sys 3.3.11.152 (función 0x29B78) ----
        // 1) ¿Tiene EEPROM con la firma 067B? (0x1BB28 › lectura de EEPROM 0x1C694:
        //    escribir 0x0404 con la dirección, consultar estado 0x8484, leer el dato en 0x8383).
        let signature = [eeprom_read(&iface, 0)?, eeprom_read(&iface, 1)?];
        let has_eeprom = signature == [0x7B, 0x06];
        // 2) Sin EEPROM: registros por defecto 0,1,2 = 01, 00, 44 (24 en chips antiguos) (0x1BCB0).
        if !has_eeprom {
            write_reg(&iface, 0, 0x01)?;
            write_reg(&iface, 1, 0x00)?;
            write_reg(&iface, 2, if legacy { 0x24 } else { 0x44 })?;
        }
        // 3) Leer los registros 0, 1 y 2 (lectura = registro | 0x80, función 0x1BECC).
        for r in 0..3 {
            read_reg(&iface, r)?;
        }

        // ---- Abrir el puerto, como la función 0x164C8 › 0x1A27C ----
        // 4) CLEAR_FEATURE(DEVICE_REMOTE_WAKEUP) (0x1C3E8).
        iface
            .control_out_blocking(
                Control { control_type: ControlType::Standard, recipient: Recipient::Device, request: 0x01, value: 1, index: 0 },
                &[],
                TIMEOUT,
            )
            .map_err(|e| tf!("PL2303: CLEAR_FEATURE falló: {e}", "PL2303: CLEAR_FEATURE failed: {e}", e = e))?;
        // 5) SET_LINE_CODING: velocidad (LE), 1 bit de parada, sin paridad, 8 bits (0x1AB0C).
        let b = baud.to_le_bytes();
        iface
            .control_out_blocking(
                Control { control_type: ControlType::Class, recipient: Recipient::Interface, request: 0x20, value: 0, index: 0 },
                &[b[0], b[1], b[2], b[3], 0, 0, 8],
                TIMEOUT,
            )
            .map_err(|e| tf!("PL2303: no se pudo poner {baud} 8N1: {e}", "PL2303: could not set {baud} 8N1: {e}", baud = baud, e = e))?;
        if !legacy {
            // 6) Escritura de fabricante 0x0B0B con índice 2 (0x1A27C, solo chips HX).
            vendor_write(&iface, 0x0B0B, 2)?;
            // 7) Vaciar los búferes del chip: 0x0909 y luego 0x0808 (0x1C944, solo HX).
            vendor_write(&iface, 0x0909, 0)?;
            vendor_write(&iface, 0x0808, 0)?;
        }

        let mut rx = iface.bulk_in_queue(EP_IN);
        for _ in 0..4 {
            rx.submit(RequestBuffer::new(64));
        }
        let mut link = Pl2303Link { iface, rx, buf: VecDeque::new(), dtr: false };
        link.set_lines(false, false)?;
        Ok(link)
    }

    fn set_lines(&mut self, dtr: bool, rts: bool) -> Res<()> {
        self.dtr = dtr;
        let value = (dtr as u16) | ((rts as u16) << 1);
        self.iface
            .control_out_blocking(
                Control { control_type: ControlType::Class, recipient: Recipient::Interface, request: 0x22, value, index: 0 },
                &[],
                TIMEOUT,
            )
            .map(|_| ())
            .map_err(|e| tf!("PL2303: no se pudo cambiar DTR: {e}", "PL2303: could not change DTR: {e}", e = e))
    }

    /// Recoge lo que haya llegado por USB, sin esperar.
    fn pump(&mut self) -> Res<()> {
        while let Some(c) = future::block_on(future::poll_once(self.rx.next_complete())) {
            let data = c.into_result().map_err(|e| tf!("PL2303: error al leer: {e}", "PL2303: read error: {e}", e = e))?;
            self.buf.extend(data.iter().copied());
            self.rx.submit(RequestBuffer::reuse(data, 64));
        }
        Ok(())
    }
}

impl Link for Pl2303Link {
    fn write_all(&mut self, data: &[u8]) -> Res<()> {
        for chunk in data.chunks(64) {
            future::block_on(self.iface.bulk_out(EP_OUT, chunk.to_vec()))
                .into_result()
                .map_err(|e| tf!("PL2303: error al escribir: {e}", "PL2303: write error: {e}", e = e))?;
        }
        Ok(())
    }

    fn read_byte(&mut self, timeout: Duration) -> Res<u8> {
        let end = Instant::now() + timeout;
        loop {
            if let Some(b) = self.buf.pop_front() {
                return Ok(b);
            }
            self.pump()?;
            if self.buf.is_empty() {
                if Instant::now() >= end {
                    return Err(t!("El programador no respondió (tiempo agotado)", "The programmer did not answer (timed out)").into());
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    fn set_dtr(&mut self, on: bool) -> Res<()> {
        self.set_lines(on, on)
    }

    fn clear_input(&mut self) -> Res<()> {
        self.pump()?;
        self.buf.clear();
        Ok(())
    }
}

/// Pasos para abrir el PL2303 directamente y configurar sus permisos.
/// La guía del driver propio en el idioma actual.
pub fn guide() -> &'static str {
    if !cfg!(windows) {
        return match crate::i18n::lang() {
            crate::i18n::Lang::Es => GUIDE_LINUX,
            crate::i18n::Lang::En => GUIDE_LINUX_EN,
        };
    }
    match crate::i18n::lang() {
        crate::i18n::Lang::Es => GUIDE,
        crate::i18n::Lang::En => GUIDE_EN,
    }
}

const GUIDE_LINUX: &str = r#"PL2303 directo por USB en Linux

La app usa nusb y el driver USB del sistema; no hay que instalar WinUSB ni un
driver de kernel propio. Para permitir el acceso al usuario de escritorio:

Si instaló el paquete .deb o .rpm, la regla de permisos ya está puesta: solo
desconecte y vuelva a conectar la placa. Con el .tar.gz:

 1. Copie 70-picbrncraft.rules a /etc/udev/rules.d/.
 2. Ejecute: sudo udevadm control --reload-rules && sudo udevadm trigger
 3. Desconecte y vuelva a conectar la placa.

En la app, abra Puerto serie, marque «PL2303 directo por USB» y pulse «Probar
conexión». Para usar el puerto serie normal, desmarque esa opción y seleccione
/dev/ttyUSB0 (o el puerto que muestre «Buscar»).
"#;

const GUIDE_LINUX_EN: &str = r#"Direct PL2303 USB on Linux

The app uses nusb and the system USB driver; WinUSB and a custom kernel driver
are not needed. To allow the desktop user to access the device:

If you installed the .deb or .rpm package, the permission rule is already in
place: just unplug and reconnect the board. With the .tar.gz:

 1. Copy 70-picbrncraft.rules to /etc/udev/rules.d/.
 2. Run: sudo udevadm control --reload-rules && sudo udevadm trigger
 3. Unplug and reconnect the board.

In the app, open Serial port, tick “PL2303 over direct USB” and press “Test
connection”. For the normal serial port, clear that option and select
/dev/ttyUSB0 (or the port shown by “Scan”).
"#;

const GUIDE: &str = r#"Driver propio para el PL2303 (modo usuario, sin el driver de Prolific)

Base: el driver que funciona con su placa, ser2pl64.sys 3.3.11.152 (2010), que dejó
el instalador v1.2.1.0. La app repite las mismas peticiones USB que ese driver:
 • al conectar: lee la EEPROM (0x0404 / 0x8484 / 0x8383) buscando la firma 067B;
   si no está, escribe los registros 0, 1, 2 = 01, 00, 44 y los vuelve a leer;
 • al abrir: CLEAR_FEATURE, SET_LINE_CODING (19200 8N1), escritura 0x0B0B con
   índice 2, vaciado de búferes 0x0909 y 0x0808;
 • DTR/RTS con SET_CONTROL_LINE_STATE (0x22) y datos por los endpoints 0x02 y 0x83.

Qué hace: la app habla directamente con el chip PL2303 por USB. Así no importa si
el chip es HXA/XA o un clon, que es lo que rechazan los drivers nuevos de Prolific
(error 10). No hace falta firmar ni instalar ningún driver nuestro: se usa WinUSB,
que ya viene en Windows.

Forma rápida: en la franja de arriba, "Driver de Windows", elija "WinUSB" y pulse
Instalar (Windows pide permisos de administrador). Para volver, elija el driver
Prolific y pulse Instalar. Si Windows rechaza el INF de WinUSB (no lleva firma), use
la forma manual:

Cambiar a WinUSB a mano (una vez):
 1. Conecte el K150. Abra el Administrador de dispositivos.
 2. Clic derecho en "Prolific USB-to-Serial Comm Port (COMx)" › Actualizar controlador.
 3. "Buscar controladores en mi equipo" › "Elegir en una lista de controladores...".
 4. Quite "Mostrar hardware compatible" y elija "Dispositivos de bus serie universal"
    (o "Universal Serial Bus devices") › fabricante "WinUsb Device" › "WinUsb Device".
 5. Acepte el aviso. El adaptador deja de ser un puerto COM.
 Alternativa: el programa libre Zadig hace lo mismo (elija el dispositivo 067B:2303 y WinUSB).

Usarlo: en Puerto serie marque "PL2303 directo por USB" y pulse "Probar conexión".

Volver al puerto COM (para otros programas):
 Administrador de dispositivos › clic derecho en el dispositivo › Desinstalar el
 dispositivo › desconecte y vuelva a conectar; Windows usa otra vez el driver de
 Prolific que ya tiene instalado (el 3.3.11.152 de su instalador v1.2.1.0).

Por qué no un driver de kernel propio: Windows de 64 bits solo carga drivers de
kernel firmados por Microsoft (o con el modo de prueba activado, que debilita la
seguridad del equipo). El driver en modo usuario evita todo eso.
"#;

const GUIDE_EN: &str = r#"Built-in driver for the PL2303 (user mode, without Prolific's driver)

Basis: the driver that works with your board, ser2pl64.sys 3.3.11.152 (2010), left
by the v1.2.1.0 installer. The app repeats the same USB requests as that driver:
 • on connect: reads the EEPROM (0x0404 / 0x8484 / 0x8383) looking for signature 067B;
   if absent, writes registers 0, 1, 2 = 01, 00, 44 and reads them back;
 • on open: CLEAR_FEATURE, SET_LINE_CODING (19200 8N1), write 0x0B0B with
   index 2, buffer flush 0x0909 and 0x0808;
 • DTR/RTS with SET_CONTROL_LINE_STATE (0x22) and data over endpoints 0x02 and 0x83.

What it does: the app talks to the PL2303 chip directly over USB. So it does not
matter whether the chip is HXA/XA or a clone, which is what Prolific's newer drivers
reject (error 10). Nothing of ours needs signing or installing: it uses WinUSB,
which already ships with Windows.

Quick way: on the "Driver" card at the top, press "Change..." or "Fix...", choose
direct USB and install (Windows asks for administrator permission). To go back,
choose the COM port in the same wizard. If Windows rejects the WinUSB INF (it is
unsigned), use the manual way:

Switching to WinUSB by hand (once):
 1. Plug in the K150. Open Device Manager.
 2. Right-click "Prolific USB-to-Serial Comm Port (COMx)" › Update driver.
 3. "Browse my computer for drivers" › "Let me pick from a list of drivers...".
 4. Clear "Show compatible hardware" and choose "Universal Serial Bus devices"
    › manufacturer "WinUsb Device" › "WinUsb Device".
 5. Accept the warning. The adapter is no longer a COM port.
 Alternative: the free program Zadig does the same (choose device 067B:2303 and WinUSB).

Using it: in Serial port tick "PL2303 over direct USB" and press "Test connection".

Going back to the COM port (for other programs):
 Device Manager › right-click the device › Uninstall device › unplug and plug it in
 again; Windows uses the Prolific driver it already has installed
 (3.3.11.152 from your v1.2.1.0 installer).

Why not a kernel driver of our own: 64-bit Windows only loads kernel drivers signed
by Microsoft (or with test mode on, which weakens the computer's security). The
user-mode driver avoids all of that.
"#;
