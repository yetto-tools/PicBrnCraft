//! Ventana principal: botones a la izquierda como el original (Programar, Leer,
//! Verificar, Blank, Cargar, Guardar, CALIB, Fusibles, Recargar, Fusionar),
//! vista de memoria al centro, selector de chip y zócalo a la derecha.

use crate::chipdb::{self, Chip};
use crate::favorites::{self, Favorites};
use crate::hexfile::{self, ByteMap, Image};
use crate::ops::{self, Connection, Op, Outcome, ProgramOptions, Reporter};
use crate::protocol;
use crate::settings::Settings;
use crate::sim::SimChip;
use egui::{Color32, RichText, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};

mod code_editor;
mod fuse_info;
mod icsp_board;
mod icsp_view;
mod inline_edit;
mod wizard;

const SILVER: Color32 = Color32::from_rgb(0xD4, 0xD0, 0xC8);
const PANEL: Color32 = Color32::from_rgb(0xC0, 0xC0, 0xC0);
const NAVY: Color32 = Color32::from_rgb(0x00, 0x00, 0x80);
const DARK: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);
const GRAY: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
const OKGREEN: Color32 = Color32::from_rgb(0x00, 0x70, 0x20);
const BAD: Color32 = Color32::from_rgb(0xB0, 0x10, 0x10);
/// Valores cambiados a mano en el visor o el editor de código (todavía no grabados).
const EDITED: Color32 = Color32::from_rgb(0xD0, 0x60, 0x00);

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Rom,
    Eeprom,
    Config,
}

enum Msg {
    Progress(f32, String),
    Log(String),
    Done(String, Result<Outcome, String>, f32),
}

struct ChanReporter {
    tx: Sender<Msg>,
    ctx: egui::Context,
}

impl Reporter for ChanReporter {
    fn progress(&mut self, f: f32, text: &str) {
        let _ = self.tx.send(Msg::Progress(f, text.to_string()));
        self.ctx.request_repaint();
    }
    fn log(&mut self, text: &str) {
        let _ = self.tx.send(Msg::Log(text.to_string()));
        self.ctx.request_repaint();
    }
}

struct Shot {
    path: PathBuf,
    frames: u32,
    requested: bool,
}

pub struct App {
    /// Cuadros dibujados (hasta avisar al splash de que la ventana ya está).
    frames: u8,
    s: Settings,
    chips: Vec<Chip>,
    chips_source: String,
    chip_idx: usize,
    chip_filter: String,
    only_included: bool,
    /// Panel del selector de chip abierto, y si hay que poner el cursor en la búsqueda.
    chip_popup: bool,
    chip_popup_focus: bool,
    image: Image,
    file: Option<PathBuf>,
    file_map: Option<ByteMap>,
    file_time: Option<SystemTime>,
    tab: Tab,
    log: Vec<(String, Color32)>,
    status: String,
    progress: f32,
    busy: Option<String>,
    rx: Option<Receiver<Msg>>,
    sim: Arc<Mutex<SimChip>>,
    ports: Vec<protocol::PortInfo>,
    show_fuses: bool,
    show_port: bool,
    show_erase: bool,
    erase_chip: bool,
    show_cal: bool,
    cal_text: String,
    show_about: bool,
    show_protocol: bool,
    show_power: bool,
    show_notes: bool,
    show_driver_guide: bool,
    fw_report: Option<(PathBuf, crate::firmware::FirmwareReport)>,
    show_chip_list: bool,
    chip_editor: Option<crate::chip_editor::ChipEditor>,
    wizard: Option<wizard::Wizard>,
    edit_hex: bool,
    /// Editor de código (doble clic en el visor) y posiciones cambiadas a mano.
    code_editor: Option<code_editor::CodeEditor>,
    edited_rom: std::collections::HashSet<usize>,
    edited_ee: std::collections::HashSet<usize>,
    /// Celda del visor que se está editando en el lugar (pestaña, posición, texto escrito).
    edit_cell: Option<(Tab, usize, String)>,
    /// Poner el cursor en esa celda en el próximo cuadro.
    edit_focus: bool,
    /// Modal de información de un fusible abierto (índice de la lista en el chip).
    fuse_info: Option<usize>,
    /// Filas del visor que se vieron en el último cuadro (para seguir a la celda al avanzar).
    seen_rows: std::ops::Range<usize>,
    fuse_text: Vec<String>,
    id_text: String,
    last_time: String,
    icsp_mode: bool,
    /// Ventana «Conexión ICSP» abierta.
    show_icsp: bool,
    /// Chips marcados con estrella en el selector.
    favs: Favorites,
    /// Texto buscado y los favoritos que había al escribirlo.
    favs_search: (String, Favorites),
    shot: Option<Shot>,
    last_check: Instant,
    /// Lo último que vio el hilo de detección (adaptador y driver).
    presence: crate::status::Presence,
    probe_cfg: Arc<Mutex<crate::status::ProbeConfig>>,
    probe_rx: Receiver<crate::status::Presence>,
    /// La placa respondió (firmware, protocolo, hora); se borra si se desconecta o falla.
    board: Option<(String, i64)>,
    /// Archivo de la grabación en curso, para anotarla al terminar.
    pending_program: Option<String>,
    /// Drivers de Windows posibles para el adaptador detectado (VID, PID).
    driver_options: Vec<crate::drvinstall::DriverOption>,
    driver_options_for: Option<(u16, u16)>,
    driver_pick: usize,
    driver_confirm: bool,
    driver_rx: Option<Receiver<(bool, Result<String, String>)>>,
    /// Resultado de la última instalación de driver (para el asistente).
    last_driver_result: Option<Result<String, String>>,
}

/// Hilo que cada 2 s mira si el adaptador está conectado y qué driver usa (sin tocar la placa).
fn spawn_probe(ctx: egui::Context, cfg: Arc<Mutex<crate::status::ProbeConfig>>) -> Receiver<crate::status::Presence> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut prober = crate::status::Prober::default();
        loop {
            let c = cfg.lock().unwrap().clone();
            if tx.send(prober.probe(&c)).is_err() {
                break;
            }
            ctx.request_repaint();
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    });
    rx
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>) -> App {
        setup_style(&cc.egui_ctx);
        let s = Settings::load();
        let (chips, source) = crate::cli::load_chips(None, &s);
        let chip_idx = chips
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(&s.chip))
            .unwrap_or_else(|| chips.iter().position(|c| c.name == "16F887").unwrap_or(0));
        let image = Image::blank(&chips[chip_idx]);
        let sim = Arc::new(Mutex::new(SimChip::default()));
        {
            let c = &chips[chip_idx];
            sim.lock().unwrap().insert_blank(c.chip_id, c.family().word_mask());
        }
        let probe_cfg = Arc::new(Mutex::new(crate::status::ProbeConfig::from(&s)));
        let probe_rx = spawn_probe(cc.egui_ctx.clone(), probe_cfg.clone());
        let mut app = App {
            presence: crate::status::Presence::default(),
            probe_cfg,
            probe_rx,
            board: None,
            pending_program: None,
            driver_options: vec![],
            driver_options_for: None,
            driver_pick: 0,
            driver_confirm: false,
            driver_rx: None,
            last_driver_result: None,
            s,
            chips,
            chips_source: source.clone(),
            chip_idx,
            chip_filter: String::new(),
            only_included: false,
            chip_popup: false,
            chip_popup_focus: false,
            image,
            file: None,
            file_map: None,
            file_time: None,
            tab: Tab::Rom,
            log: vec![],
            status: "Listo".into(),
            progress: 0.0,
            busy: None,
            rx: None,
            sim,
            ports: protocol::list_ports_detailed(),
            show_fuses: false,
            show_port: false,
            show_erase: false,
            erase_chip: true,
            show_cal: false,
            cal_text: "3480".into(),
            show_about: false,
            show_protocol: false,
            show_power: false,
            show_notes: false,
            show_driver_guide: false,
            fw_report: None,
            show_chip_list: false,
            chip_editor: None,
            wizard: None,
            edit_hex: false,
            code_editor: None,
            edited_rom: Default::default(),
            edited_ee: Default::default(),
            edit_cell: None,
            edit_focus: false,
            fuse_info: None,
            seen_rows: 0..0,
            fuse_text: vec![],
            id_text: String::new(),
            last_time: String::new(),
            icsp_mode: false,
            frames: 0,
            show_icsp: false,
            favs_search: Default::default(),
            favs: match std::env::var("PICBRNCRAFT_FAVS") {
                Ok(t) if screenshot.is_some() => Favorites::from_list(&t),
                _ => Favorites::load(),
            },
            shot: screenshot.map(|path| Shot { path, frames: 0, requested: false }),
            last_check: Instant::now(),
        };
        app.push_log(format!("PicBrnCraft {}: {} chips de la {source}", env!("CARGO_PKG_VERSION"), app.chips.len()), DARK);
        if app.s.simulate {
            app.push_log("Modo simulador activo: no se usa la placa real".into(), NAVY);
        }
        app.sync_fuse_text();
        // Primera vez: el asistente de configuración (no en las capturas automáticas).
        if !app.s.wizard_done && app.shot.is_none() {
            app.open_wizard(wizard::Kind::Setup);
        }
        // Para capturas y pruebas: PICBRNCRAFT_WIZARD=setup|burn abre ese asistente al iniciar.
        // PICBRNCRAFT_CHIP=nombre elige el chip para la captura (no se guarda).
        if let Ok(name) = std::env::var("PICBRNCRAFT_CHIP") {
            if let Some(i) = app.chips.iter().position(|c| c.name.eq_ignore_ascii_case(&name)) {
                app.chip_idx = i;
                app.image = Image::blank(app.chip());
                app.sync_fuse_text();
            }
        }
        match std::env::var("PICBRNCRAFT_WIZARD").as_deref() {
            Ok("icsp") => {
                app.show_icsp = true;
                app.icsp_mode = true;
            }
            Ok("fuses") => {
                app.sync_fuse_text();
                app.show_fuses = true;
            }
            Ok("power") => app.show_power = true,
            Ok("editor") => app.chip_editor = Some(crate::chip_editor::ChipEditor::new(app.chip(), false)),
            // Textos largos en todas partes (solo para la captura, no habla con la placa).
            Ok("long") if app.shot.is_some() => {
                app.board = Some(("K150".into(), 1_764_470_662));
                app.file = Some(PathBuf::from(r"C:\Users\Persona\Documents\Proyectos\PIC\control de temperatura\salida\firmware.hex"));
                app.edited_rom.extend(0..12);
                app.status = "Conexión correcta: placa K150 (tipo 3), versión 3, protocolo P18A, sin errores ni avisos".into();
                app.last_time = "0.5 s".into();
            }
            Ok("config") => app.tab = Tab::Config,
            Ok("eeprom") => app.tab = Tab::Eeprom,
            Ok("setup") => app.open_wizard(wizard::Kind::Setup),
            Ok("burn") => app.open_wizard(wizard::Kind::Burn),
            Ok("driver") => app.open_wizard(wizard::Kind::Driver),
            Ok("chips") => {
                app.chip_popup = true;
                app.chip_popup_focus = true;
            }
            Ok("code") => app.open_code_editor(),
            Ok("fuse") => {
                // PICBRNCRAFT_FUSE=nombre elige la lista (por defecto MCLR).
                let want = std::env::var("PICBRNCRAFT_FUSE").unwrap_or_else(|_| "MCLR".into()).to_uppercase();
                let lists = &app.chip().lists;
                app.fuse_info = lists.iter().position(|l| l.name.to_uppercase().contains(&want)).or((!lists.is_empty()).then_some(0));
            }
            _ => {}
        }
        app
    }

    fn chip(&self) -> &Chip {
        &self.chips[self.chip_idx]
    }

    fn push_log(&mut self, text: String, color: Color32) {
        self.log.push((text, color));
        if self.log.len() > 500 {
            self.log.remove(0);
        }
    }

    /// La memoria se reemplazó (archivo, lectura, otro chip): ya no hay valores editados a mano.
    fn clear_edits(&mut self) {
        self.edited_rom.clear();
        self.edited_ee.clear();
        self.code_editor = None;
    }

    fn sync_fuse_text(&mut self) {
        self.fuse_text = self.image.fuses.iter().map(|f| format!("{f:04X}")).collect();
        self.id_text = self.image.id.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ");
    }

    fn select_chip(&mut self, idx: usize) {
        if idx == self.chip_idx {
            return;
        }
        self.chip_idx = idx;
        let chip = self.chips[idx].clone();
        self.s.chip = chip.name.clone();
        if !self.s.power_override.is_empty() || self.s.delay_override > 0 {
            self.s.power_override = String::new();
            self.s.delay_override = 0;
            self.push_log("Ajustes de voltajes y tiempos vueltos a los del chip".into(), NAVY);
        }
        self.s.save();
        self.sim.lock().unwrap().insert_blank(chip.chip_id, chip.family().word_mask());
        // Si hay un archivo cargado se vuelve a traducir para el chip nuevo.
        if let Some(map) = &self.file_map {
            let (img, _) = hexfile::image_from_map(&chip, map);
            self.image = img;
            self.clear_edits();
        } else {
            self.image = Image::blank(&chip);
            self.clear_edits();
        }
        self.sync_fuse_text();
        self.push_log(format!("Chip seleccionado: {}", chip.description()), DARK);
        if chip.is_16f88x() {
            self.push_log("16F88x: el firmware P18A no graba CONFIG2 (0x2008). Ver Ayuda › Notas 16F887".into(), BAD);
        }
    }

    fn load_hex(&mut self, path: PathBuf) {
        let chip = self.chip().clone();
        match hexfile::load_file(&chip, &path) {
            Ok((img, rep, map)) => {
                self.image = img;
                self.clear_edits();
                self.file_map = Some(map);
                self.file_time = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                self.push_log(
                    format!(
                        "Cargado {}: {} palabras de ROM, {} bytes de EEPROM, fusibles {}{}",
                        path.display(),
                        rep.rom_words,
                        rep.eeprom_bytes,
                        if rep.fuses_found { "incluidos" } else { "no incluidos (se usan los del chip)" },
                        if rep.outside > 0 { format!(", {} datos fuera del chip", rep.outside) } else { String::new() }
                    ),
                    OKGREEN,
                );
                if let Some(c2) = rep.config2 {
                    let color = if c2 == 0x3FFF { GRAY } else { BAD };
                    self.push_log(format!("El HEX trae CONFIG2 (0x2008) = {c2:04X}: el firmware P18A no la graba; queda en 3FFF"), color);
                }
                self.s.push_recent(&path.display().to_string());
                self.s.last_loaded = Some(crate::settings::LoadedStamp {
                    path: path.display().to_string(),
                    at: crate::status::now_secs(),
                    file_time: self.file_time.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64),
                });
                self.s.save();
                self.file = Some(path);
                self.sync_fuse_text();
                self.status = "Archivo cargado".into();
            }
            Err(e) => self.push_log(e, BAD),
        }
    }

    fn save_hex(&mut self) {
        let chip = self.chip().clone();
        let name = self.file.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string());
        let mut dlg = rfd::FileDialog::new().add_filter("Archivo HEX", &["hex", "HEX"]);
        if let Some(n) = name {
            dlg = dlg.set_file_name(n);
        }
        if let Some(path) = dlg.save_file() {
            let text = hexfile::write_intel_hex(&hexfile::map_from_image(&chip, &self.image, self.s.save_full));
            match std::fs::write(&path, text) {
                Ok(()) => {
                    self.push_log(format!("Guardado {}", path.display()), OKGREEN);
                    self.file = Some(path);
                }
                Err(e) => self.push_log(format!("No se pudo guardar: {e}"), BAD),
            }
        }
    }

    fn merge_hex(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("Archivo HEX", &["hex", "HEX"]).pick_file() else { return };
        let chip = self.chip().clone();
        match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| hexfile::parse_intel_hex(&t)) {
            Ok(extra) => {
                let base = self.file_map.clone().unwrap_or_else(|| hexfile::map_from_image(&chip, &self.image, false));
                let merged = hexfile::merge(&base, &extra);
                let (img, _) = hexfile::image_from_map(&chip, &merged);
                self.image = img;
                self.clear_edits();
                self.file_map = Some(merged);
                self.sync_fuse_text();
                self.push_log(format!("Fusionado {}", path.display()), OKGREEN);
            }
            Err(e) => self.push_log(e, BAD),
        }
    }

    fn reload(&mut self) {
        if let Some(p) = self.file.clone() {
            self.load_hex(p);
        } else {
            self.push_log("No hay archivo cargado para recargar".into(), GRAY);
        }
    }

    fn conn(&self) -> Connection {
        Connection {
            port: self.s.port.clone(),
            baud: self.s.baud,
            dtr_positive: self.s.dtr_positive,
            simulate: self.s.simulate,
            usb_direct: self.s.usb_direct,
        }
    }

    fn start(&mut self, ctx: &egui::Context, op: Op) {
        if self.busy.is_some() {
            return;
        }
        let chip = self.s.apply(self.chip());
        if chip.rom_size == 0 {
            self.push_log("Este chip no tiene tamaño de ROM en la lista".into(), BAD);
            return;
        }
        // Verificar compara el chip con un archivo; sin archivo compararía contra memoria en blanco.
        let nothing_loaded =
            self.file.is_none() && self.file_map.is_none() && self.image.used_rom_words(&chip) == 0 && self.image.used_eeprom_bytes() == 0;
        if matches!(op, Op::Verify(_)) && nothing_loaded {
            self.push_log(
                "Verificar compara el chip con un archivo .hex, y no hay ninguno cargado. Cargue el archivo (Cargar) \
                 y vuelva a verificar, o use Leer para ver lo que tiene el chip."
                    .into(),
                BAD,
            );
            self.status = "Primero cargue un archivo .hex".into();
            return;
        }
        let name = op.name().to_string();
        self.pending_program = if matches!(op, Op::Program(..)) {
            Some(self.file.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(memoria sin archivo)".into()))
        } else {
            None
        };
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.busy = Some(name.clone());
        self.progress = 0.0;
        self.status = format!("{name}...");
        self.push_log(format!("— {name} {} —", chip.name), NAVY);
        let conn = self.conn();
        let sim = self.sim.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let mut rep = ChanReporter { tx: tx.clone(), ctx: ctx.clone() };
            let res = ops::run(&conn, Some(sim), &chip, &op, &mut rep);
            let _ = tx.send(Msg::Done(name, res, t0.elapsed().as_secs_f32()));
            ctx.request_repaint();
        });
    }

    /// Recibe lo que vio el hilo de detección; si el adaptador acaba de aparecer, prueba la
    /// conexión (ping: reinicia la placa y pregunta versión, sin encender voltajes).
    fn poll_presence(&mut self, ctx: &egui::Context) {
        let cfg = crate::status::ProbeConfig::from(&self.s);
        {
            let mut shared = self.probe_cfg.lock().unwrap();
            if *shared != cfg {
                *shared = cfg;
                self.board = None;
                // Con otra conexión hay que detectar (y comprobar) de nuevo.
                self.presence = Default::default();
                while self.probe_rx.try_recv().is_ok() {}
            }
        }
        let mut latest = None;
        while let Ok(p) = self.probe_rx.try_recv() {
            latest = Some(p);
        }
        let Some(p) = latest else { return };
        let appeared = p.present && !self.presence.present;
        if !p.present && self.presence.present {
            self.push_log(format!("Programador desconectado: {}", p.label), BAD);
        }
        if !p.present {
            self.board = None;
        }
        if appeared {
            self.push_log(format!("Adaptador detectado: {} — driver {}", p.label, p.driver), NAVY);
        }
        self.presence = p;
        self.refresh_driver_options(false);
        if appeared && self.s.auto_check && self.busy.is_none() && self.shot.is_none() {
            self.start(ctx, Op::Ping);
        }
    }

    /// Editor de chips propios: guarda o borra en user_chips.cid y recarga la lista.
    fn chip_editor_window(&mut self, ctx: &egui::Context) {
        use crate::chip_editor::Action;
        let Some(ed) = self.chip_editor.as_mut() else { return };
        match ed.show(ctx) {
            Action::None => {}
            Action::Close => self.chip_editor = None,
            Action::Save(chip, original) => {
                let mut user = chipdb::load_user();
                if let Some(o) = &original {
                    user.retain(|c| !c.name.eq_ignore_ascii_case(o));
                }
                user.retain(|c| !c.name.eq_ignore_ascii_case(&chip.name));
                let name = chip.name.clone();
                let replaces_base = self.chips.iter().any(|c| !c.user && c.name.eq_ignore_ascii_case(&name));
                user.push(chip);
                match chipdb::save_user(&user) {
                    Ok(()) => {
                        self.push_log(
                            format!(
                                "Chip propio {name} guardado en {}{}",
                                chipdb::user_db_path().display(),
                                if replaces_base { " (reemplaza al de la lista base)" } else { "" }
                            ),
                            OKGREEN,
                        );
                        self.reload_chips(&name);
                        self.chip_editor = None;
                    }
                    Err(e) => self.push_log(e, BAD),
                }
            }
            Action::Delete(name) => {
                let mut user = chipdb::load_user();
                user.retain(|c| !c.name.eq_ignore_ascii_case(&name));
                match chipdb::save_user(&user) {
                    Ok(()) => {
                        self.push_log(format!("Chip propio {name} eliminado"), NAVY);
                        let keep = self.chip().name.clone();
                        self.reload_chips(&keep);
                        self.chip_editor = None;
                    }
                    Err(e) => self.push_log(e, BAD),
                }
            }
        }
    }

    /// Vuelve a leer la lista (base + propios) y selecciona `name` si existe.
    fn reload_chips(&mut self, name: &str) {
        let (chips, source) = crate::cli::load_chips(None, &self.s);
        self.chips = chips;
        self.chips_source = source;
        self.chip_idx = usize::MAX;
        let idx = self
            .chips
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(name))
            .or_else(|| self.chips.iter().position(|c| c.name == "16F887"))
            .unwrap_or(0);
        self.select_chip(idx);
    }

    /// Pasa la app a "Windows (puerto COM)" y elige sola el puerto del adaptador USB-serie.
    fn use_com_port(&mut self) -> bool {
        self.s.simulate = false;
        self.s.usb_direct = false;
        let adapter = self.presence.adapter.as_ref().map(|(v, p, _)| (*v, *p));
        let port = serialport::available_ports().ok().and_then(|ports| {
            ports.into_iter().find_map(|p| match p.port_type {
                serialport::SerialPortType::UsbPort(u) if Some((u.vid, u.pid)) == adapter || adapter.is_none() && u.vid == 0x067B => {
                    Some(p.port_name)
                }
                _ => None,
            })
        });
        let found = port.is_some();
        match port {
            Some(name) => {
                self.push_log(format!("Conexión: Windows (puerto COM) en {name}"), OKGREEN);
                self.s.port = name;
            }
            None => self.push_log(
                "Conexión: Windows (puerto COM). No se encontró el puerto del adaptador: elíjalo en Programador › Puerto.".into(),
                NAVY,
            ),
        }
        self.s.save();
        self.ports = protocol::list_ports_detailed();
        found
    }

    /// Lista de drivers de Windows para el adaptador detectado; elige el que está en uso.
    fn refresh_driver_options(&mut self, force: bool) {
        let id = self.presence.adapter.as_ref().map(|(v, p, _)| (*v, *p));
        if !force && id == self.driver_options_for {
            return;
        }
        self.driver_options_for = id;
        self.driver_options = match id {
            Some((v, p)) => crate::drvinstall::options_for(v, p),
            None => vec![],
        };
        self.driver_pick = self.driver_in_use().unwrap_or(0);
    }

    /// Índice de la opción que coincide con el servicio que Windows usa ahora.
    fn driver_in_use(&self) -> Option<usize> {
        let svc = self.presence.adapter.as_ref().map(|(_, _, s)| s.as_str()).unwrap_or("");
        if svc.is_empty() {
            return None;
        }
        self.driver_options.iter().position(|o| o.service.eq_ignore_ascii_case(svc))
    }

    /// Resultado de la instalación de driver (se hace en otro hilo, con permisos de administrador).
    fn poll_driver_install(&mut self) {
        let Some(rx) = &self.driver_rx else { return };
        let Ok((winusb, res)) = rx.try_recv() else { return };
        self.driver_rx = None;
        self.last_driver_result = Some(res.clone());
        match res {
            Ok(msg) => {
                self.push_log(msg, OKGREEN);
                // La app usa la conexión que corresponde al driver nuevo.
                self.s.simulate = false;
                self.s.usb_direct = winusb;
                self.s.save();
                self.push_log(
                    if winusb {
                        "Conexión de la app: Integrado (USB directo)".into()
                    } else {
                        "Conexión de la app: Windows (puerto COM). Revise el número de puerto en Programador › Puerto.".into()
                    },
                    NAVY,
                );
            }
            Err(e) => {
                self.push_log(format!("No se cambió el driver: {e}"), BAD);
                if winusb {
                    self.push_log(
                        "Alternativa: Guía del driver propio (elegir WinUSB a mano en el Administrador de dispositivos).".into(),
                        NAVY,
                    );
                }
            }
        }
        self.board = None;
        self.driver_options_for = None; // releer la lista en la próxima detección
    }

    /// Ventana que confirma el cambio de driver antes de pedir permisos a Windows.
    fn driver_confirm_window(&mut self, ctx: &egui::Context) {
        if !self.driver_confirm {
            return;
        }
        let Some(opt) = self.driver_options.get(self.driver_pick).cloned() else {
            self.driver_confirm = false;
            return;
        };
        let Some((vid, pid, current)) = self.presence.adapter.clone() else {
            self.driver_confirm = false;
            return;
        };
        let hwid = format!("USB\\VID_{vid:04X}&PID_{pid:04X}");
        let mut open = true;
        let mut go = false;
        egui::Window::new("Cambiar el driver de Windows").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(
                RichText::new(format!("Adaptador {hwid} · driver actual: {}", if current.is_empty() { "ninguno" } else { &current }))
                    .strong(),
            );
            ui.label(format!("Nuevo driver: {}", opt.label));
            ui.add_space(4.0);
            if opt.winusb {
                ui.label("• El adaptador dejará de ser un puerto COM: MicroBrn y otros programas no lo verán.");
                ui.label("• PicBrnCraft lo usará con su driver propio (Integrado, USB directo).");
                if opt.inf.file_name().map(|n| n == "picbrncraft_usbserial.inf").unwrap_or(false) {
                    ui.label(
                        RichText::new(
                            "• El INF de WinUSB lo genera la app y no lleva firma: Windows puede pedir confirmación o rechazarlo.",
                        )
                        .color(GRAY),
                    );
                } else {
                    ui.label(RichText::new("• Se usa el paquete WinUSB que ya está instalado en Windows.").color(GRAY));
                }
            } else {
                ui.label("• El adaptador volverá a ser un puerto COM con el driver del fabricante.");
                ui.label("• PicBrnCraft lo usará como Windows (puerto COM).");
            }
            ui.label("• Windows pedirá permisos de administrador. No hace falta tener un chip en el zócalo.");
            ui.label(RichText::new("• Se puede volver atrás eligiendo el otro driver aquí mismo.").color(GRAY));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Instalar").strong()).clicked() {
                    go = true;
                }
                if ui.button("Cancelar").clicked() {
                    self.driver_confirm = false;
                }
            });
        });
        if !open {
            self.driver_confirm = false;
        }
        if go {
            self.driver_confirm = false;
            self.begin_driver_install(ctx, &opt);
        }
    }

    /// Instala `opt` en el adaptador detectado, en otro hilo (Windows pide permisos).
    /// El resultado llega por `driver_rx` y queda en `last_driver_result`.
    pub(crate) fn begin_driver_install(&mut self, ctx: &egui::Context, opt: &crate::drvinstall::DriverOption) -> bool {
        let Some((vid, pid, _)) = self.presence.adapter.clone() else {
            self.push_log("No hay ningún adaptador conectado".into(), BAD);
            return false;
        };
        if self.driver_rx.is_some() {
            return false;
        }
        let hwid = format!("USB\\VID_{vid:04X}&PID_{pid:04X}");
        // Solo el WinUSB propio de la app se genera; uno ya instalado (oem*.inf) se usa tal cual.
        let generated = opt.inf.file_name().map(|n| n == "picbrncraft_usbserial.inf").unwrap_or(false);
        let inf = if opt.winusb && generated {
            match crate::drvinstall::write_winusb_inf(vid, pid) {
                Ok(p) => p,
                Err(e) => {
                    self.push_log(e, BAD);
                    return false;
                }
            }
        } else {
            opt.inf.clone()
        };
        self.push_log(format!("Instalando driver {} para {hwid}... (acepte el aviso de Windows)", opt.label), NAVY);
        self.last_driver_result = None;
        let (tx, rx) = channel();
        self.driver_rx = Some(rx);
        let winusb = opt.winusb;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = crate::drvinstall::install_elevated(&hwid, &inf);
            let _ = tx.send((winusb, res));
            ctx.request_repaint();
        });
        true
    }

    /// ¿Cuadran el driver de Windows y la conexión de la app? Devuelve (bien, explicación).
    pub(crate) fn driver_status(&self) -> (bool, String) {
        if self.s.simulate {
            return (true, "Simulador: no usa la placa".into());
        }
        let Some((_, _, svc)) = &self.presence.adapter else {
            return (false, "No se detecta el adaptador USB del K150".into());
        };
        let winusb = svc.eq_ignore_ascii_case("winusb");
        match (self.s.usb_direct, winusb) {
            (true, true) => (true, "USB directo con WinUSB: correcto".into()),
            (true, false) => (false, format!("La app usa USB directo, pero Windows tiene {svc} (hace falta WinUSB)")),
            (false, true) => (false, "El adaptador tiene WinUSB (sin puerto COM), pero la app busca un puerto COM".into()),
            (false, false) if self.presence.present => (true, format!("Puerto {} con el driver {svc}: correcto", self.s.port)),
            (false, false) => (false, format!("No se encuentra {} (elija el puerto del adaptador)", self.s.port)),
        }
    }

    /// Franja de indicadores: programador, driver y último firmware.
    fn indicators(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // Cada tarjeta tiene su parte fija del ancho: así ninguna aplasta a las demás. Lo que no
        // cabe se corta con «…» y se lee completo al pasar el ratón.
        let total = (ui.available_width() - 2.0 * ui.spacing().item_spacing.x).min(1300.0);
        let card = |ui: &mut egui::Ui, part: f32, add: &mut dyn FnMut(&mut egui::Ui)| {
            egui::Frame::new()
                .fill(Color32::from_rgb(0xF4, 0xF4, 0xEE))
                .stroke(Stroke::new(1.0_f32, GRAY))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(total * part - 20.0);
                        ui.set_min_height(58.0);
                        ui.spacing_mut().item_spacing.y = 3.0;
                        add(ui);
                    });
                });
        };
        let line = |ui: &mut egui::Ui, text: String, size: f32, color: Color32| {
            ui.add(egui::Label::new(RichText::new(text).size(size).color(color)).truncate())
        };
        let dot = |ui: &mut egui::Ui, c: Color32| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 6.0, c);
            ui.painter().circle_stroke(r.center(), 6.0, Stroke::new(1.0_f32, Color32::from_gray(60)));
        };
        let busy = self.busy.is_some();
        ui.horizontal(|ui| {
            // 1) Programador
            card(ui, 0.305, &mut |ui| {
                ui.horizontal(|ui| {
                    let (color, title) = match (&self.board, self.presence.present) {
                        (Some(_), true) if self.s.simulate => (Color32::from_rgb(0x30, 0x80, 0xD0), "Simulador listo"),
                        (Some(_), true) => (Color32::from_rgb(0x10, 0xA0, 0x30), "K150 conectado y listo"),
                        (None, true) if busy => (Color32::from_rgb(0xE0, 0xA0, 0x10), "K150 conectado, comprobando..."),
                        (None, true) => (Color32::from_rgb(0xE0, 0xA0, 0x10), "Adaptador conectado, sin confirmar"),
                        (_, false) => (Color32::from_rgb(0xC0, 0x20, 0x20), "K150 no detectado"),
                    };
                    dot(ui, color);
                    ui.add(egui::Label::new(RichText::new(title).strong().color(DARK)).truncate());
                });
                ui.horizontal(|ui| {
                    let text_w = ui.available_width() - 98.0;
                    ui.vertical(|ui| {
                        ui.set_width(text_w);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        line(ui, self.presence.label.clone(), 11.5, GRAY);
                        if let Some((fw, at)) = &self.board {
                            let at = crate::status::fmt_time(*at);
                            line(ui, format!("Firmware {fw} · {at}"), 11.5, GRAY).on_hover_text(format!("Firmware {fw}, respondió {at}"));
                        }
                    });
                    if ui
                        .add_enabled(!busy && self.presence.present, egui::Button::new("Comprobar"))
                        .on_hover_text("Reinicia la placa y pregunta su versión (no enciende voltajes)")
                        .clicked()
                    {
                        self.start(ctx, Op::Ping);
                    }
                });
            });
            // 2) Driver
            // Solo lo necesario a la vista; los cambios se hacen con el asistente.
            card(ui, 0.335, &mut |ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Driver").strong().color(DARK));
                        let txt = if self.presence.driver.is_empty() { "—".to_string() } else { self.presence.driver.clone() };
                        ui.add(egui::Label::new(RichText::new(txt).monospace().size(11.5).color(NAVY)).truncate());
                    });
                    let mode = if self.s.simulate {
                        "Simulador".to_string()
                    } else if self.s.usb_direct {
                        "USB directo".to_string()
                    } else {
                        format!("Puerto COM ({})", self.s.port)
                    };
                    let (ok, text) = self.driver_status();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Conexión: {mode}")).size(12.0).color(DARK));
                        let (mark, color) = if ok { ("✔", OKGREEN) } else { ("✖", BAD) };
                        ui.label(RichText::new(mark).color(color)).on_hover_text(&text);
                        let installing = self.driver_rx.is_some();
                        let label = if installing {
                            "Instalando..."
                        } else if ok {
                            "Cambiar..."
                        } else {
                            "Corregir..."
                        };
                        let b = egui::Button::new(RichText::new(label).color(if ok { DARK } else { BAD }));
                        if ui
                            .add_enabled(!busy && !installing, b)
                            .on_hover_text("Asistente para elegir el driver de Windows y la conexión de la app")
                            .clicked()
                        {
                            self.open_wizard(wizard::Kind::Driver);
                        }
                    });
                    if !ok {
                        ui.label(RichText::new(text).size(11.0).color(BAD));
                    }
                });
            });
            // 3) Último firmware
            card(ui, 0.36, &mut |ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Último firmware").strong().color(DARK));
                    match &self.s.last_loaded {
                        Some(l) => {
                            let name = std::path::Path::new(&l.path)
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| l.path.clone());
                            let modified =
                                l.file_time.map(|t| format!(" (archivo del {})", crate::status::fmt_time(t))).unwrap_or_default();
                            // La fecha del archivo no cabe siempre: va en la ayuda.
                            let text = format!("Cargado: {name} · {}", crate::status::fmt_time(l.at));
                            let hint = format!("{text}{modified}\n{}", l.path);
                            line(ui, text, 11.5, DARK).on_hover_text(hint);
                        }
                        None => {
                            ui.label(RichText::new("Cargado: ninguno todavía").size(11.5).color(GRAY));
                        }
                    }
                    match &self.s.last_programmed {
                        Some(p) => {
                            let name = std::path::Path::new(&p.path)
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| p.path.clone());
                            let (mark, color) = if p.ok { ("✔", OKGREEN) } else { ("✖", BAD) };
                            let text = format!("Grabado: {mark} {name} en {} · {}", p.chip, crate::status::fmt_time(p.at));
                            let hint = format!("{text}\n{}", p.message);
                            line(ui, text, 11.5, color).on_hover_text(hint);
                        }
                        None => {
                            ui.label(RichText::new("Grabado: ninguno todavía").size(11.5).color(GRAY));
                        }
                    }
                });
            });
        });
    }

    fn program_options(&self) -> ProgramOptions {
        ProgramOptions {
            erase_first: self.s.erase_first,
            verify_after: self.s.verify_after,
            ignore_blank: self.s.ignore_blank,
            keep_cal: self.s.keep_cal,
            ..Default::default()
        }
    }

    fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        let mut msgs = vec![];
        while let Ok(m) = rx.try_recv() {
            msgs.push(m);
        }
        for m in msgs {
            match m {
                Msg::Progress(f, t) => {
                    self.progress = f;
                    self.status = t;
                }
                Msg::Log(t) => self.push_log(t, DARK),
                Msg::Done(name, res, secs) => {
                    self.busy = None;
                    self.rx = None;
                    self.last_time = format!("{secs:.1} s");
                    // Indicador "conectado y listo": la placa respondió con su firmware.
                    match &res {
                        Ok(out) => {
                            if let Some(fw) = &out.firmware {
                                self.board = Some((fw.clone(), crate::status::now_secs()));
                            }
                        }
                        Err(e) if e.contains("no respondió") || e.contains("Reinicio") || e.contains("abrir") => {
                            self.board = None;
                        }
                        Err(_) => {}
                    }
                    // Indicador de la última grabación.
                    if let Some(path) = self.pending_program.take() {
                        let chip = if self.s.simulate { format!("{} (simulador)", self.chip().name) } else { self.chip().name.clone() };
                        match &res {
                            Ok(out) => self.s.record_program(&path, &chip, true, &out.message),
                            Err(e) => self.s.record_program(&path, &chip, false, e),
                        }
                        self.s.save();
                    }
                    match res {
                        Ok(out) => {
                            self.status = out.message.clone();
                            self.progress = 1.0;
                            self.push_log(format!("{name}: {} ({secs:.1} s)", out.message), OKGREEN);
                            if let Some(img) = out.image {
                                self.image = img;
                                self.clear_edits();
                                self.file_map = None;
                                self.sync_fuse_text();
                            }
                        }
                        Err(e) => {
                            self.status = format!("{name}: error");
                            self.progress = 0.0;
                            self.push_log(format!("{name}: {e}"), BAD);
                        }
                    }
                    return;
                }
            }
        }
    }

    fn auto_reload(&mut self) {
        if !self.s.auto_reload || self.busy.is_some() || self.last_check.elapsed().as_secs_f32() < 1.5 {
            return;
        }
        self.last_check = Instant::now();
        if let Some(p) = self.file.clone() {
            let t = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
            if t.is_some() && t != self.file_time && self.file_map.is_some() {
                self.push_log("El archivo cambió en disco: se recarga".into(), NAVY);
                self.load_hex(p);
            }
        }
    }

    // ---------- Paneles ----------

    fn menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("Archivo", |ui| {
                if ui.button("Cargar HEX...").clicked() {
                    ui.close_menu();
                    if let Some(p) = rfd::FileDialog::new().add_filter("Archivo HEX", &["hex", "HEX"]).pick_file() {
                        self.load_hex(p);
                    }
                }
                if ui.button("Guardar HEX...").clicked() {
                    ui.close_menu();
                    self.save_hex();
                }
                if ui.button("Analizar firmware del programador...").clicked() {
                    ui.close_menu();
                    if let Some(p) = rfd::FileDialog::new().add_filter("Firmware HEX", &["hex", "HEX"]).pick_file() {
                        match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| hexfile::parse_intel_hex(&t)) {
                            Ok(map) => {
                                let r = crate::firmware::analyze(&map);
                                self.push_log(format!("{}: {}", p.display(), r.lines[0]), if r.known.is_some() { OKGREEN } else { BAD });
                                self.fw_report = Some((p, r));
                            }
                            Err(e) => self.push_log(e, BAD),
                        }
                    }
                }
                if ui.button("Corregir HEX con líneas impares (como fixhex2)...").clicked() {
                    ui.close_menu();
                    if let Some(input) = rfd::FileDialog::new().add_filter("Archivo HEX", &["hex", "HEX"]).pick_file() {
                        let name = input.file_stem().map(|s| format!("{}_fix.hex", s.to_string_lossy())).unwrap_or_default();
                        if let Some(out) = rfd::FileDialog::new().add_filter("Archivo HEX", &["hex"]).set_file_name(name).save_file() {
                            match crate::firmware::fix_file(&input, &out) {
                                Ok(msg) => self.push_log(msg, OKGREEN),
                                Err(e) => self.push_log(e, BAD),
                            }
                        }
                    }
                }
                if ui.button("Fusionar HEX...").clicked() {
                    ui.close_menu();
                    self.merge_hex();
                }
                if ui.button("Recargar").clicked() {
                    ui.close_menu();
                    self.reload();
                }
                if ui.button("Limpiar memoria").clicked() {
                    ui.close_menu();
                    self.image = Image::blank(self.chip());
                    self.clear_edits();
                    self.file = None;
                    self.file_map = None;
                    self.sync_fuse_text();
                }
                ui.separator();
                ui.menu_button("Archivos recientes", |ui| {
                    let recent = self.s.recent.clone();
                    if recent.is_empty() {
                        ui.label("(ninguno)");
                    }
                    for r in recent {
                        if ui.button(&r).clicked() {
                            ui.close_menu();
                            self.load_hex(PathBuf::from(r));
                        }
                    }
                });
                if ui.button("Importar lista de chips (.cid)...").clicked() {
                    ui.close_menu();
                    if let Some(p) = rfd::FileDialog::new().add_filter("Lista de chips", &["cid"]).pick_file() {
                        match chipdb::import(&p) {
                            Ok(chips) => {
                                self.chips = chips;
                                self.chips_source = format!("lista propia de PicBrnCraft (importada de {})", p.display());
                                self.s.cid_path = None;
                                self.s.save();
                                let name = self.s.chip.clone();
                                self.chip_idx = usize::MAX;
                                let idx = self.chips.iter().position(|c| c.name == name).unwrap_or(0);
                                self.select_chip(idx);
                                self.push_log(
                                    format!(
                                        "{} chips importados de {} a la lista propia {}",
                                        self.chips.len(),
                                        p.display(),
                                        chipdb::own_db_path().display()
                                    ),
                                    OKGREEN,
                                );
                            }
                            Err(e) => self.push_log(e, BAD),
                        }
                    }
                }
                ui.separator();
                if ui.button("Salir").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Programador", |ui| {
                let idle = self.busy.is_none();
                let items: [(&str, Op); 5] = [
                    ("Programar", Op::Program(self.image.clone(), self.program_options())),
                    ("Leer", Op::Read),
                    ("Verificar", Op::Verify(self.image.clone())),
                    ("Blank", Op::Blank),
                    ("Leer info del chip", Op::Info),
                ];
                for (label, op) in items {
                    if ui.add_enabled(idle, egui::Button::new(label)).clicked() {
                        ui.close_menu();
                        self.start(ctx, op);
                    }
                }
                if ui.add_enabled(idle, egui::Button::new("Borrar...")).clicked() {
                    ui.close_menu();
                    self.show_erase = true;
                }
                if ui.add_enabled(idle, egui::Button::new("OSCAL / calibración...")).clicked() {
                    ui.close_menu();
                    self.show_cal = true;
                }
                ui.separator();
                ui.menu_button("Tipo de programador", |ui| {
                    for p in ["K128", "K149-A", "K149-B", "K150", "K182"] {
                        if ui.radio(self.s.programmer == p, p).clicked() {
                            self.s.programmer = p.into();
                            self.s.save();
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("Polaridad de reinicio", |ui| {
                    if ui.radio(self.s.dtr_positive, "Positiva").clicked() {
                        self.s.dtr_positive = true;
                        self.s.save();
                    }
                    if ui.radio(!self.s.dtr_positive, "Negativa").clicked() {
                        self.s.dtr_positive = false;
                        self.s.save();
                    }
                });
                if ui.button("Voltajes y tiempos...").clicked() {
                    ui.close_menu();
                    self.show_power = true;
                }
                if ui.button("Puerto...").clicked() {
                    ui.close_menu();
                    self.ports = protocol::list_ports_detailed();
                    self.show_port = true;
                }
                if ui.checkbox(&mut self.s.simulate, "Usar programador simulado").changed() {
                    self.s.save();
                }
            });
            ui.menu_button("Opciones", |ui| {
                ui.checkbox(&mut self.edit_hex, "Edición del visor (RW)");
                if ui.button("Editar fusibles...").clicked() {
                    ui.close_menu();
                    self.sync_fuse_text();
                    self.show_fuses = true;
                }
                if ui.button("Ver lista de chips").clicked() {
                    ui.close_menu();
                    self.show_chip_list = true;
                }
                ui.menu_button("Chips propios", |ui| {
                    if ui.button("Nuevo chip vacío...").clicked() {
                        ui.close_menu();
                        self.chip_editor = Some(crate::chip_editor::ChipEditor::blank());
                    }
                    if ui.button(format!("Nuevo a partir de {}...", self.chip().name)).clicked() {
                        ui.close_menu();
                        self.chip_editor = Some(crate::chip_editor::ChipEditor::new(self.chip(), true));
                    }
                    let user: Vec<Chip> = self.chips.iter().filter(|c| c.user).cloned().collect();
                    if !user.is_empty() {
                        ui.separator();
                        ui.label(RichText::new("Editar:").color(GRAY));
                        for c in user {
                            if ui.button(format!("✏ {}", c.name)).clicked() {
                                ui.close_menu();
                                self.chip_editor = Some(crate::chip_editor::ChipEditor::new(&c, false));
                            }
                        }
                    }
                    ui.separator();
                    if ui.button("Abrir la carpeta del archivo").clicked() {
                        ui.close_menu();
                        let dir = crate::settings::data_dir();
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = std::process::Command::new("explorer").arg(dir).spawn();
                    }
                });
                ui.separator();
                let mut changed = false;
                changed |= ui.checkbox(&mut self.s.erase_first, "Borrar antes de programar").changed();
                changed |= ui.checkbox(&mut self.s.verify_after, "Verificar después de programar").changed();
                changed |= ui.checkbox(&mut self.s.ignore_blank, "Ignorar blank check").changed();
                changed |= ui.checkbox(&mut self.s.keep_cal, "Conservar calibración original (OSCCAL)").changed();
                changed |= ui.checkbox(&mut self.s.auto_reload, "Recargar el archivo si cambia").changed();
                changed |= ui.checkbox(&mut self.s.save_full, "Guardar también las zonas en blanco").changed();
                changed |= ui.checkbox(&mut self.s.auto_check, "Comprobar la placa al conectarla (sin voltajes)").changed();
                ui.checkbox(&mut self.icsp_mode, "Modo ICSP");
                if ui.button("Conexión ICSP...").clicked() {
                    ui.close_menu();
                    self.show_icsp = true;
                }
                if changed {
                    self.s.save();
                }
            });
            ui.menu_button("Ayuda", |ui| {
                ui.menu_button("Asistentes", |ui| {
                    if ui.button("Configurar el K150 (primer uso)").clicked() {
                        ui.close_menu();
                        self.open_wizard(wizard::Kind::Setup);
                    }
                    if ui.button("Grabar un PIC paso a paso").clicked() {
                        ui.close_menu();
                        self.open_wizard(wizard::Kind::Burn);
                    }
                    if ui.button("Añadir un chip nuevo").clicked() {
                        ui.close_menu();
                        self.chip_editor = Some(crate::chip_editor::ChipEditor::new(self.chip(), true));
                    }
                });
                ui.separator();
                if ui.button("Notas 16F887 y chipdata.cid").clicked() {
                    ui.close_menu();
                    self.show_notes = true;
                }
                if ui.button("Protocolo").clicked() {
                    ui.close_menu();
                    self.show_protocol = true;
                }
                if ui.button("Acerca de").clicked() {
                    ui.close_menu();
                    self.show_about = true;
                }
            });
        });
    }

    fn buttons(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let idle = self.busy.is_none();
        let size = Vec2::new(ui.available_width(), 34.0);
        let big = |ui: &mut egui::Ui, icon: &str, text: &str, color: Color32, enabled: bool, hint: &str| -> bool {
            let b = egui::Button::new(RichText::new(format!("{icon}  {text}")).size(15.0).color(if enabled { color } else { GRAY }))
                .min_size(size)
                .fill(SILVER)
                .stroke(Stroke::new(1.0_f32, GRAY));
            ui.add_enabled(enabled, b).on_hover_text(hint).clicked()
        };
        ui.add_space(4.0);
        if big(ui, "★", "Asistente", Color32::from_rgb(0x24, 0x57, 0xA6), idle, "Grabar un PIC paso a paso") {
            self.open_wizard(wizard::Kind::Burn);
        }
        ui.add_space(4.0);
        if big(ui, "▶", "Programar", Color32::from_rgb(0xA0, 0x00, 0x00), idle, "Programar el chip") {
            self.start(ctx, Op::Program(self.image.clone(), self.program_options()));
        }
        if big(ui, "⬇", "Leer", NAVY, idle, "Leer el chip") {
            self.start(ctx, Op::Read);
        }
        if big(ui, "✔", "Verificar", OKGREEN, idle, "Comparar el chip con la memoria") {
            self.start(ctx, Op::Verify(self.image.clone()));
        }
        if big(ui, "✖", "Borrar", Color32::from_rgb(0x90, 0x40, 0x00), idle, "Borrar o comprobar borrado") {
            self.show_erase = true;
        }
        if big(ui, "□", "Blank", DARK, idle, "Comprobar si el chip está en blanco") {
            self.start(ctx, Op::Blank);
        }
        ui.add_space(8.0);
        if big(ui, "📂", "Cargar", DARK, idle, "Cargar un archivo HEX") {
            if let Some(p) = rfd::FileDialog::new().add_filter("Archivo HEX", &["hex", "HEX"]).pick_file() {
                self.load_hex(p);
            }
        }
        if big(ui, "💾", "Guardar", DARK, true, "Guardar la memoria en un HEX") {
            self.save_hex();
        }
        if big(ui, "⏱", "CALIB", DARK, idle, "Leer o escribir OSCAL") {
            self.show_cal = true;
        }
        if big(ui, "⚙", "Fusibles", DARK, true, "Editar fusibles") {
            self.sync_fuse_text();
            self.show_fuses = true;
        }
        if big(ui, "⟳", "Recargar", DARK, idle, "Recargar el archivo HEX") {
            self.reload();
        }
        if big(ui, "✚", "Fusionar", DARK, idle, "Fusionar otro archivo HEX") {
            self.merge_hex();
        }
        if big(ui, "ℹ", "Info chip", DARK, idle, "Leer el ID y los fusibles del chip") {
            self.start(ctx, Op::Info);
        }
        if big(ui, "🔌", "ICSP", DARK, true, "Dónde conectar los cables para grabar el PIC en su circuito") {
            self.show_icsp = true;
        }
        if self.busy.is_some() {
            ui.add_space(8.0);
            ui.spinner();
        }
    }

    /// Panel flotante del selector de chip: búsqueda, grupos por familia (como <optgroup>),
    /// chips propios primero y ocultos (INCLUDE=N) atenuados. Se cierra al elegir, con Escape
    /// o con un clic fuera; hacer clic en la búsqueda no lo cierra.
    fn chip_select_popup(&mut self, ctx: &egui::Context, anchor: egui::Rect) {
        let mut pick = None;
        // Recién abierto: llevar la lista hasta el chip elegido.
        let scroll_current = self.chip_popup_focus;
        let f = self.chip_filter.trim().to_ascii_uppercase();
        let show_hidden = !self.only_included;
        let searching = !f.is_empty();
        // Al buscar, el reparto en grupos usa los favoritos que había al escribir: marcar una
        // estrella no mueve los resultados. Al cambiar el texto, la lista vuelve arriba.
        let filter_changed = self.favs_search.0 != f;
        if filter_changed {
            self.favs_search = (f.clone(), self.favs.clone());
        }
        let favs = if searching { &self.favs_search.1 } else { &self.favs };
        let groups = favorites::groups(&self.chips, favs, &f, show_hidden);
        // Un favorito sale en dos grupos: se cuenta una vez.
        let total = groups.iter().flat_map(|(_, v)| v).collect::<std::collections::HashSet<_>>().len();
        let current_group = favorites::own_group(self.chip());
        let has_favs = groups.first().is_some_and(|(k, _)| k == favorites::FAVORITES);
        let mut star: Option<(String, bool)> = None;
        let mut row_h = 0.0;
        let mut favs_open = true;
        let gold = Color32::from_rgb(0xD8, 0x96, 0x00);

        let width = 380.0_f32;
        let area = egui::Area::new(egui::Id::new("chip_select_popup"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(anchor.right_bottom() + Vec2::new(0.0, 2.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(width);
                    let search = ui.add(
                        egui::TextEdit::singleline(&mut self.chip_filter)
                            .hint_text("🔍 buscar (ej. 16F88, 12F6, 18F45)")
                            .desired_width(f32::INFINITY),
                    );
                    if self.chip_popup_focus {
                        search.request_focus();
                        self.chip_popup_focus = false;
                    }
                    // Enter elige el primer resultado.
                    if search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        pick = groups.first().and_then(|(_, v)| v.first().copied());
                    }
                    ui.horizontal(|ui| {
                        let mut show = show_hidden;
                        if ui.checkbox(&mut show, "Mostrar ocultos (INCLUDE=N)").changed() {
                            self.only_included = !show;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let text = if total == 1 { "1 chip".to_string() } else { format!("{total} chips") };
                            ui.label(RichText::new(text).size(11.5).color(GRAY));
                        });
                    });
                    ui.separator();
                    let list_h = (ctx.screen_rect().bottom() - ui.cursor().top() - 20.0).clamp(140.0, 420.0);
                    // `min_scrolled_height`: el Area solo ofrece el alto del cuadro anterior; sin esto, tras
                    // una búsqueda con pocos resultados la lista se queda encogida para siempre.
                    let mut area = egui::ScrollArea::vertical()
                        .id_salt("chip_groups")
                        .max_height(list_h)
                        .min_scrolled_height(list_h)
                        .auto_shrink([false, true]);
                    // Al abrir con favoritos, la lista empieza por ellos; sin favoritos, en el chip elegido.
                    if (scroll_current && has_favs) || (filter_changed && !scroll_current) {
                        area = area.vertical_scroll_offset(0.0);
                    }
                    let mut out = area.show(ui, |ui| {
                        if groups.is_empty() {
                            ui.label(RichText::new("Ningún chip coincide. Puede añadirlo con ➕ Nuevo.").color(GRAY));
                        }
                        for (group, indices) in &groups {
                            let in_favs = group == favorites::FAVORITES;
                            let special = in_favs || group == favorites::OWN || group == "Otros";
                            let title = if special { group.clone() } else { format!("PIC{group}") };
                            let header =
                                egui::CollapsingHeader::new(RichText::new(format!("{title}  ({})", indices.len())).strong().color(NAVY))
                                    // Otro id al buscar, para no dejar abiertas las familias que la persona tenía cerradas.
                                    .id_salt(("chip_group", group, searching))
                                    .default_open(in_favs || *group == current_group);
                            // Al buscar, todos los grupos con resultados se abren.
                            let header = if searching { header.open(Some(true)) } else { header };
                            let shown = header.show(ui, |ui| {
                                for &i in indices {
                                    let c = &self.chips[i];
                                    let row = ui.horizontal(|ui| {
                                        let selected = i == self.chip_idx;
                                        let mut name = RichText::new(&c.name).monospace().size(14.0);
                                        if !c.include {
                                            name = name.italics();
                                            // Sobre el azul de lo elegido el gris no se lee.
                                            if !selected {
                                                name = name.color(GRAY);
                                            }
                                        }
                                        let r = ui.selectable_label(selected, name);
                                        if scroll_current && !has_favs && selected {
                                            r.scroll_to_me(Some(egui::Align::Center));
                                        }
                                        if r.clicked() {
                                            pick = Some(i);
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            // Estrella de favorito, a la derecha del todo (no cierra la lista).
                                            let fav = self.favs.has(&c.name);
                                            let (icon, color, hint) = if fav {
                                                ("★", gold, "Quitar de favoritos")
                                            } else {
                                                ("☆", GRAY, "Marcar como favorito")
                                            };
                                            let b = egui::Button::new(RichText::new(icon).size(15.0).color(color)).frame(false);
                                            ui.add_space(8.0);
                                            if ui.add_sized([20.0, 20.0], b).on_hover_text(hint).clicked() {
                                                star = Some((c.name.clone(), in_favs));
                                            }
                                            let pins = if c.socket == "0pin" { "ICSP".to_string() } else { c.socket.replace("pin", "p") };
                                            let mut info = format!("{} pal · EE {} · {pins}", c.rom_size, c.eeprom_size);
                                            if !c.include {
                                                info = format!("oculto · {info}");
                                            }
                                            ui.label(RichText::new(info).size(11.0).color(GRAY));
                                        });
                                    });
                                    row_h = row.response.rect.height() + ui.spacing().item_spacing.y;
                                }
                            });
                            if in_favs {
                                favs_open = shown.openness > 0.5;
                            }
                        }
                    });
                    // Al marcar desde una familia, Favoritos crece por encima: se compensa el
                    // desplazamiento para que la fila no se mueva de debajo del ratón.
                    if searching && star.is_some() {
                        search.request_focus(); // para poder seguir escribiendo
                    }
                    if let (Some((name, false)), false) = (&star, searching) {
                        let added = !self.favs.has(name);
                        // Fila (si la sección está abierta) y título (si aparece o desaparece).
                        let count = if has_favs { groups[0].1.len() } else { 0 };
                        let title = if count == usize::from(!added) { row_h } else { 0.0 };
                        let step = title + if favs_open { row_h } else { 0.0 };
                        out.state.offset.y = (out.state.offset.y + if added { step } else { -step }).max(0.0);
                        out.state.store(ui.ctx(), out.id);
                    }
                });
            });
        if let Some((name, _)) = star {
            self.favs.toggle(&name);
            // En una captura no se toca el archivo de la persona.
            let saved = if self.shot.is_some() { Ok(()) } else { self.favs.save() };
            if let Err(e) = saved {
                self.push_log(format!("No se pudieron guardar los favoritos: {e}"), BAD);
            }
            ctx.request_repaint();
        }
        let rect = area.response.rect;
        let (escape, clicked_outside) = ctx.input(|i| {
            let outside = i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p) && !anchor.contains(p));
            (i.key_pressed(egui::Key::Escape), outside)
        });
        if let Some(i) = pick {
            self.select_chip(i);
            self.chip_popup = false;
        } else if escape || clicked_outside {
            self.chip_popup = false;
        }
    }

    fn chip_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.label(RichText::new("Selector de chip").strong());
        let c = self.chip();
        let mut current = if c.user { format!("✏ {}", c.name) } else { c.name.clone() };
        if !c.include {
            current.push_str("  (oculto)");
        }
        // Botón que abre el panel de chips (no se usa ComboBox: se cerraba al hacer clic en la búsqueda).
        let w = ui.available_width() - 4.0;
        let btn =
            ui.add_sized([w, 30.0], egui::Button::new(RichText::new(format!("{current}   ▾")).monospace().size(15.0)).fill(Color32::WHITE));
        if btn.clicked() {
            self.chip_popup = !self.chip_popup;
            self.chip_popup_focus = self.chip_popup;
            // Siempre se abre con la lista completa, sin la búsqueda de la vez anterior.
            self.chip_filter.clear();
        }
        if self.chip_popup {
            self.chip_select_popup(ui.ctx(), btn.rect);
        }
        ui.horizontal(|ui| {
            if ui.small_button("➕ Nuevo").on_hover_text("Añadir un PIC que la lista no tiene (copia este como base)").clicked() {
                self.chip_editor = Some(crate::chip_editor::ChipEditor::new(self.chip(), true));
            }
            if ui
                .small_button("✏ Editar")
                .on_hover_text("Cambiar los parámetros de grabado de este chip (también los ocultos). Se guarda como versión propia")
                .clicked()
            {
                self.chip_editor = Some(crate::chip_editor::ChipEditor::new(self.chip(), false));
            }
            if ui.small_button("✚ Duplicar").on_hover_text("Crear otro chip a partir de este").clicked() {
                self.chip_editor = Some(crate::chip_editor::ChipEditor::new(self.chip(), true));
            }
        });
        let chip = self.chip().clone();
        ui.add_space(2.0);
        let icsp = egui::Button::new(RichText::new("🔌 Ver conexión ICSP").color(Color32::from_rgb(0x24, 0x57, 0xA6))).fill(Color32::WHITE);
        if ui.add_sized([w, 26.0], icsp).on_hover_text("Dónde va cada cable del conector ICSP en este PIC").clicked() {
            self.show_icsp = true;
        }
        ui.add_space(4.0);
        egui::Grid::new("chip_info").num_columns(2).spacing([8.0, 3.0]).striped(true).show(ui, |ui| {
            let row = |ui: &mut egui::Ui, k: &str, v: String| {
                ui.label(RichText::new(k).color(GRAY));
                // Ancho fijo: los valores largos bajan de línea en vez de salirse del panel.
                ui.vertical(|ui| {
                    ui.set_width(172.0);
                    ui.add(egui::Label::new(RichText::new(v).monospace()).wrap());
                });
                ui.end_row();
            };
            row(ui, "ROM", format!("{} palabras", chip.rom_size));
            row(ui, "EEPROM", format!("{} bytes", chip.eeprom_size));
            row(ui, "Núcleo", format!("{} · {}", chip.core_type, chip.family().label()));
            row(ui, "Tipo", if chip.flash { "Flash".into() } else { "OTP / EPROM".to_string() });
            row(ui, "Chip ID", if chip.has_chip_id() { format!("{:04X}", chip.chip_id) } else { "sin ID".into() });
            row(ui, "Encapsulado", if chip.socket == "0pin" { "solo ICSP".into() } else { chip.socket.clone() });
            row(ui, "ICSP", icsp_view::summary(&chip).into());
            let eff = self.s.apply(&chip);
            let mark = |changed: bool| if changed { " (cambiado)" } else { "" };
            row(ui, "Encendido", format!("{}{}", eff.power_sequence, mark(eff.power_sequence != chip.power_sequence)));
            row(
                ui,
                "ProgramDelay",
                format!(
                    "{} ≈ {:.1} ms{}",
                    eff.program_delay,
                    eff.program_delay as f32 * 0.0987,
                    mark(eff.program_delay != chip.program_delay)
                ),
            );
            row(ui, "Fusibles", chip.blank_fuses().iter().map(|f| format!("{f:04X}")).collect::<Vec<_>>().join(" "));
            if chip.cal_word {
                row(ui, "Calibración", "OSCCAL en la última palabra".into());
            }
            if chip.cp_warn {
                row(ui, "Aviso", "protección de código".into());
            }
        });
        ui.add_space(6.0);
        draw_socket(ui, &chip, self.icsp_mode);
        ui.add_space(4.0);
        ui.label(RichText::new(format!("Lista: {}", short(&self.chips_source, 38))).size(11.0).color(GRAY));
    }

    fn memory_view(&mut self, ui: &mut egui::Ui) {
        let chip = self.chip().clone();
        // Si no cabe todo en una fila, rótulos cortos; el archivo y los cambios van siempre debajo.
        let compact = ui.available_width() < 660.0;
        let labels = if compact { ["ROM", "EEPROM", "Config."] } else { ["ROM (programa)", "EEPROM (datos)", "Configuración"] };
        ui.horizontal(|ui| {
            for (t, label) in [Tab::Rom, Tab::Eeprom, Tab::Config].into_iter().zip(labels) {
                ui.selectable_value(&mut self.tab, t, RichText::new(label).size(14.0));
            }
            ui.add_space(12.0);
            self.ro_rw_toggle(ui, compact);
            if ui
                .small_button(if compact { "📝 Editor…" } else { "📝 Editor de código…" })
                .on_hover_text("Tablas de ROM y EEPROM (también con doble clic en el visor)")
                .clicked()
            {
                self.open_code_editor();
            }
        });
        ui.horizontal(|ui| {
            let edits = self.edited_rom.len() + self.edited_ee.len();
            if edits > 0 {
                ui.label(RichText::new(format!("{edits} cambio(s) sin grabar")).color(EDITED))
                    .on_hover_text("Valores cambiados a mano (en naranja). Se graban con Programar o se guardan con Guardar.");
            }
            let f = self.file.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(sin archivo)".into());
            // Se corta por delante: lo que importa es el nombre, al final de la ruta.
            let chars = ((ui.available_width() - 70.0) / 8.0).max(12.0) as usize;
            ui.label(RichText::new("Archivo:").color(GRAY));
            ui.add(egui::Label::new(RichText::new(short(&f, chars)).monospace().color(NAVY)).truncate()).on_hover_text(&f);
        });
        ui.separator();
        match self.tab {
            Tab::Rom => {
                let used = self.image.used_rom_words(&chip);
                ui.label(
                    RichText::new(format!(
                        "{} de {} palabras con datos{}",
                        used,
                        chip.rom_size,
                        if self.edit_hex {
                            " — clic en una palabra para editarla, doble clic para el editor de código"
                        } else {
                            " — doble clic para abrir el editor de código"
                        }
                    ))
                    .color(GRAY),
                );
                let blank = chip.family().word_mask();
                let per = 8;
                let len = self.image.rom.len();
                let rows = len.div_ceil(per);
                let mut clicked = None;
                let mut open_editor = false;
                let mut nav = None;
                let sa = self.follow_cell(ui, egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("rom"), Tab::Rom, per);
                sa.show_rows(ui, 20.0, rows, |ui, range| {
                    self.seen_rows = range.clone();
                    for r in range {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            ui.label(RichText::new(format!("{:04X}:", r * per)).monospace().color(GRAY));
                            for i in r * per..((r + 1) * per).min(len) {
                                let w = self.image.rom[i];
                                let color = if self.edited_rom.contains(&i) {
                                    EDITED
                                } else if w == blank {
                                    GRAY
                                } else {
                                    NAVY
                                };
                                let out = self.mem_cell(ui, Tab::Rom, i, w, 4, color, per);
                                if out.double {
                                    open_editor = true;
                                } else if out.clicked && self.edit_hex {
                                    clicked = Some(i);
                                }
                                if out.nav.is_some() {
                                    nav = out.nav;
                                }
                            }
                        });
                    }
                });
                if let Some(n) = nav {
                    self.finish_cell(n, len);
                }
                if open_editor {
                    // Doble clic: editor de código (como en el programa original).
                    self.edit_cell = None;
                    self.open_code_editor();
                } else if let Some(i) = clicked {
                    self.start_cell(Tab::Rom, i, len);
                }
            }
            Tab::Eeprom => {
                if chip.eeprom_size == 0 {
                    ui.label("Este chip no tiene EEPROM.");
                    return;
                }
                // 16 bytes por fila con su texto necesitan unos 570 px; si no caben, 8 por fila.
                let per = if ui.available_width() < 590.0 { 8 } else { 16 };
                let len = self.image.eeprom.len();
                let rows = len.div_ceil(per);
                let mut clicked = None;
                let mut open_editor = false;
                let mut nav = None;
                let sa = self.follow_cell(ui, egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("ee"), Tab::Eeprom, per);
                sa.show_rows(ui, 20.0, rows, |ui, range| {
                    self.seen_rows = range.clone();
                    for r in range {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            ui.label(RichText::new(format!("{:02X}:", r * per)).monospace().color(GRAY));
                            let mut ascii = String::new();
                            for i in r * per..((r + 1) * per).min(len) {
                                let b = self.image.eeprom[i];
                                ascii.push(if (0x20..0x7F).contains(&b) { b as char } else { '.' });
                                let color = if self.edited_ee.contains(&i) {
                                    EDITED
                                } else if b == 0xFF {
                                    GRAY
                                } else {
                                    NAVY
                                };
                                let out = self.mem_cell(ui, Tab::Eeprom, i, b as u16, 2, color, per);
                                if out.double {
                                    open_editor = true;
                                } else if out.clicked && self.edit_hex {
                                    clicked = Some(i);
                                }
                                if out.nav.is_some() {
                                    nav = out.nav;
                                }
                            }
                            ui.label(RichText::new(ascii).monospace().color(GRAY));
                        });
                    }
                });
                if let Some(n) = nav {
                    self.finish_cell(n, len);
                }
                if open_editor {
                    // Doble clic: editor de código (como en el programa original).
                    self.edit_cell = None;
                    self.open_code_editor();
                } else if let Some(i) = clicked {
                    self.start_cell(Tab::Eeprom, i, len);
                }
            }
            Tab::Config => {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.label(RichText::new("Palabras de fusibles").strong());
                    for (k, f) in self.image.fuses.iter().enumerate() {
                        ui.label(RichText::new(format!("Fusible {}: {f:04X}", k + 1)).monospace().size(15.0).color(NAVY));
                    }
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "ID: {}",
                            self.image.id.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
                        ))
                        .monospace(),
                    );
                    if let Some(c) = self.image.cal {
                        ui.label(RichText::new(format!("Calibración leída: {c:04X}")).monospace());
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new("Significado de los fusibles").strong());
                    ui.label(RichText::new("Pase el ratón por ℹ para un resumen o haga clic para ver toda la información; ⚠ marca opciones que suelen dar problemas.").size(12.0).color(GRAY));
                    egui::Grid::new("fuse_meaning").striped(true).num_columns(4).show(ui, |ui| {
                        for (li, l) in chip.lists.iter().enumerate() {
                            let word = *self.image.fuses.get(l.fuse).unwrap_or(&0xFFFF);
                            let sel = l.selected(word).map(|i| l.options[i].name.clone()).unwrap_or_else(|| "(valor no listado)".into());
                            ui.label(RichText::new(format!("F{}", l.fuse + 1)).color(GRAY));
                            ui.horizontal(|ui| {
                                ui.label(&l.name).on_hover_text(crate::fusehelp::tooltip(&l.name));
                                self.fuse_info_button(ui, li, &l.name);
                            });
                            ui.label(RichText::new(&sel).color(NAVY));
                            match crate::fusehelp::option_warning(&l.name, &sel) {
                                Some(w) => {
                                    ui.label(RichText::new("⚠").color(EDITED)).on_hover_text(w);
                                }
                                None => {
                                    ui.label("");
                                }
                            }
                            ui.end_row();
                        }
                    });
                });
            }
        }
    }

    // ---------- Diálogos ----------

    fn dialogs(&mut self, ctx: &egui::Context) {
        let chip = self.chip().clone();
        if self.show_fuses {
            let mut open = true;
            egui::Window::new("Editar fusibles")
                .open(&mut open)
                .collapsible(false)
                .default_width(470.0)
                .max_height(560.0)
                .show(ctx, |ui| {
                    ui.label(RichText::new(format!("{} — elija cada opción", chip.name)).strong());
                    ui.label(RichText::new("ℹ junto al nombre: qué afecta y para qué sirve (clic para ver más). ⚠ en naranja: opciones que suelen causar fallas.").size(12.0).color(GRAY));
                    // Que los botones de abajo se vean siempre, también en una ventana baja.
                    let list_h = (ctx.screen_rect().height() - 300.0).clamp(140.0, 380.0);
                    egui::ScrollArea::vertical().max_height(list_h).show(ui, |ui| {
                        egui::Grid::new("fuse_edit").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                            for (li, l) in chip.lists.iter().enumerate() {
                                if l.fuse >= self.image.fuses.len() {
                                    continue;
                                }
                                let word = self.image.fuses[l.fuse];
                                let sel = l.selected(word);
                                ui.horizontal(|ui| {
                                    ui.label(format!("{} (F{})", l.name, l.fuse + 1)).on_hover_text(crate::fusehelp::tooltip(&l.name));
                                    self.fuse_info_button(ui, li, &l.name);
                                });
                                let text = sel.map(|i| l.options[i].name.clone()).unwrap_or_else(|| "(otro)".into());
                                egui::ComboBox::from_id_salt(("fl", li)).width(220.0).selected_text(text.clone()).show_ui(ui, |ui| {
                                    for (oi, o) in l.options.iter().enumerate() {
                                        let r = ui.selectable_label(sel == Some(oi), &o.name);
                                        let meaning = crate::fusehelp::option_meaning(&l.name, &o.name);
                                        let warning = crate::fusehelp::option_warning(&l.name, &o.name);
                                        let r = match (meaning, warning) {
                                            (Some(m), Some(w)) => r.on_hover_text(format!("{m}\n⚠ {w}")),
                                            (Some(m), None) => r.on_hover_text(m),
                                            (None, Some(w)) => r.on_hover_text(format!("⚠ {w}")),
                                            (None, None) => r,
                                        };
                                        if r.clicked() {
                                            self.image.fuses[l.fuse] = l.apply(word, oi);
                                            self.fuse_text[l.fuse] = format!("{:04X}", self.image.fuses[l.fuse]);
                                        }
                                    }
                                });
                                ui.end_row();
                                // El aviso va en su propia fila, bajo el desplegable: así el nombre del fusible no
                                // queda centrado en una fila alta, lejos de su desplegable.
                                if let Some(w) = crate::fusehelp::option_warning(&l.name, &text) {
                                    ui.label("");
                                    ui.vertical(|ui| {
                                        ui.set_max_width(260.0);
                                        ui.label(RichText::new(format!("⚠ {w}")).size(11.5).color(EDITED));
                                    });
                                    ui.end_row();
                                }
                            }
                        });
                    });
                    ui.separator();
                    ui.label(RichText::new("Valor de los fusibles (hex)").strong());
                    egui::Grid::new("fuse_hex").num_columns(10).spacing([6.0, 4.0]).show(ui, |ui| {
                        for k in 0..self.image.fuses.len() {
                            if k > 0 && k % 5 == 0 {
                                ui.end_row();
                            }
                            ui.label(format!("F{}", k + 1));
                            if self.fuse_text.len() <= k {
                                self.fuse_text.push(String::new());
                            }
                            let r = ui.add(egui::TextEdit::singleline(&mut self.fuse_text[k]).desired_width(46.0).font(egui::TextStyle::Monospace));
                            if r.changed() {
                                if let Ok(v) = u16::from_str_radix(self.fuse_text[k].trim(), 16) {
                                    self.image.fuses[k] = v & chip.family().word_mask();
                                }
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("ID:");
                        if ui.add(egui::TextEdit::singleline(&mut self.id_text).desired_width(200.0).font(egui::TextStyle::Monospace)).changed() {
                            let bytes: Vec<u8> = self.id_text.split_whitespace().filter_map(|t| u8::from_str_radix(t, 16).ok()).collect();
                            for (i, b) in bytes.iter().enumerate().take(self.image.id.len()) {
                                self.image.id[i] = *b;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Valores en blanco del chip").clicked() {
                            self.image.fuses = chip.blank_fuses();
                            self.sync_fuse_text();
                        }
                        if ui.button("Cerrar").clicked() {
                            self.show_fuses = false;
                        }
                    });
                });
            if !open {
                self.show_fuses = false;
            }
        }
        if self.show_port {
            let mut open = true;
            let mut ping = false;
            egui::Window::new("Puerto serie").open(&mut open).collapsible(false).default_width(520.0).show(ctx, |ui| {
                ui.label("Puerto del programador");
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("ports").width(260.0).selected_text(&self.s.port).show_ui(ui, |ui| {
                        for p in self.ports.clone() {
                            let label = format!("{} — {}", p.name, p.chip);
                            if ui.selectable_label(self.s.port == p.name, label).clicked() {
                                self.s.port = p.name;
                            }
                        }
                    });
                    ui.add(egui::TextEdit::singleline(&mut self.s.port).desired_width(80.0));
                    if ui.button("Buscar").clicked() {
                        self.ports = protocol::list_ports_detailed();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Velocidad");
                    for b in [9600u32, 19200, 38400, 57600] {
                        ui.radio_value(&mut self.s.baud, b, b.to_string());
                    }
                });
                ui.checkbox(&mut self.s.simulate, "Usar programador simulado (sin placa)");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.s.usb_direct, "PL2303 directo por USB (driver propio, sin puerto COM)");
                    if ui.button("Guía del driver propio").clicked() {
                        self.show_driver_guide = true;
                    }
                });
                if self.s.usb_direct {
                    let found = crate::pl2303::list();
                    if found.is_empty() {
                        ui.label(RichText::new("No hay ningún PL2303 con WinUSB: conecte la placa y siga la guía.").color(BAD));
                    }
                    for a in found {
                        ui.label(
                            RichText::new(format!(
                                "USB {:04X}:{:04X}  {}  revisión {} ({:04X})  driver {} {}",
                                a.vid,
                                a.pid,
                                a.product,
                                a.revision(),
                                a.bcd_device,
                                a.driver,
                                if a.ready() { "› listo" } else { "› falta cambiarlo a WinUSB (vea la guía)" }
                            ))
                            .monospace()
                            .color(if a.ready() { OKGREEN } else { BAD }),
                        );
                    }
                }
                if self.ports.is_empty() {
                    ui.label(
                        RichText::new("No se encontraron puertos serie: revise el cable y que el driver del chip USB-serie esté instalado")
                            .color(BAD),
                    );
                }
                ui.separator();
                ui.label(RichText::new("Adaptadores USB-serie conectados").strong());
                for p in &self.ports {
                    let selected = p.name == self.s.port;
                    ui.label(RichText::new(format!("{}  {}  {}", p.name, p.chip, p.description)).monospace().color(if selected {
                        NAVY
                    } else {
                        DARK
                    }));
                    if !p.advice.is_empty() {
                        ui.label(RichText::new(format!("   {}", p.advice)).size(12.0).color(GRAY));
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.add_enabled(self.busy.is_none(), egui::Button::new("Probar conexión")).clicked() {
                        ping = true;
                    }
                    if ui.button("Aceptar").clicked() {
                        self.s.save();
                        self.show_port = false;
                    }
                });
            });
            if ping {
                self.s.save();
                self.start(ctx, Op::Ping);
            }
            if !open {
                self.s.save();
                self.show_port = false;
            }
        }
        if self.show_erase {
            let mut open = true;
            let mut go = None;
            egui::Window::new("Borrar").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.radio_value(&mut self.erase_chip, false, "Comprobar borrado (blank check)");
                ui.radio_value(&mut self.erase_chip, true, "Borrar el chip");
                if !chip.flash {
                    ui.label(RichText::new("Este chip no es Flash: solo se puede comprobar").color(BAD));
                }
                ui.horizontal(|ui| {
                    if ui.button("Aceptar").clicked() {
                        go = Some(if self.erase_chip { Op::Erase } else { Op::Blank });
                    }
                    if ui.button("Cancelar").clicked() {
                        self.show_erase = false;
                    }
                });
            });
            if let Some(op) = go {
                self.show_erase = false;
                self.start(ctx, op);
            }
            if !open {
                self.show_erase = false;
            }
        }
        if self.show_cal {
            let mut open = true;
            let mut go = None;
            egui::Window::new("OSCAL / calibración").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                if !chip.cal_word {
                    ui.label(RichText::new(format!("{} no usa palabra de calibración", chip.name)).color(GRAY));
                }
                if let Some(c) = self.image.cal {
                    ui.label(RichText::new(format!("Último valor leído: {c:04X}")).monospace());
                }
                ui.horizontal(|ui| {
                    ui.label("Valor OSCAL (hex)");
                    ui.add(egui::TextEdit::singleline(&mut self.cal_text).desired_width(60.0).font(egui::TextStyle::Monospace));
                });
                if (0x3400..=0x34FF).contains(&u16::from_str_radix(self.cal_text.trim(), 16).unwrap_or(0)) {
                    ui.label(RichText::new("RETLW (formato correcto)").color(OKGREEN));
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(self.busy.is_none(), egui::Button::new("Leer")).clicked() {
                        go = Some(Op::Info);
                    }
                    if ui.add_enabled(self.busy.is_none() && chip.cal_word, egui::Button::new("Escribir")).clicked() {
                        if let Ok(v) = u16::from_str_radix(self.cal_text.trim(), 16) {
                            go = Some(Op::WriteCal(v));
                        }
                    }
                    if ui.button("Cerrar").clicked() {
                        self.show_cal = false;
                    }
                });
            });
            if let Some(op) = go {
                self.start(ctx, op);
            }
            if !open {
                self.show_cal = false;
            }
        }
        if self.show_chip_list {
            let mut open = true;
            egui::Window::new("Lista de chips").open(&mut open).default_size([520.0, 420.0]).show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    egui::Grid::new("chips").striped(true).num_columns(5).show(ui, |ui| {
                        for h in ["Chip", "ROM", "EEPROM", "Núcleo", "Zócalo"] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for c in &self.chips {
                            ui.label(RichText::new(&c.name).monospace());
                            ui.label(c.rom_size.to_string());
                            ui.label(c.eeprom_size.to_string());
                            ui.label(&c.core_type);
                            ui.label(&c.socket);
                            ui.end_row();
                        }
                    });
                });
            });
            self.show_chip_list = open;
        }
        if self.show_power {
            self.power_dialog(ctx, &chip);
        }
        if let Some((path, report)) = self.fw_report.clone() {
            let mut open = true;
            let mut load = false;
            egui::Window::new("Firmware del programador").open(&mut open).default_width(620.0).show(ctx, |ui| {
                ui.label(RichText::new(path.display().to_string()).monospace().color(NAVY));
                ui.separator();
                for l in &report.lines {
                    let color = if l.contains("ACTIVADA") || l.contains("no reconocido") { BAD } else { DARK };
                    ui.label(RichText::new(l).monospace().size(12.5).color(color));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Abrir para grabarlo en un 16F628A").clicked() {
                        load = true;
                    }
                    if ui.button("Copiar informe").clicked() {
                        ui.ctx().copy_text(report.lines.join("\n"));
                    }
                });
            });
            if load {
                if let Some(i) = self.chips.iter().position(|c| c.name.eq_ignore_ascii_case("16F628A")) {
                    self.select_chip(i);
                    self.load_hex(path.clone());
                    self.push_log(
                        "Firmware abierto para un 16F628A: grábelo con OTRA placa; esta no puede grabar su propio chip".into(),
                        NAVY,
                    );
                } else {
                    self.push_log("La lista de chips no tiene el 16F628A".into(), BAD);
                }
            }
            if !open {
                self.fw_report = None;
            }
        }
        if self.show_driver_guide {
            let mut open = true;
            egui::Window::new("Driver propio para el PL2303").open(&mut open).default_size([620.0, 480.0]).show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.label(RichText::new(crate::pl2303::GUIDE).monospace().size(12.5));
                });
            });
            self.show_driver_guide = open;
        }
        if self.show_notes {
            let mut open = true;
            egui::Window::new("Notas: 16F887, chipdata.cid y velocidad").open(&mut open).default_size([640.0, 520.0]).show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.label(RichText::new(crate::notes::TEXT).monospace().size(12.5));
                });
            });
            self.show_notes = open;
        }
        if self.show_protocol {
            let mut open = true;
            egui::Window::new("Protocolo").open(&mut open).collapsible(false).show(ctx, |ui| {
                ui.label("Protocolo serie P18A del firmware K150 (8N1, reinicio por DTR).");
                ui.label("Al reiniciar la placa envía 'B' y el tipo de firmware (3 = K150).");
                ui.label("Cada operación: 'P' › 'P', configurar chip (3) › 'I', voltajes (4) › 'V',");
                ui.label("comando, voltajes apagados (5) › 'v' y salir (1) › 'Q'.");
                ui.label(format!("Programador elegido: {}  •  {} a {} baudios", self.s.programmer, self.s.port, self.s.baud));
            });
            self.show_protocol = open;
        }
        if self.show_about {
            let mut open = true;
            egui::Window::new("Acerca de").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label(RichText::new(format!("PicBrnCraft {}", env!("CARGO_PKG_VERSION"))).size(20.0).strong());
                ui.label("Programador de microcontroladores PIC para placas K150 y compatibles.");
                ui.label("Habla directo con la placa (protocolo P18A); no necesita MicroBrn.");
                ui.label(format!("Lista de chips propia: {}", crate::chipdb::own_db_path().display()));
                ui.label("También se usa desde la línea de comandos: PicBrnCraft cli help");
            });
            self.show_about = open;
        }
    }

    /// Secuencia de encendido, ProgramDelay y prueba de voltajes sin chip.
    fn power_dialog(&mut self, ctx: &egui::Context, chip: &Chip) {
        let mut open = true;
        let mut go = None;
        egui::Window::new("Voltajes y tiempos").open(&mut open).collapsible(false).default_width(480.0).show(ctx, |ui| {
            ui.label(
                RichText::new(format!("{}: del chip {} y ProgramDelay {}", chip.name, chip.power_sequence, chip.program_delay)).strong(),
            );
            ui.label("Los cambios valen para este chip y esta sesión; chipdata.cid no se toca.");
            ui.add_space(4.0);
            let from_chip = format!("Del chip ({})", chip.power_sequence);
            let current = if self.s.power_override.is_empty() { from_chip.clone() } else { self.s.power_override.clone() };
            ui.horizontal(|ui| {
                ui.label("Secuencia de encendido");
                egui::ComboBox::from_id_salt("power").width(250.0).selected_text(current).show_ui(ui, |ui| {
                    if ui.selectable_label(self.s.power_override.is_empty(), &from_chip).clicked() {
                        self.s.power_override = String::new();
                    }
                    for (name, what) in [
                        ("Vcc", "solo VCC"),
                        ("VccVpp1", "VCC, 8,2 ms, VPP1"),
                        ("VccVpp2", "VCC, 8,2 ms, VPP2"),
                        ("Vpp1Vcc", "VPP1, 8,2 ms, VCC (VPP primero)"),
                        ("Vpp2Vcc", "VPP2, 8,2 ms, VCC (VPP primero)"),
                        ("VccFastVpp1", "VCC, 16 µs, VPP1"),
                        ("VccFastVpp2", "VCC, 16 µs, VPP2"),
                        ("Vpp1FastVcc", "VPP1, 16 µs, VCC"),
                        ("Vpp2FastVcc", "VPP2, 16 µs, VCC"),
                    ] {
                        if ui.selectable_label(self.s.power_override == name, format!("{name} — {what}")).clicked() {
                            self.s.power_override = name.to_string();
                        }
                    }
                });
            });
            ui.label(
                RichText::new("VPP1 = pin 1 del zócalo (MCLR de 28/40 pines). VPP2 = MCLR de los chips de 8/14/18 pines (inferido).")
                    .color(GRAY)
                    .size(12.0),
            );
            ui.horizontal(|ui| {
                ui.label("ProgramDelay");
                let mut d = if self.s.delay_override > 0 { self.s.delay_override } else { chip.program_delay };
                if ui.add(egui::DragValue::new(&mut d).range(1..=255)).changed() {
                    self.s.delay_override = if d == chip.program_delay { 0 } else { d };
                }
                ui.label(format!("≈ {:.1} ms por escritura (unidad ≈ 0,1 ms)", d as f32 * 0.0987));
                if ui.button("Del chip").clicked() {
                    self.s.delay_override = 0;
                }
            });
            ui.separator();
            ui.label(RichText::new("Prueba de voltajes").strong());
            ui.label(
                RichText::new("SAQUE EL CHIP DEL ZÓCALO. Enciende VCC y VPP con la secuencia elegida y los deja encendidos para medirlos.")
                    .color(BAD),
            );
            ui.horizontal(|ui| {
                ui.label("Segundos");
                ui.add(egui::DragValue::new(&mut self.s.vtest_secs).range(1..=120));
                if ui.add_enabled(self.busy.is_none(), egui::Button::new("Encender y medir")).clicked() {
                    go = Some(Op::VoltageTest(self.s.vtest_secs));
                }
            });
            ui.add_space(4.0);
            if ui.button("Cerrar").clicked() {
                self.show_power = false;
            }
        });
        if let Some(op) = go {
            self.start(ctx, op);
        }
        if !open {
            self.show_power = false;
        }
    }

    fn take_screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = self.shot.as_mut() else { return };
        ctx.request_repaint();
        shot.frames += 1;
        // PICBRNCRAFT_SIZE=900x600: tamaño de la ventana solo para la captura (no se guarda).
        if shot.frames == 5 {
            let size = std::env::var("PICBRNCRAFT_SIZE").unwrap_or_default();
            if let Some((Ok(w), Ok(h))) = size.split_once('x').map(|(w, h)| (w.parse(), h.parse())) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(w, h)));
            }
        }
        if shot.frames >= 120 && !shot.requested {
            shot.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let images: Vec<Arc<egui::ColorImage>> = ctx.input(|i| {
            i.events.iter().filter_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }).collect()
        });
        if let Some(img) = images.first() {
            let [w, h] = img.size;
            let mut buf = Vec::with_capacity(w * h * 4);
            for p in &img.pixels {
                buf.extend_from_slice(&p.to_array());
            }
            if let Some(dir) = shot.path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            match image::save_buffer(&shot.path, &buf, w as u32, h as u32, image::ExtendedColorType::Rgba8) {
                Ok(()) => eprintln!("Captura guardada en {}", shot.path.display()),
                Err(e) => eprintln!("No se pudo guardar la captura: {e}"),
            }
            std::process::exit(0);
        }
        if shot.frames > 900 {
            eprintln!("No llegó la captura");
            std::process::exit(2);
        }
    }
}

impl eframe::App for App {
    /// PICBRNCRAFT_CLICK="x,y;=texto;<3": clics, texto escrito y retrocesos simulados dentro de
    /// una captura, uno cada 10 cuadros.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        let Some(shot) = &self.shot else { return };
        let Ok(list) = std::env::var("PICBRNCRAFT_CLICK") else { return };
        // El ratón y el teclado reales no intervienen en la prueba.
        raw.events.retain(|e| {
            use egui::Event::*;
            !matches!(e, PointerMoved(_) | PointerButton { .. } | PointerGone | Text(_) | Key { .. } | MouseWheel { .. })
        });
        for (n, part) in list.split(';').enumerate() {
            let start = 20 + 10 * n as u32;
            if let Some(text) = part.strip_prefix('=') {
                if shot.frames == start {
                    raw.events.push(egui::Event::Text(text.into()));
                }
                continue;
            }
            if let Some(count) = part.strip_prefix('<') {
                if shot.frames == start {
                    for _ in 0..count.parse().unwrap_or(1) {
                        raw.events.push(egui::Event::Key {
                            key: egui::Key::Backspace,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: Default::default(),
                        });
                    }
                }
                continue;
            }
            let Some((Ok(x), Ok(y))) = part.split_once(',').map(|(x, y)| (x.trim().parse(), y.trim().parse())) else { continue };
            let pos = egui::pos2(x, y);
            let button =
                |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            match shot.frames.checked_sub(start) {
                Some(0) => raw.events.push(egui::Event::PointerMoved(pos)),
                Some(1) => raw.events.push(button(true)),
                Some(2) => raw.events.push(button(false)),
                _ => {}
            }
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // con dos cuadros dibujados la ventana ya se ve: el splash puede cerrarse
        if self.frames < 3 {
            self.frames += 1;
            if self.frames == 3 {
                crate::splash::ready();
            }
            ctx.request_repaint();
        }
        self.poll();
        self.auto_reload();
        if self.busy.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        self.poll_presence(ctx);
        self.poll_driver_install();
        if self.driver_rx.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        egui::TopBottomPanel::top("menu").frame(egui::Frame::new().fill(SILVER).inner_margin(4.0)).show(ctx, |ui| {
            self.menu(ui, ctx);
        });
        egui::TopBottomPanel::top("indicators")
            .frame(egui::Frame::new().fill(SILVER).inner_margin(egui::Margin::symmetric(6, 4)))
            .show(ctx, |ui| self.indicators(ui, ctx));
        egui::TopBottomPanel::bottom("status").frame(egui::Frame::new().fill(SILVER).inner_margin(egui::Margin::symmetric(8, 4))).show(
            ctx,
            |ui| {
                ui.horizontal(|ui| {
                    let port_txt = if self.s.simulate {
                        "SIMULADOR".to_string()
                    } else if self.s.usb_direct {
                        "USB PL2303".to_string()
                    } else {
                        self.s.port.clone()
                    };
                    let r = ui.add(
                        egui::Label::new(RichText::new(format!(" {port_txt} ")).monospace().background_color(PANEL))
                            .sense(egui::Sense::click()),
                    );
                    if r.on_hover_text("Doble clic para cambiar el puerto").double_clicked() {
                        self.ports = protocol::list_ports_detailed();
                        self.show_port = true;
                    }
                    ui.label(RichText::new(format!(" {} ", self.s.programmer)).monospace().background_color(PANEL));
                    ui.label(RichText::new(if self.icsp_mode { " ICSP " } else { " ZÓCALO " }).monospace().background_color(PANEL));
                    let bar = (ui.available_width() * 0.25).clamp(100.0, 220.0);
                    ui.add(egui::ProgressBar::new(self.progress).desired_width(bar).show_percentage());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(&self.last_time).monospace().color(GRAY));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(&self.status).monospace().color(DARK)).truncate());
                        });
                    });
                });
            },
        );
        egui::SidePanel::left("buttons").exact_width(140.0).resizable(false).frame(egui::Frame::new().fill(PANEL).inner_margin(6.0)).show(
            ctx,
            |ui| {
                // Con la ventana baja los últimos botones no caben: se llega a ellos desplazando.
                egui::ScrollArea::vertical().id_salt("buttons_scroll").show(ui, |ui| self.buttons(ui, ctx));
            },
        );
        egui::SidePanel::right("chip").exact_width(290.0).resizable(false).frame(egui::Frame::new().fill(SILVER).inner_margin(8.0)).show(
            ctx,
            |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.chip_panel(ui));
            },
        );
        // El registro va después de los laterales: así queda solo en el centro y no los recorta.
        egui::TopBottomPanel::bottom("log")
            .resizable(true)
            .default_height(120.0)
            // Que el registro no deje sin sitio al visor cuando la ventana es baja.
            .max_height((ctx.screen_rect().height() * 0.3).max(90.0))
            .frame(egui::Frame::new().fill(Color32::WHITE).inner_margin(6.0).stroke(Stroke::new(1.0_f32, GRAY)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                    for (t, c) in &self.log {
                        ui.label(RichText::new(t).monospace().size(12.5).color(*c));
                    }
                });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(0xF4, 0xF4, 0xEE)).inner_margin(8.0))
            .show(ctx, |ui| self.memory_view(ui));
        self.dialogs(ctx);
        self.driver_confirm_window(ctx);
        self.chip_editor_window(ctx);
        self.wizard_window(ctx);
        self.code_editor_window(ctx);
        self.fuse_info_window(ctx);
        self.icsp_window(ctx);
        self.take_screenshot(ctx);
    }
}

fn short(s: &str, n: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    if c.len() <= n {
        s.to_string()
    } else {
        format!("…{}", c[c.len() - n..].iter().collect::<String>())
    }
}

fn setup_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::light();
    v.panel_fill = SILVER;
    v.window_fill = Color32::from_rgb(0xE8, 0xE6, 0xE0);
    v.extreme_bg_color = Color32::WHITE;
    v.widgets.inactive.weak_bg_fill = SILVER;
    v.widgets.inactive.bg_fill = SILVER;
    v.selection.bg_fill = Color32::from_rgb(0x30, 0x50, 0xA0);
    // Texto blanco sobre lo seleccionado (pestañas, chip elegido), para que se lea.
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    ctx.set_visuals(v);
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(6.0, 5.0);
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    for f in style.text_styles.values_mut() {
        f.size += 1.0;
    }
    ctx.set_style(style);
}

/// Dibuja el zócalo ZIF de 40 pines con el chip colocado, o el conector ICSP.
fn draw_socket(ui: &mut egui::Ui, chip: &Chip, icsp: bool) {
    let w = ui.available_width().min(270.0);
    // El alto se adapta al espacio libre para que el zócalo se vea entero.
    let h = (ui.available_height() - 4.0).clamp(280.0, 360.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6.0, Color32::from_rgb(0x1E, 0x5A, 0x32));
    let pin1 = chip.socket_pin1();
    if icsp || chip.icsp_only || pin1.is_none() {
        icsp_view::draw_connector(&p, rect, chip);
        if chip.icsp_only {
            p.text(
                rect.center_bottom() - Vec2::new(0.0, 16.0),
                egui::Align2::CENTER_CENTER,
                "Este chip solo se programa por ICSP",
                egui::FontId::proportional(12.0),
                Color32::from_rgb(0xFF, 0xE0, 0x80),
            );
        }
        return;
    }
    // Zócalo ZIF visto desde arriba: 20 ranuras por lado y el chip encima de las suyas.
    let pin1 = pin1.unwrap();
    let pins = chip.pins().max(8);
    let rows = pins / 2;
    let first = pin1 - 1;

    let yellow = Color32::from_rgb(0xFF, 0xD8, 0x30);
    let metal = Color32::from_rgb(0xD8, 0xDC, 0xE0);
    let cx = rect.center().x;
    let top = rect.top() + 40.0;
    let pitch = (h - 72.0) / 20.0;
    let row_y = |i: u32| top + pitch * (i as f32 + 0.5);
    let half = 50.0; // del centro a cada fila de ranuras
    let (lx, rx) = (cx - half, cx + half);

    p.text(
        egui::pos2(cx, rect.top() + 13.0),
        egui::Align2::CENTER_CENTER,
        "Zócalo ZIF 40 pines",
        egui::FontId::proportional(13.0),
        Color32::WHITE,
    );

    // Cuerpo del zócalo, canal central y palanca.
    let body = egui::Rect::from_min_max(egui::pos2(lx - 22.0, top - 12.0), egui::pos2(rx + 22.0, top + pitch * 20.0 + 8.0));
    p.rect_filled(body, 8.0, Color32::from_rgb(0x00, 0x80, 0x80));
    p.rect_filled(
        egui::Rect::from_min_max(egui::pos2(lx + 12.0, top - 4.0), egui::pos2(rx - 12.0, top + pitch * 20.0)),
        2.0,
        Color32::from_rgb(0x00, 0x5C, 0x5C),
    );
    let knob = egui::pos2(body.left() - 9.0, body.top() - 4.0);
    p.line_segment([egui::pos2(body.left() + 2.0, body.top() + 22.0), knob], Stroke::new(4.0_f32, metal));
    p.circle_filled(knob, 5.5, metal);

    // Ranuras: todas visibles, las vacías apagadas.
    for i in 0..20u32 {
        for x in [lx, rx] {
            let slot = egui::Rect::from_center_size(egui::pos2(x, row_y(i)), Vec2::new(14.0, pitch - 4.0));
            p.rect_filled(slot, 1.5, Color32::from_rgb(0x00, 0x34, 0x34));
            p.rect_stroke(slot, 1.5, Stroke::new(1.0_f32, Color32::from_rgb(0x70, 0xC8, 0xC8)), egui::StrokeKind::Inside);
        }
    }

    // Chip: patas metálicas dentro de sus ranuras y cuerpo negro encima.
    let narrow = pins < 28 || (pins == 28 && !chip.socket.contains('W'));
    let chip_half = if narrow { half - 20.0 } else { half - 11.0 };
    for i in first..first + rows {
        let y = row_y(i);
        for (slot_x, edge_x) in [(lx, cx - chip_half), (rx, cx + chip_half)] {
            let leg = egui::Rect::from_two_pos(egui::pos2(slot_x - 4.0 * (cx - slot_x).signum(), y - 2.5), egui::pos2(edge_x, y + 2.5));
            p.rect_filled(leg, 1.0, metal);
        }
    }
    let chip_rect = egui::Rect::from_min_max(
        egui::pos2(cx - chip_half, top + pitch * first as f32 + 1.0),
        egui::pos2(cx + chip_half, top + pitch * (first + rows) as f32 - 1.0),
    );
    p.rect_filled(chip_rect, 3.0, Color32::from_rgb(0x16, 0x16, 0x18));
    p.rect_stroke(chip_rect, 3.0, Stroke::new(1.0_f32, Color32::from_gray(120)), egui::StrokeKind::Outside);
    // Muesca (indica la cabecera del chip) y punto del pin 1.
    p.circle_filled(chip_rect.center_top() + Vec2::new(0.0, 1.0), 6.0, Color32::from_gray(95));
    p.circle_filled(egui::pos2(chip_rect.left() + 8.0, row_y(first)), 4.0, yellow);

    // Nombre del chip.
    p.text(chip_rect.center(), egui::Align2::CENTER_CENTER, &chip.name, egui::FontId::monospace(13.0), Color32::WHITE);

    // Números del zócalo: solo los que ayudan a ubicar el chip.
    let last = first + rows - 1;
    for i in 0..20u32 {
        let mine = i == first || i == last;
        if !(mine || i == 0 || i == 19) {
            continue;
        }
        let color = if i == first {
            yellow
        } else if mine {
            Color32::WHITE
        } else {
            Color32::from_gray(150)
        };
        let font = egui::FontId::monospace(if mine { 12.0 } else { 10.0 });
        p.text(egui::pos2(body.left() - 6.0, row_y(i)), egui::Align2::RIGHT_CENTER, (i + 1).to_string(), font.clone(), color);
        p.text(egui::pos2(body.right() + 6.0, row_y(i)), egui::Align2::LEFT_CENTER, (40 - i).to_string(), font, color);
    }

    // Flecha "PIN 1" a la altura donde va el pin 1 del chip.
    let tip = egui::pos2(body.left() - 22.0, row_y(first));
    p.add(egui::Shape::convex_polygon(vec![tip, tip + Vec2::new(-10.0, -6.0), tip + Vec2::new(-10.0, 6.0)], yellow, Stroke::NONE));
    p.text(tip + Vec2::new(-13.0, 0.0), egui::Align2::RIGHT_CENTER, "PIN 1", egui::FontId::proportional(11.0), yellow);

    p.text(
        egui::pos2(cx, rect.bottom() - 12.0),
        egui::Align2::CENTER_CENTER,
        format!("Pin 1 del chip en el pin {pin1} del zócalo"),
        egui::FontId::proportional(12.0),
        yellow,
    );
}
