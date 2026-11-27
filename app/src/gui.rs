//! Ventana principal: botones a la izquierda como el original (Programar, Leer,
//! Verificar, Blank, Cargar, Guardar, CALIB, Fusibles, Recargar, Fusionar),
//! vista de memoria al centro, selector de chip y zócalo a la derecha.

use crate::chipdb::{self, Chip, CoreFamily};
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

const SILVER: Color32 = Color32::from_rgb(0xD4, 0xD0, 0xC8);
const PANEL: Color32 = Color32::from_rgb(0xC0, 0xC0, 0xC0);
const NAVY: Color32 = Color32::from_rgb(0x00, 0x00, 0x80);
const DARK: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);
const GRAY: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
const OKGREEN: Color32 = Color32::from_rgb(0x00, 0x70, 0x20);
const BAD: Color32 = Color32::from_rgb(0xB0, 0x10, 0x10);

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
    s: Settings,
    chips: Vec<Chip>,
    chips_source: String,
    chip_idx: usize,
    chip_filter: String,
    only_included: bool,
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
    edit_hex: bool,
    edit_cell: Option<(Tab, usize, String)>,
    fuse_text: Vec<String>,
    id_text: String,
    last_time: String,
    icsp_mode: bool,
    shot: Option<Shot>,
    last_check: Instant,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>) -> App {
        setup_style(&cc.egui_ctx);
        let s = Settings::load();
        let (chips, source) = crate::cli::load_chips(None, &s);
        let chip_idx = chips.iter().position(|c| c.name.eq_ignore_ascii_case(&s.chip)).unwrap_or_else(|| {
            chips.iter().position(|c| c.name == "16F887").unwrap_or(0)
        });
        let image = Image::blank(&chips[chip_idx]);
        let sim = Arc::new(Mutex::new(SimChip::default()));
        {
            let c = &chips[chip_idx];
            sim.lock().unwrap().insert_blank(c.chip_id, c.family().word_mask());
        }
        let mut app = App {
            s,
            chips,
            chips_source: source.clone(),
            chip_idx,
            chip_filter: String::new(),
            only_included: false,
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
            edit_hex: false,
            edit_cell: None,
            fuse_text: vec![],
            id_text: String::new(),
            last_time: String::new(),
            icsp_mode: false,
            shot: screenshot.map(|path| Shot { path, frames: 0, requested: false }),
            last_check: Instant::now(),
        };
        app.push_log(format!("PicBrnCraft {}: {} chips de la {source}", env!("CARGO_PKG_VERSION"), app.chips.len()), DARK);
        if app.s.simulate {
            app.push_log("Modo simulador activo: no se usa la placa real".into(), NAVY);
        }
        app.sync_fuse_text();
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
        } else {
            self.image = Image::blank(&chip);
        }
        self.sync_fuse_text();
        self.push_log(format!("Chip seleccionado: {}", chip.description()), DARK);
        if chip.is_16f88x() {
            self.push_log("16F88x: el firmware P18A no graba CONFIG2 (0x2008). Ver Ayuda → Notas 16F887".into(), BAD);
        }
    }

    fn load_hex(&mut self, path: PathBuf) {
        let chip = self.chip().clone();
        match hexfile::load_file(&chip, &path) {
            Ok((img, rep, map)) => {
                self.image = img;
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
                    self.push_log(
                        format!("El HEX trae CONFIG2 (0x2008) = {c2:04X}: el firmware P18A no la graba; queda en 3FFF"),
                        color,
                    );
                }
                self.s.push_recent(&path.display().to_string());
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
        let name = op.name().to_string();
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
                    match res {
                        Ok(out) => {
                            self.status = out.message.clone();
                            self.progress = 1.0;
                            self.push_log(format!("{name}: {} ({secs:.1} s)", out.message), OKGREEN);
                            if let Some(img) = out.image {
                                self.image = img;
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
                ui.checkbox(&mut self.edit_hex, "Editar código HEX");
                if ui.button("Editar fusibles...").clicked() {
                    ui.close_menu();
                    self.sync_fuse_text();
                    self.show_fuses = true;
                }
                if ui.button("Ver lista de chips").clicked() {
                    ui.close_menu();
                    self.show_chip_list = true;
                }
                ui.separator();
                let mut changed = false;
                changed |= ui.checkbox(&mut self.s.erase_first, "Borrar antes de programar").changed();
                changed |= ui.checkbox(&mut self.s.verify_after, "Verificar después de programar").changed();
                changed |= ui.checkbox(&mut self.s.ignore_blank, "Ignorar blank check").changed();
                changed |= ui.checkbox(&mut self.s.keep_cal, "Conservar calibración original (OSCCAL)").changed();
                changed |= ui.checkbox(&mut self.s.auto_reload, "Recargar el archivo si cambia").changed();
                changed |= ui.checkbox(&mut self.s.save_full, "Guardar también las zonas en blanco").changed();
                ui.checkbox(&mut self.icsp_mode, "Modo ICSP");
                if changed {
                    self.s.save();
                }
            });
            ui.menu_button("Ayuda", |ui| {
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
            let b = egui::Button::new(
                RichText::new(format!("{icon}  {text}")).size(15.0).color(if enabled { color } else { GRAY }),
            )
            .min_size(size)
            .fill(SILVER)
            .stroke(Stroke::new(1.0_f32, GRAY));
            ui.add_enabled(enabled, b).on_hover_text(hint).clicked()
        };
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
        if self.busy.is_some() {
            ui.add_space(8.0);
            ui.spinner();
        }
    }

    fn chip_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.label(RichText::new("Selector de chip").strong());
        let current = self.chip().name.clone();
        let mut pick = None;
        egui::ComboBox::from_id_salt("chip_select")
            .width(ui.available_width() - 4.0)
            .height(420.0)
            .selected_text(RichText::new(&current).monospace().size(15.0))
            .show_ui(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.chip_filter).hint_text("buscar (ej. 16F88)"));
                ui.checkbox(&mut self.only_included, "Solo marcados INCLUDE=Y");
                let f = self.chip_filter.to_ascii_uppercase();
                for (i, c) in self.chips.iter().enumerate() {
                    if (!f.is_empty() && !c.name.to_ascii_uppercase().contains(&f)) || (self.only_included && !c.include) {
                        continue;
                    }
                    if ui.selectable_label(i == self.chip_idx, RichText::new(&c.name).monospace()).clicked() {
                        pick = Some(i);
                    }
                }
            });
        if let Some(i) = pick {
            self.select_chip(i);
        }
        let chip = self.chip().clone();
        ui.add_space(6.0);
        egui::Grid::new("chip_info").num_columns(2).spacing([8.0, 3.0]).striped(true).show(ui, |ui| {
            let row = |ui: &mut egui::Ui, k: &str, v: String| {
                ui.label(RichText::new(k).color(GRAY));
                ui.label(RichText::new(v).monospace());
                ui.end_row();
            };
            row(ui, "ROM", format!("{} palabras", chip.rom_size));
            row(ui, "EEPROM", format!("{} bytes", chip.eeprom_size));
            row(ui, "Núcleo", format!("{} ({})", chip.core_type, chip.family().label()));
            row(ui, "Tipo", if chip.flash { "Flash".into() } else { "OTP / EPROM".to_string() });
            row(ui, "Chip ID", if chip.has_chip_id() { format!("{:04X}", chip.chip_id) } else { "sin ID".into() });
            row(ui, "Encapsulado", if chip.socket == "0pin" { "solo ICSP".into() } else { chip.socket.clone() });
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
        ui.horizontal(|ui| {
            for (t, label) in [(Tab::Rom, "ROM (programa)"), (Tab::Eeprom, "EEPROM (datos)"), (Tab::Config, "Configuración")] {
                ui.selectable_value(&mut self.tab, t, RichText::new(label).size(14.0));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let f = self.file.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(sin archivo)".into());
                ui.label(RichText::new(short(&f, 60)).monospace().color(NAVY));
            });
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
                        if self.edit_hex { " — clic en una palabra para editarla" } else { "" }
                    ))
                    .color(GRAY),
                );
                let blank = chip.family().word_mask();
                let per = 8;
                let rows = self.image.rom.len().div_ceil(per);
                let mut clicked = None;
                egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("rom").show_rows(
                    ui,
                    18.0,
                    rows,
                    |ui, range| {
                        for r in range {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                ui.label(RichText::new(format!("{:04X}:", r * per)).monospace().color(GRAY));
                                for i in r * per..((r + 1) * per).min(self.image.rom.len()) {
                                    let w = self.image.rom[i];
                                    let color = if w == blank { GRAY } else { NAVY };
                                    let resp = ui.add(
                                        egui::Label::new(RichText::new(format!("{w:04X}")).monospace().size(14.0).color(color))
                                            .sense(egui::Sense::click()),
                                    );
                                    if resp.clicked() && self.edit_hex {
                                        clicked = Some(i);
                                    }
                                }
                            });
                        }
                    },
                );
                if let Some(i) = clicked {
                    self.edit_cell = Some((Tab::Rom, i, format!("{:04X}", self.image.rom[i])));
                }
            }
            Tab::Eeprom => {
                if chip.eeprom_size == 0 {
                    ui.label("Este chip no tiene EEPROM.");
                    return;
                }
                let per = 16;
                let rows = self.image.eeprom.len().div_ceil(per);
                let mut clicked = None;
                egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("ee").show_rows(ui, 18.0, rows, |ui, range| {
                    for r in range {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            ui.label(RichText::new(format!("{:02X}:", r * per)).monospace().color(GRAY));
                            let mut ascii = String::new();
                            for i in r * per..((r + 1) * per).min(self.image.eeprom.len()) {
                                let b = self.image.eeprom[i];
                                ascii.push(if (0x20..0x7F).contains(&b) { b as char } else { '.' });
                                let resp = ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("{b:02X}")).monospace().size(14.0).color(if b == 0xFF { GRAY } else { NAVY }),
                                    )
                                    .sense(egui::Sense::click()),
                                );
                                if resp.clicked() && self.edit_hex {
                                    clicked = Some(i);
                                }
                            }
                            ui.label(RichText::new(ascii).monospace().color(GRAY));
                        });
                    }
                });
                if let Some(i) = clicked {
                    self.edit_cell = Some((Tab::Eeprom, i, format!("{:02X}", self.image.eeprom[i])));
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
                    egui::Grid::new("fuse_meaning").striped(true).num_columns(3).show(ui, |ui| {
                        for l in &chip.lists {
                            let word = *self.image.fuses.get(l.fuse).unwrap_or(&0xFFFF);
                            let sel = l.selected(word).map(|i| l.options[i].name.clone()).unwrap_or_else(|| "(valor no listado)".into());
                            ui.label(RichText::new(format!("F{}", l.fuse + 1)).color(GRAY));
                            ui.label(&l.name);
                            ui.label(RichText::new(sel).color(NAVY));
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
                    egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                        egui::Grid::new("fuse_edit").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                            for (li, l) in chip.lists.iter().enumerate() {
                                if l.fuse >= self.image.fuses.len() {
                                    continue;
                                }
                                let word = self.image.fuses[l.fuse];
                                let sel = l.selected(word);
                                ui.label(format!("{} (F{})", l.name, l.fuse + 1));
                                let text = sel.map(|i| l.options[i].name.clone()).unwrap_or_else(|| "(otro)".into());
                                egui::ComboBox::from_id_salt(("fl", li)).width(220.0).selected_text(text).show_ui(ui, |ui| {
                                    for (oi, o) in l.options.iter().enumerate() {
                                        if ui.selectable_label(sel == Some(oi), &o.name).clicked() {
                                            self.image.fuses[l.fuse] = l.apply(word, oi);
                                            self.fuse_text[l.fuse] = format!("{:04X}", self.image.fuses[l.fuse]);
                                        }
                                    }
                                });
                                ui.end_row();
                            }
                        });
                    });
                    ui.separator();
                    ui.label(RichText::new("Valor de los fusibles (hex)").strong());
                    ui.horizontal_wrapped(|ui| {
                        for k in 0..self.image.fuses.len() {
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
                        ui.label(
                            RichText::new("No hay ningún PL2303 con WinUSB: conecte la placa y siga la guía.").color(BAD),
                        );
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
                                if a.ready() { "→ listo" } else { "→ falta cambiarlo a WinUSB (vea la guía)" }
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
                    ui.label(
                        RichText::new(format!("{}  {}  {}", p.name, p.chip, p.description))
                            .monospace()
                            .color(if selected { NAVY } else { DARK }),
                    );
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
        if let Some((tab, i, mut text)) = self.edit_cell.take() {
            let mut keep = true;
            egui::Window::new("Editar valor").collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label(format!("{} dirección {:04X}", if tab == Tab::Rom { "ROM" } else { "EEPROM" }, i));
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(70.0).font(egui::TextStyle::Monospace));
                r.request_focus();
                ui.horizontal(|ui| {
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.button("Aceptar").clicked() || enter {
                        if let Ok(v) = u16::from_str_radix(text.trim(), 16) {
                            match tab {
                                Tab::Rom => self.image.rom[i] = v & chip.family().word_mask(),
                                _ => self.image.eeprom[i] = v as u8,
                            }
                        }
                        keep = false;
                    }
                    if ui.button("Cancelar").clicked() {
                        keep = false;
                    }
                });
            });
            if keep {
                self.edit_cell = Some((tab, i, text));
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
                    self.push_log("Firmware abierto para un 16F628A: grábelo con OTRA placa; esta no puede grabar su propio chip".into(), NAVY);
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
            egui::Window::new("Notas: 16F887, chipdata.cid y velocidad")
                .open(&mut open)
                .default_size([640.0, 520.0])
                .show(ctx, |ui| {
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
                ui.label("Cada operación: 'P' → 'P', configurar chip (3) → 'I', voltajes (4) → 'V',");
                ui.label("comando, voltajes apagados (5) → 'v' y salir (1) → 'Q'.");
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
                RichText::new(format!(
                    "{}: del chip {} y ProgramDelay {}",
                    chip.name, chip.power_sequence, chip.program_delay
                ))
                .strong(),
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
                RichText::new(
                    "SAQUE EL CHIP DEL ZÓCALO. Enciende VCC y VPP con la secuencia elegida y los deja encendidos para medirlos.",
                )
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
        if shot.frames >= 120 && !shot.requested {
            shot.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let images: Vec<Arc<egui::ColorImage>> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None })
                .collect()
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
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        self.auto_reload();
        if self.busy.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        egui::TopBottomPanel::top("menu").frame(egui::Frame::new().fill(SILVER).inner_margin(4.0)).show(ctx, |ui| {
            self.menu(ui, ctx);
        });
        egui::TopBottomPanel::bottom("status")
            .frame(egui::Frame::new().fill(SILVER).inner_margin(egui::Margin::symmetric(8, 4)))
            .show(ctx, |ui| {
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
                    ui.label(
                        RichText::new(if self.icsp_mode { " ICSP " } else { " ZÓCALO " }).monospace().background_color(PANEL),
                    );
                    ui.add(egui::ProgressBar::new(self.progress).desired_width(220.0).show_percentage());
                    ui.label(RichText::new(&self.status).monospace().color(DARK));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(&self.last_time).monospace().color(GRAY));
                    });
                });
            });
        egui::TopBottomPanel::bottom("log")
            .resizable(true)
            .default_height(120.0)
            .frame(egui::Frame::new().fill(Color32::WHITE).inner_margin(6.0).stroke(Stroke::new(1.0_f32, GRAY)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                    for (t, c) in &self.log {
                        ui.label(RichText::new(t).monospace().size(12.5).color(*c));
                    }
                });
            });
        egui::SidePanel::left("buttons")
            .exact_width(140.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(PANEL).inner_margin(6.0))
            .show(ctx, |ui| self.buttons(ui, ctx));
        egui::SidePanel::right("chip")
            .exact_width(290.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(SILVER).inner_margin(8.0))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.chip_panel(ui));
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(0xF4, 0xF4, 0xEE)).inner_margin(8.0))
            .show(ctx, |ui| self.memory_view(ui));
        self.dialogs(ctx);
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
    ctx.set_visuals(v);
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(6.0, 5.0);
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    for (_, f) in style.text_styles.iter_mut() {
        f.size += 1.0;
    }
    ctx.set_style(style);
}

/// Dibuja el zócalo ZIF de 40 pines con el chip colocado, o el conector ICSP.
fn draw_socket(ui: &mut egui::Ui, chip: &Chip, icsp: bool) {
    let w = ui.available_width().min(270.0);
    let h = 330.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6.0, Color32::from_rgb(0x1E, 0x5A, 0x32));
    let pin1 = chip.socket_pin1();
    if icsp || chip.icsp_only || pin1.is_none() {
        let names = ["VPP/MCLR", "VDD (+5V)", "VSS (GND)", "PGD (datos)", "PGC (reloj)", "PGM/LVP"];
        p.text(rect.center_top() + Vec2::new(0.0, 18.0), egui::Align2::CENTER_CENTER, "Conector ICSP", egui::FontId::proportional(16.0), Color32::WHITE);
        for (i, n) in names.iter().enumerate() {
            let y = rect.top() + 60.0 + i as f32 * 38.0;
            let c = egui::pos2(rect.left() + 40.0, y);
            p.rect_filled(egui::Rect::from_center_size(c, Vec2::splat(18.0)), 2.0, Color32::from_rgb(0xE0, 0xC0, 0x40));
            p.text(c, egui::Align2::CENTER_CENTER, (i + 1).to_string(), egui::FontId::monospace(12.0), Color32::BLACK);
            p.text(egui::pos2(c.x + 24.0, y), egui::Align2::LEFT_CENTER, *n, egui::FontId::proportional(14.0), Color32::WHITE);
        }
        if chip.icsp_only {
            p.text(rect.center_bottom() - Vec2::new(0.0, 16.0), egui::Align2::CENTER_CENTER, "Este chip solo se programa por ICSP", egui::FontId::proportional(12.0), Color32::from_rgb(0xFF, 0xE0, 0x80));
        }
        return;
    }
    let pin1 = pin1.unwrap();
    let pins = chip.pins().max(8);
    let top = rect.top() + 34.0;
    let pitch = (h - 60.0) / 20.0;
    let lx = rect.left() + w * 0.30;
    let rx = rect.right() - w * 0.30;
    // Cuerpo del zócalo
    let body = egui::Rect::from_min_max(egui::pos2(lx - 18.0, top - 10.0), egui::pos2(rx + 18.0, top + pitch * 20.0));
    p.rect_filled(body, 4.0, Color32::from_rgb(0x30, 0x30, 0x36));
    p.rect_filled(egui::Rect::from_min_size(egui::pos2(lx - 30.0, top - 26.0), Vec2::new(14.0, 30.0)), 2.0, Color32::from_rgb(0x90, 0x90, 0x98));
    p.text(egui::pos2(rect.center().x, rect.top() + 12.0), egui::Align2::CENTER_CENTER, "Zócalo ZIF 40 pines", egui::FontId::proportional(13.0), Color32::WHITE);
    // Chip
    let rows = pins / 2;
    let first = pin1 - 1;
    let narrow = pins < 40 && !(pins == 28 && chip.socket.contains('W'));
    let inset = if narrow { (rx - lx) * 0.18 } else { 0.0 };
    let chip_rect = egui::Rect::from_min_max(
        egui::pos2(lx - 10.0 + inset, top + pitch * first as f32 - 2.0),
        egui::pos2(rx + 10.0 - inset, top + pitch * (first + rows) as f32 + 2.0),
    );
    p.rect_filled(chip_rect, 3.0, Color32::from_rgba_unmultiplied(20, 20, 20, 230));
    for i in 0..20u32 {
        let y = top + pitch * (i as f32 + 0.5);
        let in_chip = i >= first && i < first + rows;
        let col = if in_chip { Color32::from_rgb(0xF0, 0xD0, 0x50) } else { Color32::from_rgb(0x80, 0x80, 0x80) };
        p.circle_filled(egui::pos2(lx, y), 4.0, col);
        p.circle_filled(egui::pos2(rx, y), 4.0, col);
        p.text(egui::pos2(lx - 22.0, y), egui::Align2::RIGHT_CENTER, (i + 1).to_string(), egui::FontId::monospace(10.0), Color32::from_gray(200));
        p.text(egui::pos2(rx + 22.0, y), egui::Align2::LEFT_CENTER, (40 - i).to_string(), egui::FontId::monospace(10.0), Color32::from_gray(200));
    }
    p.rect_stroke(chip_rect, 3.0, Stroke::new(1.5_f32, Color32::from_rgb(0xF0, 0xD0, 0x50)), egui::StrokeKind::Outside);
    p.circle_filled(chip_rect.left_top() + Vec2::new(10.0, 9.0), 3.5, Color32::WHITE);
    p.text(chip_rect.center(), egui::Align2::CENTER_CENTER, &chip.name, egui::FontId::monospace(14.0), Color32::WHITE);
    p.text(
        egui::pos2(rect.center().x, rect.bottom() - 12.0),
        egui::Align2::CENTER_CENTER,
        format!("Pin 1 del chip en el pin {pin1} del zócalo"),
        egui::FontId::proportional(12.0),
        Color32::from_rgb(0xFF, 0xE0, 0x80),
    );
    let _ = CoreFamily::Bit14;
}
