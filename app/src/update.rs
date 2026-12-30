//! Actualizaciones: pregunta a GitHub por la última release y, en una instalación de Windows, descarga su
//! instalador, comprueba su SHA-256 y lo abre. No instala nada sin que la persona lo pida.

use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::process::Command;

const LATEST: &str = "https://api.github.com/repos/yetto-tools/PicBrnCraft/releases/latest";
/// Solo se descarga de las releases de este repositorio.
const DOWNLOADS: &str = "https://github.com/yetto-tools/PicBrnCraft/releases/download/";

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub page: String,
    /// (instalador de Windows, SHA256SUMS.txt), si la release los trae.
    setup: Option<(String, String)>,
}

impl Release {
    /// Se puede actualizar desde la app: copia instalada con Inno Setup (no la portátil) y release con instalador.
    pub fn installable(&self) -> bool {
        let installed = std::env::current_exe().is_ok_and(|exe| exe.with_file_name("unins000.exe").exists());
        cfg!(windows) && installed && self.setup.is_some()
    }
}

fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    let mut command = Command::new("curl");
    command.args(["-fsSL", "--max-time", "300", "--proto", "=https", "-A", "PicBrnCraft"]).args(args);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
    let out = command.output().map_err(|e| tf!("No se pudo ejecutar curl: {e}", "Could not run curl: {e}", e = e))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(tf!("La descarga falló: {why}", "The download failed: {why}", why = why));
    }
    Ok(out.stdout)
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let v = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(v)
}

/// La release de la respuesta de GitHub, solo si es más nueva que `current`.
fn parse(json: &str, current: &str) -> Option<Release> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let version = value["tag_name"].as_str()?.trim_start_matches('v').to_string();
    if numbers(&version)? <= numbers(current)? {
        return None;
    }
    let asset = |name: &str| {
        let url = value["assets"].as_array()?.iter().find(|a| a["name"] == name)?["browser_download_url"].as_str()?;
        url.starts_with(DOWNLOADS).then(|| url.to_string())
    };
    let setup = asset(&format!("PicBrnCraft-{version}-setup.exe")).zip(asset("SHA256SUMS.txt"));
    Some(Release { page: format!("https://github.com/yetto-tools/PicBrnCraft/releases/tag/v{version}"), version, setup })
}

/// `Ok(None)` si ya está al día.
pub fn check() -> Result<Option<Release>, String> {
    let json = curl(&["--max-time", "20", LATEST])?;
    Ok(parse(&String::from_utf8_lossy(&json), env!("CARGO_PKG_VERSION")))
}

/// El hash que `SHA256SUMS.txt` da para ese archivo.
fn expected<'a>(sums: &'a str, name: &str) -> Option<&'a str> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then_some(hash)
    })
}

/// Descarga el instalador y lo devuelve solo si su SHA-256 coincide con el publicado.
pub fn download(release: &Release) -> Result<PathBuf, String> {
    let Some((setup, sums)) = &release.setup else {
        return Err(t!("Esta versión no trae instalador", "This release has no installer").into());
    };
    let name = format!("PicBrnCraft-{}-setup.exe", release.version);
    let dir = crate::settings::data_dir().join("actualizaciones");
    // Los instaladores de actualizaciones anteriores ya no sirven.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(&name);
    curl(&["-o", &file.to_string_lossy(), setup])?;
    let sums = String::from_utf8_lossy(&curl(&[sums])?).into_owned();
    let got: String = Sha256::digest(std::fs::read(&file).map_err(|e| e.to_string())?).iter().map(|b| format!("{b:02x}")).collect();
    if !expected(&sums, &name).is_some_and(|want| want.eq_ignore_ascii_case(&got)) {
        let _ = std::fs::remove_file(&file);
        return Err(t!("El instalador descargado no coincide con su SHA-256", "The downloaded installer does not match its SHA-256").into());
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_release_with_its_own_assets_counts() {
        let json = r#"{"tag_name":"v0.10.0","assets":[
          {"name":"PicBrnCraft-0.10.0-setup.exe","browser_download_url":"https://github.com/yetto-tools/PicBrnCraft/releases/download/v0.10.0/PicBrnCraft-0.10.0-setup.exe"},
          {"name":"SHA256SUMS.txt","browser_download_url":"https://github.com/yetto-tools/PicBrnCraft/releases/download/v0.10.0/SHA256SUMS.txt"}]}"#;
        // 0.10 es más nueva que 0.9: se comparan números, no texto.
        assert!(parse(json, "0.9.3").unwrap().setup.is_some());
        assert!(parse(json, "0.10.0").is_none());
        // Un instalador alojado en otra parte no se acepta.
        assert!(parse(&json.replace("github.com/yetto-tools", "example.com/x"), "0.9.3").unwrap().setup.is_none());
        assert_eq!(expected("abc123  PicBrnCraft-0.10.0-setup.exe\nfff  otro.zip\n", "PicBrnCraft-0.10.0-setup.exe"), Some("abc123"));
    }
}
