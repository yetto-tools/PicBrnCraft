//! Preferencias guardadas entre sesiones (%APPDATA%\PicBrnCraft\config.json).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Último archivo HEX abierto en la app.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoadedStamp {
    pub path: String,
    /// Cuándo se abrió (segundos Unix).
    pub at: i64,
    /// Fecha de modificación del archivo en disco (segundos Unix).
    pub file_time: Option<i64>,
}

/// Última grabación de un chip.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProgrammedStamp {
    pub path: String,
    pub chip: String,
    pub at: i64,
    pub ok: bool,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub cid_path: Option<String>,
    pub port: String,
    pub baud: u32,
    pub dtr_positive: bool,
    pub simulate: bool,
    pub usb_direct: bool,
    pub chip: String,
    pub recent: Vec<String>,
    pub programmer: String,
    /// Con el PICkit 3 elegido: que alimente él el circuito.
    pub pk3_power: bool,
    /// VDD elegido para el PICkit 3, por chip; el que no está usa su voltaje nominal.
    pub pk3_volts: std::collections::BTreeMap<String, f32>,
    pub ignore_blank: bool,
    pub verify_after: bool,
    pub erase_first: bool,
    pub keep_cal: bool,
    /// En un 18F, anotar la fecha en IDLOC2..4 al programar si vienen vacíos.
    pub stamp_date: bool,
    pub auto_reload: bool,
    /// Guardar también las zonas en blanco.
    pub save_full: bool,
    /// Secuencia de encendido elegida por el usuario ("" = la del chip).
    pub power_override: String,
    /// ProgramDelay elegido por el usuario (0 = el del chip).
    pub delay_override: u8,
    pub vtest_secs: u32,
    pub last_loaded: Option<LoadedStamp>,
    pub last_programmed: Option<ProgrammedStamp>,
    /// Probar la conexión (sin voltajes) cuando aparece el adaptador.
    pub auto_check: bool,
    /// Tema de la ventana: "light", "dark" o "system" (el de Windows).
    pub theme: String,
    /// Ya se mostró (o se cerró) el asistente de primer uso.
    pub wizard_done: bool,
    /// Preguntar a GitHub por una versión nueva al abrir la ventana.
    pub check_updates: bool,
}

/// Puerto serie inicial razonable para el adaptador K150 en cada plataforma.
pub fn default_port() -> String {
    if cfg!(windows) {
        "COM1".into()
    } else {
        "/dev/ttyUSB0".into()
    }
}

/// Nombre en «Tipo de programador» que cambia de la placa K150 al PICkit 3.
pub const PICKIT3: &str = "PICkit 3";

impl Settings {
    pub fn pk3(&self) -> bool {
        self.programmer == PICKIT3
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            cid_path: None,
            port: default_port(),
            baud: 19200,
            dtr_positive: true,
            simulate: false,
            usb_direct: false,
            chip: "16F887".into(),
            recent: vec![],
            programmer: "K150".into(),
            pk3_power: false,
            pk3_volts: Default::default(),
            ignore_blank: false,
            verify_after: true,
            erase_first: true,
            keep_cal: true,
            stamp_date: true,
            auto_reload: true,
            save_full: false,
            power_override: String::new(),
            delay_override: 0,
            vtest_secs: 10,
            last_loaded: None,
            last_programmed: None,
            auto_check: true,
            theme: "system".into(),
            wizard_done: false,
            check_updates: true,
        }
    }
}

fn appdata() -> PathBuf {
    let base = std::env::var("APPDATA").ok().or_else(|| std::env::var("HOME").ok()).unwrap_or_else(|| ".".into());
    PathBuf::from(base)
}

/// Carpeta de datos de PicBrnCraft (%APPDATA%\PicBrnCraft): ajustes y lista de chips propia.
pub fn data_dir() -> PathBuf {
    appdata().join("PicBrnCraft")
}

/// Carpetas de los nombres anteriores del programa (Forja, K150 Studio), de la más nueva a la más vieja.
pub fn old_data_dirs() -> Vec<PathBuf> {
    vec![appdata().join("Forja"), appdata().join("k150-studio")]
}

fn path() -> Option<PathBuf> {
    Some(data_dir().join("config.json"))
}

impl Settings {
    pub fn load() -> Settings {
        let read = |p: PathBuf| std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str::<Settings>(&t).ok());
        if let Some(s) = path().and_then(read) {
            return s;
        }
        // Primera vez con el nombre nuevo: se traen los ajustes del nombre anterior.
        let s = old_data_dirs().into_iter().find_map(|d| read(d.join("config.json"))).unwrap_or_default();
        s.save();
        s
    }

    pub fn save(&self) {
        if let Some(p) = path() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(t) = serde_json::to_string_pretty(self) {
                let _ = std::fs::write(p, t);
            }
        }
    }

    /// El chip con los ajustes de encendido y retardo del usuario aplicados.
    pub fn apply(&self, chip: &crate::chipdb::Chip) -> crate::chipdb::Chip {
        let mut c = chip.clone();
        if !self.power_override.is_empty() {
            c.power_sequence = self.power_override.clone();
        }
        if self.delay_override > 0 {
            c.program_delay = self.delay_override;
        }
        c
    }

    /// Anota una grabación (la ventana y la línea de comandos la comparten).
    pub fn record_program(&mut self, path: &str, chip: &str, ok: bool, message: &str) {
        self.last_programmed = Some(ProgrammedStamp {
            path: path.to_string(),
            chip: chip.to_string(),
            at: crate::status::now_secs(),
            ok,
            message: message.to_string(),
        });
    }

    pub fn push_recent(&mut self, file: &str) {
        self.recent.retain(|f| f != file);
        self.recent.insert(0, file.to_string());
        self.recent.truncate(4);
    }
}
