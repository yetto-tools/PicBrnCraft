//! Elegir y cambiar el driver de Windows del adaptador USB-serie desde la app.
//!
//! * Los drivers de fabricante que ya están instalados en Windows (los `oem*.inf` de
//!   %SystemRoot%\INF que nombran el VID/PID del adaptador; para el PL2303 de esta PC,
//!   Prolific Ser2pl 3.3.11.152).
//! * WinUSB, para el modo "USB directo" de PicBrnCraft: se usa un INF pequeño generado
//!   por la app que solo apunta al winusb.sys que trae Windows (sin binarios propios).
//!
//! La instalación usa `UpdateDriverForPlugAndPlayDevicesW` (lo mismo que "Actualizar
//! controlador" del Administrador de dispositivos) y necesita permisos de administrador:
//! la app se relanza a sí misma con `runas` (aparece el aviso de Windows).

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct DriverOption {
    /// Texto para el menú: "Prolific Ser2pl 3.3.11.152 (2010) · oem121.inf".
    pub label: String,
    pub inf: PathBuf,
    /// Servicio de Windows que instala (Ser2pl, WinUSB...), para marcar el que está en uso.
    pub service: String,
    pub winusb: bool,
}

fn system_root() -> PathBuf {
    PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()))
}

/// Texto de un INF (ANSI o UTF-16 con BOM).
fn read_inf(path: &Path) -> Option<String> {
    let b = std::fs::read(path).ok()?;
    if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xFE {
        let u: Vec<u16> = b[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Some(String::from_utf16_lossy(&u))
    } else {
        Some(String::from_utf8_lossy(&b).to_string())
    }
}

fn value_of(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        if k.trim().eq_ignore_ascii_case(key) {
            Some(v.split(';').next().unwrap_or("").trim().trim_matches('"').to_string())
        } else {
            None
        }
    })
}

/// Drivers que se pueden poner a un adaptador con este VID/PID.
pub fn options_for(vid: u16, pid: u16) -> Vec<DriverOption> {
    if !cfg!(windows) {
        return vec![];
    }
    let needle = format!("VID_{vid:04X}&PID_{pid:04X}");
    let mut out = vec![];
    if let Ok(dir) = std::fs::read_dir(system_root().join("INF")) {
        let mut infs: Vec<PathBuf> = dir
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let n = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                n.starts_with("oem") && n.ends_with(".inf")
            })
            .collect();
        infs.sort();
        for inf in infs {
            let Some(text) = read_inf(&inf) else { continue };
            if !text.to_ascii_uppercase().contains(&needle) {
                continue;
            }
            let mut provider = value_of(&text, "Provider").unwrap_or_default();
            if provider.starts_with('%') {
                let key = provider.trim_matches('%').to_string();
                provider = value_of(&text, &key).unwrap_or(provider);
            }
            let ver = value_of(&text, "DriverVer").unwrap_or_default();
            let (date, version) = ver.split_once(',').map(|(d, v)| (d.trim().to_string(), v.trim().to_string())).unwrap_or_default();
            let year = date.rsplit('/').next().unwrap_or("").to_string();
            let service = value_of(&text, "AddService").map(|s| s.split(',').next().unwrap_or("").trim().to_string()).unwrap_or_default();
            let file = inf.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            out.push(DriverOption { label: format!("{provider} {service} {version} ({year}) · {file}"), inf, service, winusb: false });
        }
    }
    // Un WinUSB ya instalado (por ejemplo, con Zadig/libwdi, que trae firma) sirve para el modo
    // USB directo; solo si no hay ninguno se ofrece el INF que genera la app.
    for o in out.iter_mut() {
        if o.service.eq_ignore_ascii_case("winusb") {
            o.winusb = true;
            o.label = tf!("{} — USB directo", "{} — direct USB", o.label);
        }
    }
    if !out.iter().any(|o| o.winusb) {
        out.push(DriverOption {
            label: t!("WinUSB (USB directo de PicBrnCraft, sin puerto COM)", "WinUSB (PicBrnCraft direct USB, no COM port)").into(),
            inf: winusb_inf_path(),
            service: "WinUSB".into(),
            winusb: true,
        });
    }
    out
}

fn winusb_inf_path() -> PathBuf {
    crate::settings::data_dir().join("winusb").join("picbrncraft_usbserial.inf")
}

/// INF que pone el winusb.sys de Windows al adaptador (no trae binarios propios).
pub fn write_winusb_inf(vid: u16, pid: u16) -> Result<PathBuf, String> {
    let path = winusb_inf_path();
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| tf!("No se pudo crear {}: {e}", "Could not create {}: {e}", d.display(), e = e))?;
    }
    let hwid = format!("USB\\VID_{vid:04X}&PID_{pid:04X}");
    let text = format!(
        r#"; INF generado por PicBrnCraft: usa el driver WinUSB que viene con Windows.
; No contiene ni instala archivos propios. Sin firma de catálogo: Windows puede pedir confirmación.

[Version]
Signature   = "$Windows NT$"
Class       = USBDevice
ClassGuid   = {{88BAE032-5A81-49f0-BC3D-A4FF138216D6}}
Provider    = %Prov%
DriverVer   = 11/26/2026,1.0.0.0

[Manufacturer]
%Prov% = Dev, NTamd64, NTx86, NTarm64

[Dev.NTamd64]
%Desc% = USB_Install, {hwid}

[Dev.NTx86]
%Desc% = USB_Install, {hwid}

[Dev.NTarm64]
%Desc% = USB_Install, {hwid}

[USB_Install]
Include = winusb.inf
Needs   = WINUSB.NT

[USB_Install.Services]
Include = winusb.inf
Needs   = WINUSB.NT.Services

[USB_Install.HW]
AddReg = Dev_AddReg

[Dev_AddReg]
HKR,,DeviceInterfaceGUIDs,0x10000,"{{6C2D3F1A-5B8E-4D27-9A61-0F4B2C7E8D15}}"

[Strings]
Prov = "PicBrnCraft"
Desc = "K150 USB-serie (WinUSB, PicBrnCraft)"
"#
    );
    // CRLF, como espera Windows.
    std::fs::write(&path, text.replace('\n', "\r\n"))
        .map_err(|e| tf!("No se pudo escribir {}: {e}", "Could not write {}: {e}", path.display(), e = e))?;
    Ok(path)
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Instala el driver (hay que ser administrador). Devuelve si Windows pide reiniciar.
#[cfg(windows)]
pub fn install_now(hwid: &str, inf: &Path) -> Result<bool, String> {
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{UpdateDriverForPlugAndPlayDevicesW, INSTALLFLAG_FORCE};
    let h = wide(hwid);
    let p = wide(&inf.display().to_string());
    let mut reboot = 0i32;
    let ok = unsafe { UpdateDriverForPlugAndPlayDevicesW(std::ptr::null_mut(), h.as_ptr(), p.as_ptr(), INSTALLFLAG_FORCE, &mut reboot) };
    if ok != 0 {
        Ok(reboot != 0)
    } else {
        let code = std::io::Error::last_os_error();
        let raw = code.raw_os_error().unwrap_or(0) as u32;
        let hint = match raw {
            0xE000_022F => t!(
                " (el INF no tiene firma de catálogo y Windows no lo aceptó; use la guía para elegir WinUSB a mano)",
                " (the INF has no catalog signature and Windows rejected it; use the guide to pick WinUSB by hand)"
            ),
            0xE000_0203 | 0xE000_0228 => {
                t!(" (ningún dispositivo conectado coincide; conecte la placa)", " (no connected device matches; plug in the board)")
            }
            5 => t!(" (hacen falta permisos de administrador)", " (administrator permission is required)"),
            _ => "",
        };
        Err(tf!(
            "Windows no pudo instalar el driver: {code} [0x{raw:08X}]{hint}",
            "Windows could not install the driver: {code} [0x{raw:08X}]{hint}",
            code = code,
            raw = raw,
            hint = hint
        ))
    }
}

#[cfg(not(windows))]
pub fn install_now(_hwid: &str, _inf: &Path) -> Result<bool, String> {
    Err(t!("Cambiar el driver solo es posible en Windows", "Changing the driver is only possible on Windows").into())
}

#[cfg(windows)]
pub fn is_admin() -> bool {
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

#[cfg(not(windows))]
pub fn is_admin() -> bool {
    false
}

/// Instala pidiendo permisos: si la app no es administradora, se relanza con `runas`
/// (`PicBrnCraft cli driver-install ...`) y espera a que termine.
pub fn install_elevated(hwid: &str, inf: &Path) -> Result<String, String> {
    if is_admin() {
        return install_now(hwid, inf).map(done_text);
    }
    run_elevated(hwid, inf)
}

fn done_text(reboot: bool) -> String {
    if reboot {
        t!("Driver instalado. Windows pide reiniciar el equipo para terminar.", "Driver installed. Windows asks for a restart to finish.")
            .into()
    } else {
        t!(
            "Driver instalado. Desconecte y vuelva a conectar la placa si no se actualiza solo.",
            "Driver installed. Unplug and replug the board if it does not update by itself."
        )
        .into()
    }
}

#[cfg(windows)]
fn run_elevated(hwid: &str, inf: &Path) -> Result<String, String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let exe = std::env::current_exe().map_err(|e| tf!("No se encontró el programa: {e}", "Program not found: {e}", e = e))?;
    let result = std::env::temp_dir().join(format!("picbrncraft-driver-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&result);
    let params = format!("cli driver-install --hwid \"{hwid}\" --inf \"{}\" --result \"{}\"", inf.display(), result.display());
    let verb = wide("runas");
    let file = wide(&exe.display().to_string());
    let args = wide(&params);
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = args.as_ptr();
    info.nShow = SW_HIDE;
    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        let e = std::io::Error::last_os_error();
        return Err(if e.raw_os_error() == Some(1223) {
            t!("Cancelado: no se dieron permisos de administrador", "Cancelled: administrator permission was not granted").into()
        } else {
            tf!("No se pudo pedir permisos de administrador: {e}", "Could not request administrator permission: {e}", e = e)
        });
    }
    let mut code = 1u32;
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
    }
    let text = std::fs::read_to_string(&result).unwrap_or_default();
    let _ = std::fs::remove_file(&result);
    if code == 0 {
        Ok(if text.is_empty() { done_text(false) } else { text })
    } else {
        Err(if text.is_empty() {
            tf!("La instalación terminó con el código {code}", "The installation ended with code {code}", code = code)
        } else {
            text
        })
    }
}

#[cfg(not(windows))]
fn run_elevated(_hwid: &str, _inf: &Path) -> Result<String, String> {
    Err(t!("Cambiar el driver solo es posible en Windows", "Changing the driver is only possible on Windows").into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_inf_values() {
        let t = "[Version]\r\nProvider=%PRO%\r\nDriverVer=03/12/2010,3.3.11.152\r\n[x]\r\nAddService = Ser2pl, 0x00000002, X\r\n[Strings]\r\nPRO = \"Prolific\"\r\n";
        assert_eq!(super::value_of(t, "DriverVer").as_deref(), Some("03/12/2010,3.3.11.152"));
        assert_eq!(super::value_of(t, "PRO").as_deref(), Some("Prolific"));
        assert_eq!(super::value_of(t, "AddService").as_deref(), Some("Ser2pl, 0x00000002, X"));
    }
}
