//! Ventana principal: botones a la izquierda como el original (Programar, Leer,
//! Verificar HEX, Verificar PIC, Cargar, Guardar, CALIB, Fusibles, Recargar, Fusionar),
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

mod atpack;
mod chip_id;
mod code_editor;
mod config2;
mod config_bits;
mod fuse_info;
mod hex_target;
mod icsp_board;
mod icsp_view;
mod inline_edit;
mod theme;
mod untested;
mod updates;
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
    /// El chip del zócalo no es el elegido (ID leído); llega antes de `Done`.
    IdMismatch(u16),
    Pk3Loading(bool),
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
    fn id_mismatch(&mut self, read: u16) {
        let _ = self.tx.send(Msg::IdMismatch(read));
    }
    fn pk3_loading(&mut self, loading: bool) {
        let _ = self.tx.send(Msg::Pk3Loading(loading));
        self.ctx.request_repaint();
    }
}

struct Shot {
    path: PathBuf,
    frames: u32,
    requested: bool,
}

/// El título de la ventana en el idioma actual.
/// Versión visible: `0.4.1` o `0.4.1 (a1b2c3d)`; el commit distingue los builds de prueba de la misma versión (`+` = con cambios sin commitear).
pub fn version_label() -> String {
    match option_env!("PICBRNCRAFT_BUILD") {
        Some(b) if !b.is_empty() => format!("{} ({b})", env!("CARGO_PKG_VERSION")),
        _ => env!("CARGO_PKG_VERSION").to_string(),
    }
}

pub fn window_title() -> String {
    format!("PicBrnCraft {} — {}", version_label(), t!("programador de PIC", "PIC programmer"))
}

pub struct App {
    /// Cuadros dibujados (hasta avisar al splash de que la ventana ya está).
    frames: u8,
    s: Settings,
    chips: Vec<Chip>,
    chips_source: String,
    chip_idx: usize,
    chip_filter: String,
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
    atpack: Option<atpack::Import>,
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
    /// Programación en espera de que se acepte que CONFIG2 no se graba (y el valor que pide).
    config2_confirm: Option<(Op, u16)>,
    /// Ya se aceptó el aviso de CONFIG2 para el siguiente arranque.
    config2_accepted: bool,
    /// Borrar o programar un chip sin probar con el PICkit 3, a la espera de confirmación; y su respuesta.
    untested_confirm: Option<Op>,
    untested_accepted: bool,
    /// Programar un .hex que no parece ser del chip elegido, a la espera de confirmación; y su respuesta.
    hex_confirm: Option<(Op, Vec<String>)>,
    hex_accepted: bool,
    /// El chip cambió: falta preparar el PICkit 3 para él.
    pk3_prepare: bool,
    /// Desde cuándo se carga el firmware del PICkit 3.
    pk3_loading: Option<Instant>,
    /// Texto seleccionado en el registro y línea bajo el último clic derecho.
    log_selection: Option<LogSelection>,
    log_line: Option<String>,
    /// Registro plegado, y si hay que llevarlo al final en el próximo cuadro.
    log_collapsed: bool,
    log_jump: bool,
    /// El PICkit 3 está conectado pero la última comprobación no obtuvo respuesta en modo MPLAB.
    pk3_silent: bool,
    /// Datos del último chip consultado para el PICkit 3.
    pk3_device: Option<(String, crate::pk3_device::Device)>,
    /// Operación en curso, para repetirla si el ID del chip no coincide y se acepta seguir.
    last_op: Option<Op>,
    /// ID leído en la operación en curso cuando no es el del chip elegido.
    id_mismatch: Option<u16>,
    /// Diálogo «el chip del zócalo no es el elegido»: la operación a repetir sin comprobar y el ID leído.
    id_confirm: Option<(Op, u16)>,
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
    /// La operación en curso avisa al terminar (grabar y borrar).
    notify_done: bool,
    notice: Option<Notice>,
    confirm_close: bool,
    config_table: Option<config_bits::ConfigTable>,
    update: Option<updates::Update>,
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
        crate::splash::progress(35);
        crate::fonts::install(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);
        let s = Settings::load();
        theme::set(&s.theme);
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
            notify_done: false,
            notice: None,
            confirm_close: false,
            config_table: None,
            update: None,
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
            chip_popup: false,
            chip_popup_focus: false,
            image,
            file: None,
            file_map: None,
            file_time: None,
            tab: Tab::Rom,
            log: vec![],
            status: t!("Listo", "Ready").into(),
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
            atpack: None,
            wizard: None,
            edit_hex: false,
            code_editor: None,
            edited_rom: Default::default(),
            edited_ee: Default::default(),
            edit_cell: None,
            edit_focus: false,
            fuse_info: None,
            config2_confirm: None,
            config2_accepted: false,
            untested_confirm: None,
            untested_accepted: false,
            hex_confirm: None,
            hex_accepted: false,
            pk3_prepare: false,
            pk3_loading: None,
            log_selection: None,
            log_line: None,
            log_collapsed: false,
            log_jump: false,
            pk3_silent: false,
            pk3_device: None,
            last_op: None,
            id_mismatch: None,
            id_confirm: None,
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
        app.push_log(
            tf!(
                "PicBrnCraft {}: {} chips de la {source}",
                "PicBrnCraft {}: {} chips from the {source}",
                env!("CARGO_PKG_VERSION"),
                app.chips.len(),
                source = source
            ),
            DARK,
        );
        if app.s.simulate {
            app.push_log(
                t!("Modo simulador activo: no se usa la placa real", "Simulator mode on: the real board is not used").into(),
                NAVY,
            );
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
        // PICBRNCRAFT_CONFIG2=3EFF pone ese CONFIG2 en la memoria (solo para capturas; se ve en la pestaña Configuración).
        if let Some(c2) = std::env::var("PICBRNCRAFT_CONFIG2").ok().and_then(|v| u16::from_str_radix(v.trim(), 16).ok()) {
            app.image.config2 = Some(c2);
        }
        // PICBRNCRAFT_CAL2009=2578: lo mismo con la calibración de fábrica (0x2009).
        if let Some(c) = std::env::var("PICBRNCRAFT_CAL2009").ok().and_then(|v| u16::from_str_radix(v.trim(), 16).ok()) {
            app.image.cal2009 = Some(c);
        }
        // PICBRNCRAFT_PROGRESS=0.4 pone la barra de avance en 40 % (solo para capturas).
        if app.shot.is_some() {
            if let Some(f) = std::env::var("PICBRNCRAFT_PROGRESS").ok().and_then(|v| v.trim().parse::<f32>().ok()) {
                app.progress = f;
            }
        }
        // PICBRNCRAFT_HEX=ruta carga un archivo (solo para capturas).
        if app.shot.is_some() {
            if let Some(path) = std::env::var_os("PICBRNCRAFT_HEX") {
                app.load_hex(path.into());
            }
        }
        match std::env::var("PICBRNCRAFT_WIZARD").as_deref() {
            // Abre el aviso de CONFIG2 de «Programar» (PICBRNCRAFT_CONFIG2 elige el valor; por defecto 3EFF).
            Ok("config2") => {
                let c2 = app.image.config2.unwrap_or(0x3EFF);
                app.image.config2 = Some(c2);
                app.config2_confirm = Some((Op::Program(app.image.clone(), app.program_options()), c2));
            }
            // Abre el aviso de «el chip del zócalo no es el elegido» con el ID de un 16F628A.
            Ok("chipid") => {
                let opts = ProgramOptions { check_id: false, ..app.program_options() };
                app.id_confirm = Some((Op::Program(app.image.clone(), opts), 0x1065));
            }
            Ok("icsp") => {
                app.show_icsp = true;
                app.icsp_mode = true;
            }
            Ok("fuses") => {
                app.sync_fuse_text();
                app.show_fuses = true;
            }
            Ok("power") => app.show_power = true,
            // Ventanas de ayuda para capturas: notas, guía del driver, protocolo y «Acerca de».
            Ok("erase") => {
                app.show_erase = true;
                app.erase_chip = true;
            }
            Ok("notes") => app.show_notes = true,
            Ok("driverguide") => app.show_driver_guide = true,
            Ok("protocol") => app.show_protocol = true,
            Ok("about") => app.show_about = true,
            Ok("editor") => app.chip_editor = Some(crate::chip_editor::ChipEditor::new(app.chip(), false)),
            // Chip nuevo en blanco (con la guía y el selector de referencia), para capturas.
            Ok("atpack") => {
                if let Ok(path) = std::env::var("PICBRNCRAFT_DFP") {
                    app.atpack = atpack::Import::open(std::path::Path::new(&path)).ok();
                    if let (Some(import), Ok(chip)) = (app.atpack.as_mut(), std::env::var("PICBRNCRAFT_CHIP")) {
                        import.choose(&chip, &app.chips);
                    }
                }
            }
            Ok("newchip") => app.chip_editor = Some(crate::chip_editor::ChipEditor::blank()),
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
            Ok("pk3load") if app.shot.is_some() => app.pk3_loading = Some(Instant::now()),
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
        crate::splash::progress(65);
        app
    }

    fn chip(&self) -> &Chip {
        &self.chips[self.chip_idx]
    }

    /// Registro de la parte de abajo, con sus botones y el menú del clic derecho.
    fn log_panel(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        // Barra de título como la de una ventana: nombre, acciones y, arriba a la derecha, plegar o desplegar.
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("Registro", "Log")).strong().color(NAVY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (icon, hint) = if self.log_collapsed {
                    (egui_phosphor::regular::CARET_UP, t!("Mostrar el registro", "Show the log"))
                } else {
                    (egui_phosphor::regular::MINUS, t!("Minimizar el registro", "Minimize the log"))
                };
                let toggle = egui::Button::new(RichText::new(icon).size(16.0)).frame(false).min_size(Vec2::splat(22.0));
                if ui.add(toggle).on_hover_text(hint).clicked() {
                    self.log_collapsed = !self.log_collapsed;
                }
                ui.separator();
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    // Plegado, en lugar de las acciones queda a la vista lo último que pasó.
                    if self.log_collapsed {
                        if let Some((text, color)) = self.log.last() {
                            ui.add(egui::Label::new(RichText::new(text).color(*color)).truncate());
                        }
                        return;
                    }
                    let hint = t!("Copia todo el texto de la salida al portapapeles", "Copies all the output text to the clipboard");
                    if ui.small_button(t!("Copiar todo", "Copy all")).on_hover_text(hint).clicked() {
                        action = Some(LogAction::CopyAll);
                    }
                    let hint =
                        t!("Vacía esta salida; los archivos de registro se conservan", "Empties this output; the log files are kept");
                    let clear = egui::Button::new(t!("Limpiar", "Clear")).small();
                    if ui.add_enabled(!self.log.is_empty(), clear).on_hover_text(hint).clicked() {
                        action = Some(LogAction::Clear);
                    }
                    if ui
                        .small_button(t!("Abrir carpeta de registros", "Open logs folder"))
                        .on_hover_text(crate::diagnostics::dir().display().to_string())
                        .clicked()
                    {
                        action = Some(LogAction::OpenDir);
                    }
                });
            });
        });
        if !self.log_collapsed {
            self.log_body(ui, &mut action);
        }
        match action {
            Some(LogAction::Copy(text)) => ui.ctx().copy_text(text),
            Some(LogAction::CopyAll) => ui.ctx().copy_text(self.log.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join("\n")),
            Some(LogAction::Clear) => {
                self.log.clear();
                self.log_selection = None;
            }
            Some(LogAction::OpenDir) => crate::diagnostics::open_dir(),
            None => {}
        }
    }

    /// Abre el registro y lo lleva al final: hubo un problema o terminó una acción.
    fn show_log(&mut self) {
        self.log_collapsed = false;
        self.log_jump = true;
    }

    fn log_body(&mut self, ui: &mut egui::Ui, action: &mut Option<LogAction>) {
        // Selección clara: el texto conserva su color y se tiene que leer encima.
        ui.visuals_mut().selection.bg_fill = Color32::from_rgb(0xB4, 0xCE, 0xF4);
        // El fondo se registra antes que el texto, para que este tenga preferencia.
        let background = ui.interact(ui.available_rect_before_wrap(), ui.id().with("log_area"), egui::Sense::click());
        background.context_menu(|ui| log_menu(ui, None, self.log_selection.as_ref(), action));
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            self.log_text(ui, action);
            if std::mem::take(&mut self.log_jump) {
                ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
            }
        });
    }

    /// Las líneas van en un solo texto de solo lectura: así se seleccionan varias y la selección sobrevive al clic
    /// derecho, que egui usa para mover el cursor.
    fn log_text(&mut self, ui: &mut egui::Ui, action: &mut Option<LogAction>) {
        let text = self.log.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join("\n");
        let mut layouter = |ui: &egui::Ui, _: &str, width: f32| {
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = width;
            for (i, (line, color)) in self.log.iter().enumerate() {
                let format = egui::TextFormat {
                    font_id: egui::FontId::proportional(15.0),
                    line_height: Some(20.0),
                    color: *color,
                    ..Default::default()
                };
                let end = if i + 1 < self.log.len() { "\n" } else { "" };
                job.append(&format!("{line}{end}"), 0.0, format);
            }
            ui.fonts(|f| f.layout_job(job))
        };
        let id = ui.id().with("log_text");
        let mut buffer = text.as_str();
        // Ocupa todo el hueco, para que el menú del clic derecho responda en cualquier parte.
        let size = Vec2::new(ui.available_width(), ui.available_height());
        let out = egui::TextEdit::multiline(&mut buffer)
            .id(id)
            .min_size(size)
            .frame(false)
            .desired_width(f32::INFINITY)
            .desired_rows(1)
            .layouter(&mut layouter)
            .show(ui);
        let secondary = ui.input(|i| i.pointer.secondary_down() || i.pointer.button_released(egui::PointerButton::Secondary));
        if ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Secondary)) {
            self.log_line = ui
                .input(|i| i.pointer.interact_pos())
                .filter(|p| out.response.rect.contains(*p) && p.y <= out.galley_pos.y + out.galley.size().y)
                .map(|p| {
                    let at = out.galley.cursor_from_pos(p - out.galley_pos).ccursor.index;
                    let before: String = text.chars().take(at).collect();
                    text.split('\n').nth(before.matches('\n').count()).unwrap_or_default().to_string()
                });
        }
        if secondary {
            if let Some((range, _)) = &self.log_selection {
                let mut state = out.state;
                state.cursor.set_char_range(Some(*range));
                state.store(ui.ctx(), id);
                out.response.request_focus();
            }
        } else if out.response.has_focus() {
            self.log_selection = out.cursor_range.filter(|r| !r.is_empty()).map(|r| {
                let range = r.as_ccursor_range();
                let [from, to] = range.sorted().map(|c| c.index);
                (range, text.chars().skip(from).take(to - from).collect())
            });
        }
        out.response.context_menu(|ui| log_menu(ui, self.log_line.as_deref(), self.log_selection.as_ref(), action));
    }

    fn push_log(&mut self, text: String, color: Color32) {
        if color == BAD {
            self.show_log();
            crate::diagnostics::event("WARN", "gui.warning", &text);
        }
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
        self.pk3_prepare = true;
        let chip = self.chips[idx].clone();
        self.s.chip = chip.name.clone();
        if !self.s.power_override.is_empty() || self.s.delay_override > 0 {
            self.s.power_override = String::new();
            self.s.delay_override = 0;
            self.push_log(
                t!("Ajustes de voltajes y tiempos vueltos a los del chip", "Voltage and timing settings reset to the chip defaults").into(),
                NAVY,
            );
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
        self.push_log(tf!("Chip seleccionado: {}", "Selected chip: {}", chip.description()), DARK);
        if chip.is_16f88x() && !self.s.pk3() {
            self.push_log(
                t!(
                    "16F88x: el firmware P18A no graba CONFIG2 (0x2008). Ver Ayuda › Notas 16F887",
                    "16F88x: P18A firmware does not write CONFIG2 (0x2008). See Help › 16F887 notes"
                )
                .into(),
                BAD,
            );
        }
    }

    /// Lo que hay en memoria se perdería al cerrarlo: viene del chip sin guardar o tiene cambios a mano.
    fn memory_unsaved(&self) -> bool {
        let chip = self.chip();
        let has_data = self.image.used_rom_words(chip) > 0 || self.image.used_eeprom_bytes() > 0;
        let config2_changed = self.config2_writable(chip)
            && self.file_map.as_ref().is_some_and(|map| hexfile::image_from_map(chip, map).0.config2 != self.image.config2);
        let fuses_changed = config2_changed || self.hex_fuses(chip).is_some_and(|h| h != self.image.fuses);
        fuses_changed || !self.edited_rom.is_empty() || !self.edited_ee.is_empty() || (self.file.is_none() && has_data)
    }

    /// Descarga el programa abierto y deja la memoria en blanco. El archivo del disco no se toca.
    fn close_file(&mut self) {
        self.file = None;
        self.file_map = None;
        self.file_time = None;
        self.image = Image::blank(self.chip());
        self.clear_edits();
        self.sync_fuse_text();
        self.progress = 0.0;
        self.status = t!("Listo", "Ready").into();
        self.push_log(t!("Memoria limpiada: no hay ningún archivo abierto", "Memory cleared: no file is open").into(), NAVY);
    }

    /// Cierra lo abierto, preguntando antes si se perdería algo.
    fn ask_close_file(&mut self) {
        if self.memory_unsaved() {
            self.confirm_close = true;
        } else {
            self.close_file();
        }
    }

    fn close_window(&mut self, ctx: &egui::Context) {
        if !self.confirm_close {
            return;
        }
        let mut choice = None;
        let modal = egui::Modal::new(egui::Id::new("confirm_close")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(RichText::new(t!("¿Limpiar la memoria?", "Clear the memory?")).size(18.0).strong());
            ui.label(t!(
                "Lo que hay en memoria no está guardado en ningún archivo y se perderá. El PIC no se toca.",
                "What is in memory is not saved in any file and will be lost. The PIC is not touched."
            ));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(t!("Limpiar", "Clear")).clicked() {
                    choice = Some(true);
                }
                if ui.button(t!("Cancelar", "Cancel")).clicked() {
                    choice = Some(false);
                }
            });
        });
        if modal.should_close() {
            choice = Some(false);
        }
        if let Some(yes) = choice {
            self.confirm_close = false;
            if yes {
                self.close_file();
            }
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
                    tf!(
                        "Cargado {}: {} palabras de ROM, {} bytes de EEPROM, fusibles {}{}",
                        "Loaded {}: {} ROM words, {} EEPROM bytes, fuses {}{}",
                        path.display(),
                        rep.rom_words,
                        rep.eeprom_bytes,
                        if rep.fuses_found {
                            t!("incluidos", "included")
                        } else {
                            t!("no incluidos (se usan los del chip)", "not included (chip defaults are used)")
                        },
                        if rep.outside > 0 {
                            tf!(", {} datos fuera del chip", ", {} values outside the chip", rep.outside)
                        } else {
                            String::new()
                        }
                    ),
                    OKGREEN,
                );
                if let Some(c2) = rep.config2.filter(|_| !self.s.pk3()) {
                    let color = if c2 == 0x3FFF { GRAY } else { BAD };
                    self.push_log(
                        tf!(
                            "El HEX trae CONFIG2 (0x2008) = {c2:04X}: el firmware P18A no la graba; queda en 3FFF",
                            "The HEX has CONFIG2 (0x2008) = {c2:04X}: P18A firmware does not write it; it stays 3FFF",
                            c2 = c2
                        ),
                        color,
                    );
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
                self.status = t!("Archivo cargado", "File loaded").into();
                if let Some(map) = &self.file_map {
                    for problem in hexfile::target_problems(&chip, self.file.as_deref(), map) {
                        self.push_log(tf!("Aviso: {problem}", "Warning: {problem}", problem = problem), BAD);
                    }
                }
            }
            Err(e) => self.push_log(e, BAD),
        }
    }

    fn save_hex(&mut self) {
        let chip = self.chip().clone();
        let name = self.file.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string());
        let mut dlg = rfd::FileDialog::new().add_filter(t!("Archivo HEX", "HEX file"), &["hex", "HEX"]);
        if let Some(n) = name {
            dlg = dlg.set_file_name(n);
        }
        if let Some(path) = dlg.save_file() {
            let text = hexfile::write_intel_hex(&hexfile::map_from_image(&chip, &self.image, self.s.save_full));
            match std::fs::write(&path, text) {
                Ok(()) => {
                    self.push_log(tf!("Guardado {}", "Saved {}", path.display()), OKGREEN);
                    self.file = Some(path);
                }
                Err(e) => self.push_log(tf!("No se pudo guardar: {e}", "Could not save: {e}", e = e), BAD),
            }
        }
    }

    fn merge_hex(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter(t!("Archivo HEX", "HEX file"), &["hex", "HEX"]).pick_file() else { return };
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
                self.push_log(tf!("Fusionado {}", "Merged {}", path.display()), OKGREEN);
            }
            Err(e) => self.push_log(e, BAD),
        }
    }

    fn reload(&mut self) {
        if let Some(p) = self.file.clone() {
            self.load_hex(p);
        } else {
            self.push_log(t!("No hay archivo cargado para recargar", "No file loaded to reload").into(), GRAY);
        }
    }

    fn conn(&self) -> Connection {
        Connection {
            port: self.s.port.clone(),
            baud: self.s.baud,
            dtr_positive: self.s.dtr_positive,
            simulate: self.s.simulate,
            usb_direct: self.s.usb_direct,
            pk3: self.s.pk3(),
            pk3_power: self.s.pk3_power,
            pk3_volts: self.s.pk3_power.then(|| self.s.pk3_volts.get(&self.chip().name).copied()).flatten(),
            accept_untested: self.untested_accepted,
        }
    }

    /// Baja en otro hilo el paquete de dispositivos que el PICkit 3 necesita.
    fn download_pack(&mut self, ctx: &egui::Context) {
        let name = t!("Descarga del paquete", "Pack download").to_string();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.busy = Some(name.clone());
        self.progress = 0.0;
        self.status = format!("{name}...");
        let ctx = ctx.clone();
        let chip = self.chip().name.clone();
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = crate::pk3_device::download(&chip).map(|path| ops::Outcome {
                message: tf!("Paquete descargado: {}", "Pack downloaded: {}", path.display()),
                image: None,
                firmware: None,
                chip_id: None,
            });
            let _ = tx.send(Msg::Done(name, res, t0.elapsed().as_secs_f32()));
            ctx.request_repaint();
        });
    }

    fn start(&mut self, ctx: &egui::Context, op: Op) {
        if self.busy.is_some() {
            return;
        }
        let chip = self.s.apply(self.chip());
        if chip.rom_size == 0 {
            self.push_log(t!("Este chip no tiene tamaño de ROM en la lista", "This chip has no ROM size in the list").into(), BAD);
            return;
        }
        // CONFIG2 de un 16F88x: la placa no la graba; hay que aceptarlo antes de programar (una sola vez por arranque).
        if self.config2_needs_confirm(&chip, &op) {
            return;
        }
        if self.hex_needs_confirm(&chip, &op) {
            return;
        }
        if self.untested_needs_confirm(&chip, &op) {
            return;
        }
        self.config2_accepted = false;
        // Verificar compara el chip con un archivo; sin archivo compararía contra memoria en blanco.
        let nothing_loaded =
            self.file.is_none() && self.file_map.is_none() && self.image.used_rom_words(&chip) == 0 && self.image.used_eeprom_bytes() == 0;
        if matches!(op, Op::Verify(_)) && nothing_loaded {
            self.push_log(
                t!(
                    "Verificar compara el chip con un archivo .hex, y no hay ninguno cargado. Cargue el archivo (Cargar) \
                     y vuelva a verificar, o use Leer para ver lo que tiene el chip.",
                    "Verify compares the chip with a .hex file, and none is loaded. Load the file (Load) and verify again, \
                     or use Read to see what the chip contains."
                )
                .into(),
                BAD,
            );
            self.status = t!("Primero cargue un archivo .hex", "Load a .hex file first").into();
            return;
        }
        let name = op.name().to_string();
        self.notify_done = matches!(op, Op::Program(..) | Op::Erase { .. });
        self.notice = None;
        self.pending_program = if matches!(op, Op::Program(..)) {
            Some(
                self.file
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| t!("(memoria sin archivo)", "(memory without a file)").into()),
            )
        } else {
            None
        };
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.busy = Some(name.clone());
        self.progress = 0.0;
        self.status = format!("{name}...");
        self.push_log(format!("— {name} {} —", chip.name), NAVY);
        self.last_op = Some(op.clone());
        self.id_mismatch = None;
        let conn = self.conn();
        self.untested_accepted = false;
        self.hex_accepted = false;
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

    /// Aviso mientras se le carga el firmware: sin él parece que la app no hace nada o que algo falló.
    fn pk3_loading_window(&mut self, ctx: &egui::Context) {
        let Some(since) = self.pk3_loading else { return };
        // La carga no informa de su avance: la barra sigue el tiempo que suele tardar.
        self.progress = (since.elapsed().as_secs_f32() / 21.0).min(0.95);
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        readable_modal(ctx, "pk3_loading").show(ctx, |ui| {
            ui.set_width(380.0);
            ui.vertical_centered(|ui| {
                ui.spinner();
                ui.heading(t!("Configurando el PICkit 3", "Setting up the PICkit 3"));
                ui.label(tf!("Cargando el firmware para el {}.", "Loading the firmware for the {}.", self.chip().name));
                ui.add_space(6.0);
                ui.label(t!(
                    "El PICkit 3 se reiniciará: es normal que Windows suene como si lo desconectara.",
                    "The PICkit 3 will restart: it is normal for Windows to sound as if it was unplugged."
                ));
                ui.label(RichText::new(t!("No lo desconecte (unos 20 segundos).", "Do not unplug it (about 20 seconds).")).strong());
                ui.add_space(8.0);
                progress_bar(ui, self.progress, 320.0);
            });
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
        // Al cambiar de chip el PICkit 3 se prepara ya (carga el firmware de su familia si hace falta).
        if self.busy.is_none() && std::mem::take(&mut self.pk3_prepare) && self.s.pk3() && !self.s.simulate && self.presence.present {
            self.start(ctx, Op::Ping);
        }
        // Al cargarle el firmware el PICkit 3 se va del USB y vuelve: no es una desconexión.
        if self.pk3_loading.is_some() {
            return;
        }
        let Some(p) = latest else { return };
        let appeared = p.present && !self.presence.present;
        if !p.present && self.presence.present {
            self.push_log(tf!("Programador desconectado: {}", "Programmer disconnected: {}", p.label), BAD);
        }
        if !p.present {
            self.board = None;
        }
        if appeared {
            let message = tf!("Adaptador detectado: {} — driver {}", "Adapter found: {} — driver {}", p.label, p.driver);
            crate::diagnostics::event("INFO", "adapter.detected", &message);
            self.push_log(message, NAVY);
        }
        self.presence = p;
        // Se cambió el adaptador de puerto USB: se sigue al puerto nuevo (la comprobación la repite el cambio).
        let com = !self.s.simulate && !self.s.pk3() && !self.s.usb_direct;
        if com && !self.presence.present && self.busy.is_none() {
            if let Some(name) = self.adapter_com_port().filter(|n| !n.eq_ignore_ascii_case(&self.s.port)) {
                self.select_port(name);
            }
        }
        self.refresh_driver_options(false);
        if appeared && self.s.auto_check && self.busy.is_none() && self.shot.is_none() {
            self.start(ctx, Op::Ping);
        }
    }

    /// Editor de chips propios: guarda o borra en user_chips.cid y recarga la lista.
    fn chip_editor_window(&mut self, ctx: &egui::Context) {
        use crate::chip_editor::Action;
        let Some(ed) = self.chip_editor.as_mut() else { return };
        match ed.show(ctx, &self.chips) {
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
                            tf!(
                                "Chip propio {name} guardado en {}{}",
                                "Custom chip {name} saved to {}{}",
                                chipdb::user_db_path().display(),
                                if replaces_base {
                                    t!(" (reemplaza al de la lista base)", " (replaces the one in the base list)")
                                } else {
                                    ""
                                },
                                name = name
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
                        self.push_log(tf!("Chip propio {name} eliminado", "Custom chip {name} removed", name = name), NAVY);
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
        let port = self.adapter_com_port();
        let found = port.is_some();
        match port {
            Some(name) => {
                self.push_log(
                    tf!("Conexión: Windows (puerto COM) en {name}", "Connection: Windows (COM port) on {name}", name = name),
                    OKGREEN,
                );
                self.s.port = name;
            }
            None => self.push_log(
                t!(
                    "Conexión: Windows (puerto COM). No se encontró el puerto del adaptador: elíjalo en Programador › Puerto.",
                    "Connection: Windows (COM port). The adapter port was not found: choose it in Programmer › Port."
                )
                .into(),
                NAVY,
            ),
        }
        self.s.save();
        self.ports = protocol::list_ports_detailed();
        found
    }

    fn select_port(&mut self, name: String) {
        self.push_log(tf!("Puerto del programador: {name}", "Programmer port: {name}", name = name), NAVY);
        self.s.port = name;
        self.s.usb_direct = false;
        self.s.save();
    }

    /// El puerto en la barra de estado: con la K150 es un menú con los puertos presentes.
    fn port_menu(&mut self, ui: &mut egui::Ui) {
        if self.s.simulate || self.s.pk3() {
            let text = if self.s.simulate { t!("SIMULADOR", "SIMULATOR") } else { "USB HID" };
            ui.label(RichText::new(format!(" {text} ")).monospace().background_color(PANEL));
            return;
        }
        let current = if self.s.usb_direct { "USB PL2303".to_string() } else { self.s.port.clone() };
        self.port_button(ui, RichText::new(format!("{current} ▲")).monospace());
    }

    /// Botón que abre la lista de puertos COM (barra de estado y tarjeta del programador).
    fn port_button(&mut self, ui: &mut egui::Ui, text: RichText) {
        let mut pick = None;
        let mut advanced = false;
        let menu = ui.menu_button(text, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            if self.ports.is_empty() {
                ui.label(t!("No hay puertos COM", "There are no COM ports"));
            }
            for p in &self.ports {
                let selected = !self.s.usb_direct && p.name.eq_ignore_ascii_case(&self.s.port);
                if ui.selectable_label(selected, format!("{} — {}", p.name, p.chip)).clicked() {
                    pick = Some(p.name.clone());
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.button(t!("Ajustes de conexión…", "Connection settings…")).clicked() {
                advanced = true;
                ui.close_menu();
            }
        });
        if menu.response.on_hover_text(t!("Cambiar el puerto", "Change the port")).clicked() {
            self.ports = protocol::list_ports_detailed();
        }
        if let Some(name) = pick {
            self.select_port(name);
        }
        if advanced {
            self.ports = protocol::list_ports_detailed();
            self.show_port = true;
        }
    }

    fn pick_pk3_firmware(&mut self) {
        let dialog = rfd::FileDialog::new().add_filter(t!("Firmware del PICkit 3", "PICkit 3 firmware"), &["jar", "hex"]);
        let Some(path) = dialog.pick_file() else { return };
        match crate::pk3_firmware::import(&path) {
            Ok(families) => {
                let list = families.iter().map(|f| format!("{f:02}")).collect::<Vec<_>>().join(", ");
                self.push_log(
                    tf!("Firmware del PICkit 3 guardado (familias {list})", "PICkit 3 firmware saved (families {list})", list = list),
                    OKGREEN,
                );
            }
            Err(e) => self.push_log(e, BAD),
        }
    }

    fn adapter_com_port(&self) -> Option<String> {
        let adapter = self.presence.adapter.as_ref().map(|(v, p, _)| (*v, *p));
        serialport::available_ports().ok().and_then(|ports| {
            ports.into_iter().find_map(|p| match p.port_type {
                serialport::SerialPortType::UsbPort(u) if Some((u.vid, u.pid)) == adapter || adapter.is_none() && u.vid == 0x067B => {
                    Some(p.port_name)
                }
                _ => None,
            })
        })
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

    /// Abre directamente la confirmación para el driver que corresponde al modo elegido.
    /// El asistente completo sigue disponible cuando no hay un paquete compatible.
    fn prepare_driver_action(&mut self, want_winusb: bool) -> bool {
        let Some(index) = self.driver_options.iter().position(|o| o.winusb == want_winusb) else {
            self.push_log(
                if want_winusb {
                    t!(
                        "No hay un paquete WinUSB disponible para este adaptador; abra el asistente para ver las opciones.",
                        "No WinUSB package is available for this adapter; open the wizard to see the options."
                    )
                } else {
                    t!(
                        "No hay un driver COM del fabricante instalado para este adaptador. Reinstale el driver Prolific o use USB directo.",
                        "No vendor COM driver is installed for this adapter. Reinstall the Prolific driver or use direct USB."
                    )
                }
                .into(),
                BAD,
            );
            return false;
        };
        self.driver_pick = index;
        self.driver_confirm = true;
        true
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
                        t!("Conexión de la app: Integrado (USB directo)", "App connection: built-in (direct USB)").into()
                    } else {
                        t!(
                            "Conexión de la app: Windows (puerto COM). Revise el número de puerto en Programador › Puerto.",
                            "App connection: Windows (COM port). Check the port number in Programmer › Port."
                        )
                        .into()
                    },
                    NAVY,
                );
            }
            Err(e) => {
                self.push_log(tf!("No se cambió el driver: {e}", "The driver was not changed: {e}", e = e), BAD);
                if winusb {
                    self.push_log(
                        t!(
                            "Alternativa: Guía del driver propio (elegir WinUSB a mano en el Administrador de dispositivos).",
                            "Alternative: Built-in driver guide (pick WinUSB by hand in Device Manager)."
                        )
                        .into(),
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
        let mut go = false;
        let mut cancel = false;
        message_modal(ctx, "driver_confirm_modal").show(ctx, |ui| {
            message_card(
                ui,
                Tone::Warn,
                t!("Cambiar el driver de Windows", "Change the Windows driver"),
                |ui| {
                    ui.label(
                        RichText::new(tf!(
                            "Adaptador {hwid} · driver actual: {}",
                            "Adapter {hwid} · current driver: {}",
                            if current.is_empty() { t!("ninguno", "none") } else { &current },
                            hwid = hwid
                        ))
                        .strong(),
                    );
                    ui.label(tf!("Nuevo driver: {}", "New driver: {}", opt.label));
                    ui.add_space(4.0);
                    if opt.winusb {
                        ui.label(t!(
                            "• El adaptador dejará de ser un puerto COM: MicroBrn y otros programas no lo verán.",
                            "• The adapter will no longer be a COM port: MicroBrn and other programs will not see it."
                        ));
                        ui.label(t!(
                            "• PicBrnCraft lo usará con su driver propio (Integrado, USB directo).",
                            "• PicBrnCraft will use it with its built-in driver (direct USB)."
                        ));
                        if opt.inf.file_name().map(|n| n == "picbrncraft_usbserial.inf").unwrap_or(false) {
                            ui.label(
                                RichText::new(t!(
                                    "• El INF de WinUSB lo genera la app y no lleva firma: Windows puede pedir confirmación o rechazarlo.",
                                    "• The app generates the WinUSB INF and it is unsigned: Windows may ask for confirmation or reject it."
                                ))
                                .color(GRAY),
                            );
                        } else {
                            ui.label(
                                RichText::new(t!(
                                    "• Se usa el paquete WinUSB que ya está instalado en Windows.",
                                    "• The WinUSB package already installed in Windows is used."
                                ))
                                .color(GRAY),
                            );
                        }
                    } else {
                        ui.label(t!(
                            "• El adaptador volverá a ser un puerto COM con el driver del fabricante.",
                            "• The adapter will be a COM port again, with the vendor driver."
                        ));
                        ui.label(t!(
                            "• PicBrnCraft lo usará como Windows (puerto COM).",
                            "• PicBrnCraft will use it as a Windows COM port."
                        ));
                    }
                    ui.label(t!(
                        "• Windows pedirá permisos de administrador. No hace falta tener un chip en el zócalo.",
                        "• Windows will ask for administrator permission. No chip is needed in the socket."
                    ));
                    ui.label(
                        RichText::new(t!(
                            "• Se puede volver atrás eligiendo el otro driver aquí mismo.",
                            "• You can go back by choosing the other driver right here."
                        ))
                        .color(GRAY),
                    );
                },
                |ui| {
                    if dialog_button(ui, t!("Cancelar", "Cancel"), None).clicked() {
                        cancel = true;
                    }
                    if dialog_button(ui, t!("Instalar", "Install"), Some(Tone::Warn)).clicked() {
                        go = true;
                    }
                },
            );
        });
        if cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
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
            self.push_log(t!("No hay ningún adaptador conectado", "No adapter is connected").into(), BAD);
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
        self.push_log(
            tf!(
                "Instalando driver {} para {hwid}... (acepte el aviso de Windows)",
                "Installing driver {} for {hwid}... (accept the Windows prompt)",
                opt.label,
                hwid = hwid
            ),
            NAVY,
        );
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
            return (true, t!("Simulador: no usa la placa", "Simulator: the board is not used").into());
        }
        if self.s.pk3() {
            return if self.presence.present {
                (true, t!("PICkit 3 conectado (no necesita controlador)", "PICkit 3 connected (no driver needed)").into())
            } else {
                (false, t!("No se detecta el PICkit 3", "The PICkit 3 was not found").into())
            };
        }
        let Some((_, _, svc)) = &self.presence.adapter else {
            if !self.s.usb_direct && self.presence.present {
                return (true, tf!("Puerto {} disponible", "Port {} is available", self.s.port));
            }
            return (false, t!("No se detecta el adaptador USB del K150", "The K150 USB adapter was not found").into());
        };
        if cfg!(windows) && svc.is_empty() {
            return (
                false,
                t!(
                    "Windows detecta el adaptador, pero no tiene un controlador asignado.",
                    "Windows detects the adapter, but no driver is assigned."
                )
                .into(),
            );
        }
        let winusb = svc.eq_ignore_ascii_case("winusb") || !cfg!(windows);
        match (self.s.usb_direct, winusb) {
            (true, true) => (true, t!("USB directo con WinUSB: correcto", "Direct USB with WinUSB: OK").into()),
            (true, false) => (
                false,
                tf!(
                    "La app usa USB directo, pero Windows tiene {svc} (hace falta WinUSB)",
                    "The app uses direct USB, but Windows has {svc} (WinUSB is required)",
                    svc = svc
                ),
            ),
            (false, true) => (
                false,
                t!(
                    "El adaptador tiene WinUSB (sin puerto COM), pero la app busca un puerto COM",
                    "The adapter uses WinUSB (no COM port), but the app is looking for a COM port"
                )
                .into(),
            ),
            (false, false) if self.presence.present => {
                (true, tf!("Puerto {} con el driver {svc}: correcto", "Port {} with the {svc} driver: OK", self.s.port, svc = svc))
            }
            (false, false) => {
                (false, tf!("No se encuentra {} (elija el puerto del adaptador)", "{} not found (choose the adapter port)", self.s.port))
            }
        }
    }

    /// Elegir el programador en uso (menú Programador y tarjeta de la franja).
    fn programmer_choices(&mut self, ui: &mut egui::Ui) {
        // Sin esto el menú toma el ancho de «K149-B» y parte las frases palabra por palabra.
        ui.set_min_width(250.0);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        let heading = |ui: &mut egui::Ui, text: &str| ui.label(RichText::new(text).size(11.0).strong().color(GRAY));
        heading(ui, t!("Placa K150 y compatibles (zócalo)", "K150 boards and compatibles (socket)"));
        for p in ["K128", "K149-A", "K149-B", "K150", "K182"] {
            self.programmer_choice(ui, p);
        }
        ui.separator();
        heading(ui, t!("Microchip (cable ICSP)", "Microchip (ICSP cable)"));
        self.programmer_choice(ui, crate::settings::PICKIT3);
        if self.s.pk3() {
            ui.indent("pk3", |ui| {
                let label = t!("Alimentar el circuito", "Power the circuit");
                let hint = t!(
                    "El PICkit 3 da la alimentación. No lo marque si el circuito tiene otra fuente conectada.",
                    "The PICkit 3 supplies the power. Leave it unchecked if the circuit has another supply."
                );
                if ui.checkbox(&mut self.s.pk3_power, label).on_hover_text(hint).changed() {
                    self.s.save();
                }
                self.pk3_voltage(ui);
                let missing = crate::pk3_device::find_pack(&self.chip().name).is_none();
                let label = t!("Descargar datos del chip (6 MB)", "Download chip data (6 MB)");
                if missing && ui.add_enabled(self.busy.is_none(), egui::Button::new(label)).clicked() {
                    ui.close_menu();
                    self.download_pack(ui.ctx());
                }
            });
        }
    }

    /// Voltajes del chip elegido, según el paquete de Microchip, y el VDD que le dará el PICkit 3.
    fn pk3_voltage(&mut self, ui: &mut egui::Ui) {
        let name = self.chip().name.clone();
        let note = |ui: &mut egui::Ui, text: &str, color| ui.label(RichText::new(text).size(11.0).color(color));
        if crate::pk3_device::algorithm(&name).is_none() {
            note(ui, &tf!("El {} no se puede usar con el PICkit 3", "The {} cannot be used with the PICkit 3", name), BAD);
            return;
        }
        // Leer el paquete cuesta: se guarda mientras no cambie el chip. Si falta, se vuelve a intentar.
        if !matches!(&self.pk3_device, Some((chip, _)) if *chip == name) {
            match crate::pk3_device::load(&name) {
                Ok(device) => self.pk3_device = Some((name.clone(), device)),
                Err(_) => {
                    note(
                        ui,
                        t!("Sin los datos del chip no se conocen sus voltajes", "Without the chip data its voltages are unknown"),
                        GRAY,
                    );
                    return;
                }
            }
        }
        let Some((_, device)) = &self.pk3_device else { return };
        let (min, max, nominal) = (device.vdd_min, device.vdd_max.min(5.0), device.vdd_nominal);
        let (vpp, erase_min) = (device.vpp[2], device.vdd_min_default);
        if self.s.pk3_power {
            let mut volts = self.s.pk3_volts.get(&name).copied().unwrap_or(nominal).clamp(min, max);
            // El PICkit 3 recibe el voltaje en octavos de voltio.
            let slider = egui::Slider::new(&mut volts, min..=max).step_by(0.125).suffix(" V").text("VDD");
            if ui.add(slider).changed() {
                if volts == nominal {
                    self.s.pk3_volts.remove(&name);
                } else {
                    self.s.pk3_volts.insert(name.clone(), volts);
                }
                self.s.save();
            }
            if volts < erase_min {
                note(ui, &tf!("Para borrar y programar, al menos {} V", "To erase and program, at least {} V", erase_min), BAD);
            }
        }
        note(
            ui,
            &tf!(
                "{name}: VDD {min} a {max} V · VPP {vpp} V",
                "{name}: VDD {min} to {max} V · VPP {vpp} V",
                name = name,
                min = min,
                max = max,
                vpp = vpp
            ),
            GRAY,
        );
    }

    fn programmer_choice(&mut self, ui: &mut egui::Ui, name: &str) {
        if ui.radio(self.s.programmer == name, name).clicked() && self.s.programmer != name {
            self.s.programmer = name.into();
            // Lo que respondió el programador anterior ya no vale.
            self.board = None;
            self.s.save();
            ui.close_menu();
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
                        ui.set_width((total * part - 20.0).max(0.0));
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
                let button = card_button_rect(ui);
                ui.horizontal(|ui| {
                    let (color, title) = match (&self.board, self.presence.present) {
                        (Some(_), true) if self.s.simulate => {
                            (Color32::from_rgb(0x30, 0x80, 0xD0), t!("simulador listo", "simulator ready"))
                        }
                        (Some(_), true) => (Color32::from_rgb(0x10, 0xA0, 0x30), t!("conectado y listo", "connected and ready")),
                        (None, true) if busy => (Color32::from_rgb(0xE0, 0xA0, 0x10), t!("comprobando...", "checking...")),
                        (None, true) => (Color32::from_rgb(0xE0, 0xA0, 0x10), t!("sin confirmar", "not confirmed")),
                        (_, false) => (Color32::from_rgb(0xC0, 0x20, 0x20), t!("no detectado", "not found")),
                    };
                    dot(ui, color);
                    // El nombre del programador en uso es también el botón para cambiarlo.
                    let name = RichText::new(format!("{} {}", self.s.programmer, egui_phosphor::regular::CARET_DOWN)).strong().color(DARK);
                    ui.add_enabled_ui(!busy, |ui| {
                        ui.menu_button(name, |ui| self.programmer_choices(ui))
                            .response
                            .on_hover_text(t!("Cambiar el tipo de programador", "Change the programmer type"));
                    });
                    ui.add(egui::Label::new(RichText::new(title).strong().color(DARK)).truncate());
                });
                ui.vertical(|ui| {
                    ui.set_width((button.left() - ui.cursor().left() - 8.0).max(0.0));
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let label = match (self.s.pk3() && !self.s.simulate && self.presence.present, &self.board) {
                        (true, Some(_)) => t!("PICkit 3 en modo MPLAB", "PICkit 3 in MPLAB mode").into(),
                        (true, None) if self.pk3_silent => {
                            t!("PICkit 3: no responde en modo MPLAB", "PICkit 3: no answer in MPLAB mode").into()
                        }
                        _ => self.presence.label.clone(),
                    };
                    // Con la K150 la línea del puerto es también el botón para cambiarlo.
                    if self.s.pk3() || self.s.simulate {
                        line(ui, label, 11.5, GRAY);
                    } else {
                        ui.add_enabled_ui(!busy, |ui| {
                            ui.spacing_mut().button_padding = Vec2::ZERO;
                            ui.spacing_mut().interact_size.y = 0.0;
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                            self.port_button(ui, RichText::new(format!("{label} ▼")).size(11.5).color(NAVY));
                        });
                    }
                    if let Some((fw, at)) = &self.board {
                        let at = crate::status::fmt_time(*at);
                        line(ui, format!("Firmware {fw} · {at}"), 11.5, GRAY).on_hover_text(tf!(
                            "Firmware {fw}, respondió {at}",
                            "Firmware {fw}, answered {at}",
                            fw = fw,
                            at = at
                        ));
                    }
                });
                let check = egui::Button::new(t!("Comprobar", "Check"));
                if card_button(ui, button, !busy && self.presence.present, check)
                    .on_hover_text(t!(
                        "Reinicia la placa y pregunta su versión (no enciende voltajes)",
                        "Resets the board and asks for its version (no voltages are applied)"
                    ))
                    .clicked()
                {
                    self.start(ctx, Op::Ping);
                }
            });
            // 2) Driver
            // Solo lo necesario a la vista; los cambios se hacen con el asistente.
            card(ui, 0.335, &mut |ui| {
                let button = card_button_rect(ui);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Driver").strong().color(DARK));
                        let txt = if self.presence.driver.is_empty() { "—".to_string() } else { self.presence.driver.clone() };
                        ui.add(egui::Label::new(RichText::new(txt).monospace().size(11.5).color(NAVY)).truncate());
                    });
                    let mode = if self.s.simulate {
                        t!("Simulador", "Simulator").to_string()
                    } else if self.s.pk3() {
                        "PICkit 3 (ICSP)".to_string()
                    } else if self.s.usb_direct {
                        t!("USB directo", "Direct USB").to_string()
                    } else {
                        tf!("Puerto COM ({})", "COM port ({})", self.s.port)
                    };
                    let (ok, text) = self.driver_status();
                    let current_winusb =
                        self.presence.adapter.as_ref().is_some_and(|(_, _, service)| service.eq_ignore_ascii_case("winusb"));
                    let direct_change_available = !self.s.simulate
                        && self.presence.adapter.is_some()
                        && ((self.s.usb_direct && !current_winusb) || (!self.s.usb_direct && current_winusb));
                    // El asistente de controlador es solo para el adaptador del K150.
                    let room = if self.s.pk3() { ui.max_rect().right() } else { button.left() - 8.0 };
                    let width = (room - ui.cursor().left()).max(0.0);
                    ui.horizontal(|ui| {
                        ui.set_max_width(width);
                        let connection = tf!("Conexión: {mode}", "Connection: {mode}", mode = mode);
                        ui.scope(|ui| {
                            ui.set_max_width((width - 20.0).max(0.0));
                            line(ui, connection.clone(), 12.0, DARK).on_hover_text(&connection);
                        });
                        let (mark, color) = if ok { (egui_phosphor::regular::CHECK_CIRCLE, OKGREEN) } else { (egui_phosphor::regular::X_CIRCLE, BAD) };
                        ui.label(RichText::new(mark).color(color)).on_hover_text(&text);
                        let installing = self.driver_rx.is_some();
                        let want_winusb = self.s.usb_direct;
                        let has_com_driver = self.driver_options.iter().any(|o| !o.winusb);
                        let label = if installing {
                            t!("Instalando...", "Installing...")
                        } else if direct_change_available && want_winusb {
                            t!("Preparar USB directo", "Set up direct USB")
                        } else if direct_change_available && has_com_driver {
                            t!("Restaurar puerto COM", "Restore COM port")
                        } else if direct_change_available {
                            t!("Usar USB directo", "Use direct USB")
                        } else if ok {
                            t!("Cambiar...", "Change...")
                        } else {
                            t!("Corregir...", "Fix...")
                        };
                        let b = egui::Button::new(RichText::new(label).color(if ok { DARK } else { BAD }));
                        if !self.s.pk3()
                            && card_button(ui, button, !busy && !installing, b)
                            .on_hover_text(t!(
                                "Asistente para elegir el driver de Windows y la conexión de la app",
                                "Wizard to choose the Windows driver and the app connection"
                            ))
                            .clicked()
                        {
                            if direct_change_available && want_winusb {
                                self.prepare_driver_action(want_winusb);
                            } else if direct_change_available && has_com_driver {
                                self.prepare_driver_action(want_winusb);
                            } else if direct_change_available && !want_winusb && !has_com_driver {
                                self.s.usb_direct = true;
                                self.s.simulate = false;
                                self.s.save();
                                self.push_log(
                                    t!(
                                        "WinUSB ya está instalado. PicBrnCraft usará USB directo; para volver a COM hay que reinstalar el driver Prolific.",
                                        "WinUSB is already installed. PicBrnCraft will use direct USB; reinstall the Prolific driver to return to COM."
                                    )
                                    .into(),
                                    OKGREEN,
                                );
                            } else {
                                self.open_wizard(wizard::Kind::Driver);
                            }
                        }
                    });
                    if !ok {
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            line(ui, text.clone(), 11.0, BAD).on_hover_text(&text);
                        });
                    }
                });
            });
            // 3) Último firmware
            card(ui, 0.36, &mut |ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(t!("Último firmware", "Last firmware")).strong().color(DARK));
                    match &self.s.last_loaded {
                        Some(l) => {
                            let name = std::path::Path::new(&l.path)
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| l.path.clone());
                            let modified = l
                                .file_time
                                .map(|t| tf!(" (archivo del {})", " (file from {})", crate::status::fmt_time(t)))
                                .unwrap_or_default();
                            // La fecha del archivo no cabe siempre: va en la ayuda.
                            let text = tf!("Cargado: {name} · {}", "Loaded: {name} · {}", crate::status::fmt_time(l.at), name = name);
                            let hint = format!("{text}{modified}\n{}", l.path);
                            line(ui, text, 11.5, DARK).on_hover_text(hint);
                        }
                        None => {
                            ui.label(RichText::new(t!("Cargado: ninguno todavía", "Loaded: none yet")).size(11.5).color(GRAY));
                        }
                    }
                    match &self.s.last_programmed {
                        Some(p) => {
                            let name = std::path::Path::new(&p.path)
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| p.path.clone());
                            let (mark, color) = if p.ok { (egui_phosphor::regular::CHECK_CIRCLE, OKGREEN) } else { (egui_phosphor::regular::X_CIRCLE, BAD) };
                            let text = tf!(
                                "Grabado: {mark} {name} en {} · {}",
                                "Written: {mark} {name} to {} · {}",
                                p.chip,
                                crate::status::fmt_time(p.at),
                                mark = mark,
                                name = name
                            );
                            let hint = format!("{text}\n{}", p.message);
                            line(ui, text, 11.5, color).on_hover_text(hint);
                        }
                        None => {
                            ui.label(RichText::new(t!("Grabado: ninguno todavía", "Written: none yet")).size(11.5).color(GRAY));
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
            stamp_date: self.s.stamp_date,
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
                Msg::IdMismatch(read) => self.id_mismatch = Some(read),
                Msg::Pk3Loading(on) => self.pk3_loading = on.then(Instant::now),
                Msg::Done(name, res, secs) => {
                    self.show_log();
                    // Puede haber llegado el paquete de Microchip: la tabla se vuelve a leer.
                    self.config_table = None;
                    self.busy = None;
                    self.rx = None;
                    self.pk3_loading = None;
                    self.last_time = format!("{secs:.1} s");
                    // Indicador "conectado y listo": la placa respondió con su firmware.
                    match &res {
                        Ok(out) => {
                            if let Some(fw) = &out.firmware {
                                self.board = Some((fw.clone(), crate::status::now_secs()));
                            }
                        }
                        Err(e)
                            if ["no respondió", "Reinicio", "abrir", "did not answer", "Reset", "open"].iter().any(|k| e.contains(k)) =>
                        {
                            self.board = None;
                        }
                        Err(_) => {}
                    }
                    self.pk3_silent = matches!(&res, Err(e) if e.contains("modo MPLAB") || e.contains("MPLAB mode"));
                    // Indicador de la última grabación.
                    if let Some(path) = self.pending_program.take() {
                        let chip = if self.s.simulate {
                            tf!("{} (simulador)", "{} (simulator)", self.chip().name)
                        } else {
                            self.chip().name.clone()
                        };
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
                            self.notify(&name, true, format!("{} ({secs:.1} s)", out.message));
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
                            self.ask_about_chip_id();
                            // Si va a preguntar por el ID del chip, todavía no ha terminado.
                            if self.id_mismatch.is_none() {
                                self.notify(&name, false, e);
                            }
                        }
                    }
                    return;
                }
            }
        }
    }

    /// Aviso de que grabar o borrar ya terminó: ventana, sonido de Windows y parpadeo en la barra de tareas.
    fn notify(&mut self, name: &str, ok: bool, detail: String) {
        if !std::mem::take(&mut self.notify_done) {
            return;
        }
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONASTERISK, MB_ICONHAND};
            windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(if ok { MB_ICONASTERISK } else { MB_ICONHAND });
        }
        self.notice = Some(Notice { name: name.to_string(), ok, detail, fresh: true });
    }

    fn notice_window(&mut self, ctx: &egui::Context) {
        let Some(notice) = &mut self.notice else { return };
        if std::mem::take(&mut notice.fresh) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
        }
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("notice")).show(ctx, |ui| {
            ui.set_width(360.0);
            let (mark, color, title) = if notice.ok {
                (egui_phosphor::regular::CHECK_CIRCLE, OKGREEN, tf!("{}: terminado", "{}: finished", notice.name))
            } else {
                (egui_phosphor::regular::X_CIRCLE, BAD, tf!("{}: falló", "{}: failed", notice.name))
            };
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(mark).size(48.0).color(color));
                ui.label(RichText::new(title).size(20.0).strong().color(color));
                ui.add_space(4.0);
                ui.label(RichText::new(&notice.detail).color(DARK));
                ui.add_space(10.0);
                close = ui.add_sized([120.0, 30.0], egui::Button::new(t!("Aceptar", "OK"))).clicked();
            });
        });
        if close || modal.should_close() || ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.notice = None;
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
                self.push_log(t!("El archivo cambió en disco: se recarga", "The file changed on disk: reloading").into(), NAVY);
                self.load_hex(p);
            }
        }
    }

    // ---------- Paneles ----------

    fn menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button(t!("Archivo", "File"), |ui| {
                if ui.button(t!("Cargar HEX...", "Load HEX...")).clicked() {
                    ui.close_menu();
                    if let Some(p) = rfd::FileDialog::new().add_filter(t!("Archivo HEX", "HEX file"), &["hex", "HEX"]).pick_file() {
                        self.load_hex(p);
                    }
                }
                if ui.button(t!("Recargar", "Reload")).clicked() {
                    ui.close_menu();
                    self.reload();
                }
                if ui.button(t!("Guardar HEX...", "Save HEX...")).clicked() {
                    ui.close_menu();
                    self.save_hex();
                }
                ui.menu_button(t!("Archivos recientes", "Recent files"), |ui| {
                    let recent = self.s.recent.clone();
                    if recent.is_empty() {
                        ui.label(t!("(ninguno)", "(none)"));
                    }
                    for r in recent {
                        if ui.button(&r).clicked() {
                            ui.close_menu();
                            self.load_hex(PathBuf::from(r));
                        }
                    }
                });
                ui.separator();
                if ui.button(t!("Fusionar HEX...", "Merge HEX...")).clicked() {
                    ui.close_menu();
                    self.merge_hex();
                }
                if ui.button(t!("Corregir HEX con líneas impares (como fixhex2)...", "Fix HEX with odd lines (like fixhex2)...")).clicked()
                {
                    ui.close_menu();
                    if let Some(input) = rfd::FileDialog::new().add_filter(t!("Archivo HEX", "HEX file"), &["hex", "HEX"]).pick_file() {
                        let name = input.file_stem().map(|s| format!("{}_fix.hex", s.to_string_lossy())).unwrap_or_default();
                        if let Some(out) =
                            rfd::FileDialog::new().add_filter(t!("Archivo HEX", "HEX file"), &["hex"]).set_file_name(name).save_file()
                        {
                            match crate::firmware::fix_file(&input, &out) {
                                Ok(msg) => self.push_log(msg, OKGREEN),
                                Err(e) => self.push_log(e, BAD),
                            }
                        }
                    }
                }
                let open = self.file.is_some() || self.memory_unsaved();
                if ui.add_enabled(open && self.busy.is_none(), egui::Button::new(t!("Limpiar memoria", "Clear memory"))).clicked() {
                    ui.close_menu();
                    self.ask_close_file();
                }
                ui.separator();
                if ui.button(t!("Salir", "Exit")).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button(t!("Chip", "Chip"), |ui| {
                if ui.button(t!("Ver lista de chips", "Show chip list")).clicked() {
                    ui.close_menu();
                    self.show_chip_list = true;
                }
                if ui.button(t!("Editar fusibles...", "Edit fuses...")).clicked() {
                    ui.close_menu();
                    self.sync_fuse_text();
                    self.show_fuses = true;
                }
                ui.menu_button(t!("Chips propios", "Custom chips"), |ui| {
                    if ui.button(t!("Nuevo chip vacío...", "New empty chip...")).clicked() {
                        ui.close_menu();
                        self.chip_editor = Some(crate::chip_editor::ChipEditor::blank());
                    }
                    if ui.button(tf!("Nuevo a partir de {}...", "New based on {}...", self.chip().name)).clicked() {
                        ui.close_menu();
                        self.chip_editor = Some(crate::chip_editor::ChipEditor::new(self.chip(), true));
                    }
                    let user: Vec<Chip> = self.chips.iter().filter(|c| c.user).cloned().collect();
                    if !user.is_empty() {
                        ui.separator();
                        ui.label(RichText::new(t!("Editar:", "Edit:")).color(GRAY));
                        for c in user {
                            if ui.button(format!("✏ {}", c.name)).clicked() {
                                ui.close_menu();
                                self.chip_editor = Some(crate::chip_editor::ChipEditor::new(&c, false));
                            }
                        }
                    }
                    ui.separator();
                    if ui.button(t!("Abrir la carpeta del archivo", "Open the file folder")).clicked() {
                        ui.close_menu();
                        let dir = crate::settings::data_dir();
                        let _ = std::fs::create_dir_all(&dir);
                        open_folder(&dir);
                    }
                });
                ui.separator();
                if ui.button(t!("Importar chip desde .atpack...", "Import a chip from an .atpack...")).clicked() {
                    ui.close_menu();
                    self.pick_atpack();
                }
                if ui.button(t!("Importar lista de chips (.cid)...", "Import chip list (.cid)...")).clicked() {
                    ui.close_menu();
                    if let Some(p) = rfd::FileDialog::new().add_filter(t!("Lista de chips", "Chip list"), &["cid"]).pick_file() {
                        match chipdb::import(&p) {
                            Ok(chips) => {
                                self.chips = chips;
                                self.chips_source = tf!(
                                    "lista propia de PicBrnCraft (importada de {})",
                                    "PicBrnCraft list (imported from {})",
                                    p.display()
                                );
                                self.s.cid_path = None;
                                self.s.save();
                                let name = self.s.chip.clone();
                                self.chip_idx = usize::MAX;
                                let idx = self.chips.iter().position(|c| c.name == name).unwrap_or(0);
                                self.select_chip(idx);
                                self.push_log(
                                    tf!(
                                        "{} chips importados de {} a la lista propia {}",
                                        "{} chips imported from {} into the app list {}",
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
            });
            ui.menu_button(t!("Programador", "Programmer"), |ui| {
                let idle = self.busy.is_none();
                let items: [(&str, Op); 5] = [
                    (t!("Programar", "Program"), Op::Program(self.image.clone(), self.program_options())),
                    (t!("Leer", "Read"), Op::Read),
                    (t!("Verificar HEX", "Verify HEX"), Op::Verify(self.image.clone())),
                    (t!("Verificar PIC", "Verify PIC"), Op::Blank),
                    (t!("Leer info del chip", "Read chip info"), Op::Info),
                ];
                for (label, op) in items {
                    if ui.add_enabled(idle, egui::Button::new(label)).clicked() {
                        ui.close_menu();
                        self.start(ctx, op);
                    }
                }
                if ui.add_enabled(idle, egui::Button::new(t!("Borrar...", "Erase..."))).clicked() {
                    ui.close_menu();
                    self.show_erase = true;
                }
                if ui.add_enabled(idle, egui::Button::new(t!("OSCAL / calibración...", "OSCAL / calibration..."))).clicked() {
                    ui.close_menu();
                    self.show_cal = true;
                }
                ui.separator();
                ui.menu_button(t!("Tipo de programador", "Programmer type"), |ui| {
                    self.programmer_choices(ui);
                });
                ui.menu_button(t!("Conexión y driver", "Connection and driver"), |ui| {
                    if ui.button(t!("Configurar conexión…", "Set up connection…")).clicked() {
                        ui.close_menu();
                        self.open_wizard(wizard::Kind::Driver);
                    }
                    if ui.button(t!("Ajustes avanzados…", "Advanced settings…")).clicked() {
                        ui.close_menu();
                        self.ports = protocol::list_ports_detailed();
                        self.show_port = true;
                    }
                });
                if !self.s.pk3() {
                    ui.menu_button(t!("Polaridad de reinicio", "Reset polarity"), |ui| {
                        if ui.radio(self.s.dtr_positive, t!("Positiva", "Positive")).clicked() {
                            self.s.dtr_positive = true;
                            self.s.save();
                        }
                        if ui.radio(!self.s.dtr_positive, t!("Negativa", "Negative")).clicked() {
                            self.s.dtr_positive = false;
                            self.s.save();
                        }
                    });
                    if ui.button(t!("Voltajes y tiempos...", "Voltages and timing...")).clicked() {
                        ui.close_menu();
                        self.show_power = true;
                    }
                    if ui.button(t!("Analizar firmware del programador...", "Analyze programmer firmware...")).clicked() {
                        ui.close_menu();
                        if let Some(p) = rfd::FileDialog::new().add_filter(t!("Firmware HEX", "Firmware HEX"), &["hex", "HEX"]).pick_file()
                        {
                            match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| hexfile::parse_intel_hex(&t)) {
                                Ok(map) => {
                                    let r = crate::firmware::analyze(&map);
                                    self.push_log(
                                        format!("{}: {}", p.display(), r.lines[0]),
                                        if r.known.is_some() { OKGREEN } else { BAD },
                                    );
                                    self.fw_report = Some((p, r));
                                }
                                Err(e) => self.push_log(e, BAD),
                            }
                        }
                    }
                }
                if self.s.pk3() && ui.button(t!("Importar firmware del PICkit 3...", "Import PICkit 3 firmware...")).clicked() {
                    ui.close_menu();
                    self.pick_pk3_firmware();
                }
                ui.separator();
                ui.checkbox(&mut self.icsp_mode, t!("Modo ICSP", "ICSP mode"));
                if ui.button(t!("Conexión ICSP...", "ICSP wiring...")).clicked() {
                    ui.close_menu();
                    self.show_icsp = true;
                }
                if ui.checkbox(&mut self.s.simulate, t!("Usar programador simulado", "Use simulated programmer")).changed() {
                    self.s.save();
                }
            });
            ui.menu_button(t!("Opciones", "Options"), |ui| {
                let mut changed = false;
                ui.label(RichText::new(t!("Al programar", "When programming")).color(GRAY));
                changed |= ui.checkbox(&mut self.s.erase_first, t!("Borrar antes de programar", "Erase before programming")).changed();
                changed |=
                    ui.checkbox(&mut self.s.verify_after, t!("Verificar después de programar", "Verify after programming")).changed();
                changed |= ui.checkbox(&mut self.s.ignore_blank, t!("Ignorar blank check", "Skip blank check")).changed();
                changed |= ui
                    .checkbox(&mut self.s.keep_cal, t!("Conservar calibración original (OSCCAL)", "Keep original calibration (OSCCAL)"))
                    .changed();
                changed |= ui
                    .checkbox(
                        &mut self.s.stamp_date,
                        t!("18F: anotar la fecha en el ID (IDLOC2..4)", "18F: write the date to the ID (IDLOC2..4)"),
                    )
                    .changed();
                ui.separator();
                ui.label(RichText::new(t!("Archivos y visor", "Files and viewer")).color(GRAY));
                changed |=
                    ui.checkbox(&mut self.s.auto_reload, t!("Recargar el archivo si cambia", "Reload the file when it changes")).changed();
                changed |= ui.checkbox(&mut self.s.save_full, t!("Guardar también las zonas en blanco", "Also save blank areas")).changed();
                ui.checkbox(&mut self.edit_hex, t!("Edición del visor (RW)", "Viewer editing (RW)"));
                ui.separator();
                ui.label(RichText::new(t!("Programador", "Programmer")).color(GRAY));
                changed |= ui
                    .checkbox(
                        &mut self.s.auto_check,
                        t!("Comprobar la placa al conectarla (sin voltajes)", "Check the board when plugged in (no voltages)"),
                    )
                    .changed();
                if changed {
                    self.s.save();
                }
            });
            ui.menu_button(t!("Ventana", "Window"), |ui| {
                ui.menu_button(t!("Tema", "Theme"), |ui| {
                    let options = [
                        (t!("Del sistema (el de Windows)", "System (Windows theme)"), theme::SYSTEM),
                        (t!("Claro", "Light"), theme::LIGHT),
                        (t!("Oscuro", "Dark"), theme::DARK),
                    ];
                    for (label, value) in options {
                        if ui.radio(self.s.theme == value, label).clicked() {
                            ui.close_menu();
                            self.s.theme = value.into();
                            self.s.save();
                            theme::set(value);
                        }
                    }
                });
                self.language_menu(ui, ctx);
            });
            ui.menu_button(t!("Ayuda", "Help"), |ui| {
                ui.menu_button(t!("Asistentes", "Wizards"), |ui| {
                    if ui.button(t!("Configurar el K150 (primer uso)", "Set up the K150 (first use)")).clicked() {
                        ui.close_menu();
                        self.open_wizard(wizard::Kind::Setup);
                    }
                    if ui.button(t!("Grabar un PIC paso a paso", "Program a PIC step by step")).clicked() {
                        ui.close_menu();
                        self.open_wizard(wizard::Kind::Burn);
                    }
                    if ui.button(t!("Añadir un chip nuevo", "Add a new chip")).clicked() {
                        ui.close_menu();
                        self.chip_editor = Some(crate::chip_editor::ChipEditor::new(self.chip(), true));
                    }
                });
                if ui.button(t!("Notas 16F887 y chipdata.cid", "Notes on 16F887 and chipdata.cid")).clicked() {
                    ui.close_menu();
                    self.show_notes = true;
                }
                if ui.button(t!("Protocolo", "Protocol")).clicked() {
                    ui.close_menu();
                    self.show_protocol = true;
                }
                ui.separator();
                if ui.button(t!("Buscar actualizaciones...", "Check for updates...")).clicked() {
                    ui.close_menu();
                    self.check_updates(ctx, true);
                }
                if ui.checkbox(&mut self.s.check_updates, t!("Buscar al abrir", "Check on start")).changed() {
                    self.s.save();
                }
                if let Some(path) = crate::diagnostics::path() {
                    if ui
                        .button(t!("Copiar ruta del registro", "Copy diagnostics log path"))
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        ctx.copy_text(path.display().to_string());
                        ui.close_menu();
                    }
                } else {
                    ui.label(t!("Registro de diagnóstico no disponible", "Diagnostics log unavailable"));
                }
                if ui.button(t!("Abrir carpeta de registros", "Open logs folder")).clicked() {
                    crate::diagnostics::open_dir();
                    ui.close_menu();
                }
                ui.separator();
                if ui.button(t!("Acerca de", "About")).clicked() {
                    ui.close_menu();
                    self.show_about = true;
                }
            });
        });
    }

    /// Selector de idioma: automático (el de Windows), español o inglés.
    fn language_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use crate::i18n::Lang;
        ui.menu_button(format!("{} Idioma · Language", egui_phosphor::regular::GLOBE), |ui| {
            let pack = crate::i18n::active_pack();
            let current = if pack.is_some() { None } else { crate::i18n::choice() };
            let options = [
                (t!("Automático (el de Windows)", "Automatic (Windows language)"), None),
                ("Español (es-GT)", Some(Lang::Es)),
                ("English (en-US)", Some(Lang::En)),
            ];
            for (label, value) in options {
                if ui.radio(pack.is_none() && current == value, label).clicked() {
                    ui.close_menu();
                    if let Err(e) = crate::i18n::choose(value) {
                        self.push_log(tf!("No se pudo guardar el idioma: {e}", "Could not save the language: {e}", e = e), BAD);
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title()));
                    if self.busy.is_none() {
                        self.status = t!("Listo", "Ready").into();
                    }
                }
            }
            // Idiomas extra: archivos .json en `lang\` junto al programa o en %APPDATA%\PicBrnCraft\idiomas
            for p in crate::i18n::packs() {
                if ui.radio(pack == Some(p.code.as_str()), format!("{} ({})", p.name, p.code)).clicked() {
                    ui.close_menu();
                    if let Err(e) = crate::i18n::choose_pack(&p.code) {
                        self.push_log(tf!("No se pudo guardar el idioma: {e}", "Could not save the language: {e}"), BAD);
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title()));
                    if self.busy.is_none() {
                        self.status = t!("Listo", "Ready").into();
                    }
                }
            }
        });
    }

    fn buttons(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use egui_phosphor::regular as ph;
        let idle = self.busy.is_none();
        ui.spacing_mut().item_spacing.y = 3.0;
        let size = Vec2::new(ui.available_width(), 32.0);
        // `primary`: botón relleno de color (la acción principal); los demás son neutros con el icono en su color.
        let big = |ui: &mut egui::Ui, icon: &str, text: &str, color: Color32, enabled: bool, primary: bool, hint: &str| -> bool {
            let fg = if !enabled {
                GRAY
            } else if primary {
                Color32::WHITE
            } else {
                color
            };
            let mut job = egui::text::LayoutJob::default();
            job.append(
                icon,
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::proportional(18.0),
                    color: fg,
                    valign: egui::Align::Center,
                    ..Default::default()
                },
            );
            job.append(
                text,
                8.0,
                egui::TextFormat {
                    font_id: egui::FontId::proportional(14.5),
                    color: if primary && enabled {
                        fg
                    } else if enabled {
                        DARK
                    } else {
                        GRAY
                    },
                    valign: egui::Align::Center,
                    ..Default::default()
                },
            );
            let b = egui::Button::new(job)
                .wrap_mode(egui::TextWrapMode::Truncate)
                .min_size(size)
                .fill(if primary && enabled { color } else { SILVER })
                .stroke(Stroke::new(1.0_f32, if primary && enabled { color } else { GRAY }));
            ui.add_enabled(enabled, b).on_hover_text(hint).clicked()
        };
        let blue = Color32::from_rgb(0x24, 0x57, 0xA6);
        ui.add_space(4.0);
        if big(
            ui,
            ph::MAGIC_WAND,
            t!("Asistente", "Wizard"),
            blue,
            idle,
            false,
            t!("Grabar un PIC paso a paso", "Program a PIC step by step"),
        ) {
            self.open_wizard(wizard::Kind::Burn);
        }
        ui.add_space(6.0);
        if big(
            ui,
            ph::LIGHTNING,
            t!("Programar", "Program"),
            Color32::from_rgb(0x30, 0x50, 0xA0),
            idle,
            true,
            t!("Programar el chip", "Program the chip"),
        ) {
            self.start(ctx, Op::Program(self.image.clone(), self.program_options()));
        }
        if big(ui, ph::DOWNLOAD_SIMPLE, t!("Leer", "Read"), NAVY, idle, false, t!("Leer el chip", "Read the chip")) {
            self.start(ctx, Op::Read);
        }
        if big(
            ui,
            ph::CHECK_CIRCLE,
            t!("Verificar HEX", "Verify HEX"),
            OKGREEN,
            idle,
            false,
            t!("Comparar el chip con la memoria", "Compare the chip with memory"),
        ) {
            self.start(ctx, Op::Verify(self.image.clone()));
        }
        if big(
            ui,
            ph::ERASER,
            t!("Borrar", "Erase"),
            Color32::from_rgb(0x90, 0x40, 0x00),
            idle,
            false,
            t!("Borrar o comprobar borrado", "Erase or check that it is erased"),
        ) {
            self.show_erase = true;
        }
        if big(
            ui,
            ph::CPU,
            t!("Verificar PIC", "Verify PIC"),
            Color32::from_rgb(0x00, 0x86, 0x99),
            idle,
            false,
            t!("Comprobar si el chip está en blanco", "Check whether the chip is blank"),
        ) {
            self.start(ctx, Op::Blank);
        }
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);
        if big(
            ui,
            ph::FOLDER_OPEN,
            t!("Cargar", "Load"),
            Color32::from_rgb(0xC0, 0x7A, 0x00),
            idle,
            false,
            t!("Cargar un archivo HEX", "Load a HEX file"),
        ) {
            if let Some(p) = rfd::FileDialog::new().add_filter(t!("Archivo HEX", "HEX file"), &["hex", "HEX"]).pick_file() {
                self.load_hex(p);
            }
        }
        if big(
            ui,
            ph::FLOPPY_DISK,
            t!("Guardar", "Save"),
            Color32::from_rgb(0x10, 0x68, 0xD8),
            true,
            false,
            t!("Guardar la memoria en un HEX", "Save memory to a HEX file"),
        ) {
            self.save_hex();
        }
        if big(
            ui,
            ph::ARROW_CLOCKWISE,
            t!("Recargar", "Reload"),
            Color32::from_rgb(0x00, 0x92, 0x70),
            idle,
            false,
            t!("Recargar el archivo HEX", "Reload the HEX file"),
        ) {
            self.reload();
        }
        if big(
            ui,
            ph::GIT_MERGE,
            t!("Fusionar", "Merge"),
            Color32::from_rgb(0x80, 0x30, 0xC8),
            idle,
            false,
            t!("Fusionar otro archivo HEX", "Merge another HEX file"),
        ) {
            self.merge_hex();
        }
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);
        if big(
            ui,
            ph::SLIDERS_HORIZONTAL,
            t!("Fusibles", "Fuses"),
            Color32::from_rgb(0xD0, 0x48, 0x10),
            true,
            false,
            t!("Editar fusibles", "Edit fuses"),
        ) {
            self.sync_fuse_text();
            self.show_fuses = true;
        }
        if big(ui, ph::GAUGE, "CALIB", Color32::from_rgb(0xC8, 0x20, 0x78), idle, false, t!("Leer o escribir OSCAL", "Read or write OSCAL"))
        {
            self.show_cal = true;
        }
        if big(
            ui,
            ph::INFO,
            t!("Info chip", "Chip info"),
            Color32::from_rgb(0x10, 0x68, 0xD8),
            idle,
            false,
            t!("Leer el ID y los fusibles del chip", "Read the chip ID and fuses"),
        ) {
            self.start(ctx, Op::Info);
        }
        if big(
            ui,
            ph::PLUGS,
            "ICSP",
            Color32::from_rgb(0x18, 0x90, 0x28),
            true,
            false,
            t!("Dónde conectar los cables para grabar el PIC en su circuito", "Where to connect the wires to program the PIC in circuit"),
        ) {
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
        let searching = !f.is_empty();
        // Al buscar, el reparto en grupos usa los favoritos que había al escribir: marcar una
        // estrella no mueve los resultados. Al cambiar el texto, la lista vuelve arriba.
        let filter_changed = self.favs_search.0 != f;
        if filter_changed {
            self.favs_search = (f.clone(), self.favs.clone());
        }
        let favs = if searching { &self.favs_search.1 } else { &self.favs };
        // Con el PICkit 3 solo se ofrecen los chips que admite; con la placa K150 sobran los que solo valen con él.
        let only_pk3 = self.s.pk3() && !self.s.simulate;
        // Oculto en la lista suele querer decir «la K150 no lo graba»: con el PICkit 3 se muestran.
        let mut groups = favorites::groups(&self.chips, favs, &f, only_pk3);
        for (_, chips) in &mut groups {
            chips.retain(
                |&i| if only_pk3 { crate::pk3_device::algorithm(&self.chips[i].name).is_some() } else { self.chips[i].board_takes() },
            );
        }
        groups.retain(|(_, chips)| !chips.is_empty());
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
                            .hint_text(format!(
                                "{} {}",
                                egui_phosphor::regular::MAGNIFYING_GLASS,
                                t!("buscar (ej. 16F88, 12F6, 18F45)", "search (e.g. 16F88, 12F6, 18F45)")
                            ))
                            .desired_width(f32::INFINITY),
                    );
                    if only_pk3 {
                        let text = t!("Solo los PIC que admite el PICkit 3", "Only the PICs the PICkit 3 supports");
                        ui.label(RichText::new(text).size(11.0).color(GRAY));
                    }
                    if self.chip_popup_focus {
                        search.request_focus();
                        self.chip_popup_focus = false;
                    }
                    // Enter elige el primer resultado.
                    if search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        pick = groups.first().and_then(|(_, v)| v.first().copied());
                    }
                    ui.horizontal(|ui| {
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
                            ui.label(
                                RichText::new(t!(
                                    "Ningún chip coincide. Puede añadirlo con ➕ Nuevo.",
                                    "No chip matches. You can add it with ➕ New."
                                ))
                                .color(GRAY),
                            );
                        }
                        for (group, indices) in &groups {
                            let in_favs = group == favorites::FAVORITES;
                            let title = if group == favorites::FAVORITES {
                                t!("★ Favoritos", "★ Favorites").to_string()
                            } else if group == favorites::OWN {
                                t!("✏ Chips propios", "✏ Custom chips").to_string()
                            } else if group == "Otros" {
                                t!("Otros", "Other").to_string()
                            } else {
                                format!("PIC{group}")
                            };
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
                                        let name = RichText::new(&c.name).monospace().size(14.0);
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
                                                ("★", gold, t!("Quitar de favoritos", "Remove from favorites"))
                                            } else {
                                                ("☆", GRAY, t!("Marcar como favorito", "Add to favorites"))
                                            };
                                            let b = egui::Button::new(RichText::new(icon).size(15.0).color(color)).frame(false);
                                            ui.add_space(8.0);
                                            if ui.add_sized([20.0, 20.0], b).on_hover_text(hint).clicked() {
                                                star = Some((c.name.clone(), in_favs));
                                            }
                                            let pins = if c.socket == "0pin" { "ICSP".to_string() } else { c.socket.replace("pin", "p") };
                                            let info = format!("{} pal · EE {} · {pins}", c.rom_size, c.eeprom_size);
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
                self.push_log(tf!("No se pudieron guardar los favoritos: {e}", "Could not save the favorites: {e}", e = e), BAD);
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

    /// Cuánto del programa y de la EEPROM ocupa lo cargado o leído.
    fn memory_bars(&self, ui: &mut egui::Ui, chip: &Chip) {
        let (words, eeprom) = self.image.memory_use(chip);
        // Como MPLAB: en los 18F el programa se cuenta en bytes.
        let (per_word, unit) = if chip.family() == crate::chipdb::CoreFamily::Bit16 { (2, "bytes") } else { (1, t!("palabras", "words")) };
        let rows = [
            (t!("Programa", "Program"), words * per_word, chip.rom_size as usize * per_word, unit),
            ("EEPROM", eeprom, chip.eeprom_size as usize, "bytes"),
        ];
        for (name, used, total, unit) in rows {
            if total == 0 {
                continue;
            }
            ui.label(RichText::new(format!("{name}: {used} / {total} {unit}")).color(DARK)).on_hover_text(tf!(
                "Libre: {} {unit}",
                "Free: {} {unit}",
                total.saturating_sub(used),
                unit = unit
            ));
            progress_bar(ui, used as f32 / total as f32, ui.available_width());
        }
        ui.add_space(4.0);
    }

    fn chip_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.label(RichText::new(t!("Selector de chip", "Chip selector")).strong());
        let c = self.chip();
        let mut current = if c.user { format!("✏ {}", c.name) } else { c.name.clone() };
        if !c.include && !(self.s.pk3() && !self.s.simulate) {
            // Quedó elegido al cambiar de programador: la lista del K150 no lo ofrece.
            current.push_str(t!("  (no es de K150)", "  (not for K150)"));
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
            if ui
                .small_button(format!("{} {}", egui_phosphor::regular::PLUS, t!("Nuevo", "New")))
                .on_hover_text(t!(
                    "Añadir un PIC que la lista no tiene (copia este como base)",
                    "Add a PIC missing from the list (copies this one)"
                ))
                .clicked()
            {
                self.chip_editor = Some(crate::chip_editor::ChipEditor::new(self.chip(), true));
            }
            if ui
                .small_button(format!("{} {}", egui_phosphor::regular::PENCIL_SIMPLE, t!("Editar", "Edit")))
                .on_hover_text(t!(
                    "Cambiar los parámetros de grabado de este chip (también los ocultos). Se guarda como versión propia",
                    "Change this chip's programming parameters (hidden ones too). Saved as your own version"
                ))
                .clicked()
            {
                self.chip_editor = Some(crate::chip_editor::ChipEditor::new(self.chip(), false));
            }
            if ui
                .small_button(format!("{} {}", egui_phosphor::regular::COPY, t!("Duplicar", "Duplicate")))
                .on_hover_text(t!("Crear otro chip a partir de este", "Create another chip from this one"))
                .clicked()
            {
                self.chip_editor = Some(crate::chip_editor::ChipEditor::new(self.chip(), true));
            }
        });
        let chip = self.chip().clone();
        ui.add_space(2.0);
        let icsp = egui::Button::new(
            RichText::new(format!("{} {}", egui_phosphor::regular::PLUGS, t!("Ver conexión ICSP", "Show ICSP wiring")))
                .color(Color32::from_rgb(0x24, 0x57, 0xA6)),
        )
        .fill(Color32::WHITE);
        if ui
            .add_sized([w, 26.0], icsp)
            .on_hover_text(t!("Dónde va cada cable del conector ICSP en este PIC", "Where each ICSP wire goes on this PIC"))
            .clicked()
        {
            self.show_icsp = true;
        }
        ui.add_space(4.0);
        let table = |ui: &mut egui::Ui| {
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
                row(ui, "ROM", tf!("{} palabras", "{} words", chip.rom_size));
                row(ui, "EEPROM", format!("{} bytes", chip.eeprom_size));
                row(ui, t!("Núcleo", "Core"), format!("{} · {}", chip.core_type, chip.family().label()));
                row(ui, t!("Tipo", "Type"), if chip.flash { "Flash".into() } else { "OTP / EPROM".to_string() });
                row(ui, "Chip ID", if chip.has_chip_id() { format!("{:04X}", chip.chip_id) } else { t!("sin ID", "no ID").into() });
                row(
                    ui,
                    t!("Encapsulado", "Package"),
                    if chip.socket == "0pin" { t!("solo ICSP", "ICSP only").into() } else { chip.socket.clone() },
                );
                row(ui, "ICSP", icsp_view::summary(&chip).into());
                let eff = self.s.apply(&chip);
                let mark = |changed: bool| if changed { t!(" (cambiado)", " (changed)") } else { "" };
                row(ui, t!("Encendido", "Power-up"), format!("{}{}", eff.power_sequence, mark(eff.power_sequence != chip.power_sequence)));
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
                row(ui, t!("Fusibles", "Fuses"), chip.blank_fuses().iter().map(|f| format!("{f:04X}")).collect::<Vec<_>>().join(" "));
                if chip.cal_word {
                    row(ui, t!("Calibración", "Calibration"), t!("OSCCAL en la última palabra", "OSCCAL in the last word").into());
                }
                if chip.cp_warn {
                    row(ui, t!("Aviso", "Warning"), t!("protección de código", "code protection").into());
                }
            });
        };
        self.memory_bars(ui, &chip);
        // Con poca altura la tabla se pliega para que el dibujo del zócalo quepa entero.
        if ui.ctx().screen_rect().height() < 900.0 {
            let title = tf!("Datos: ROM {} · EEPROM {}", "Data: ROM {} · EEPROM {}", chip.rom_size, chip.eeprom_size);
            egui::CollapsingHeader::new(title).id_salt("chip_info_folded").show(ui, table);
        } else {
            table(ui);
        }
        ui.add_space(6.0);
        if self.s.pk3() && !self.s.simulate {
            socket_tabs(ui, "PICkit 3", t!("Base ZIF", "ZIF board"), true, &mut self.icsp_mode);
            draw_pk3(ui, &chip, self.icsp_mode, chip.lvp_enabled(&self.image.fuses));
        } else if !chip.board_takes() {
            // La placa K150 no puede con este chip: nada de zócalo ni conector suyos.
            ui.label(
                RichText::new(tf!("El {} solo se programa con el PICkit 3", "The {} can only be programmed with the PICkit 3", chip.name))
                    .strong()
                    .color(BAD),
            );
            ui.add_space(4.0);
            if ui.button(t!("Usar el PICkit 3", "Use the PICkit 3")).clicked() {
                self.s.programmer = crate::settings::PICKIT3.into();
                self.s.simulate = false;
                self.board = None;
                self.s.save();
            }
        } else {
            let zif = !chip.icsp_only && chip.socket_pin1().is_some();
            socket_tabs(ui, "K150", t!("Zócalo ZIF", "ZIF socket"), zif, &mut self.icsp_mode);
            theme::keep(&ui.painter().clone(), || draw_socket(ui, &chip, self.icsp_mode));
        }
        ui.add_space(4.0);
        ui.label(RichText::new(tf!("Lista: {}", "List: {}", short(&self.chips_source, 38))).size(11.0).color(GRAY));
    }

    fn memory_view(&mut self, ui: &mut egui::Ui) {
        let chip = self.chip().clone();
        // Si no cabe todo en una fila, rótulos cortos; el archivo y los cambios van siempre debajo.
        let compact = ui.available_width() < 660.0;
        let labels = if compact {
            ["ROM", "EEPROM", "Config."]
        } else {
            [t!("ROM (programa)", "ROM (program)"), t!("EEPROM (datos)", "EEPROM (data)"), t!("Configuración", "Configuration")]
        };
        ui.horizontal(|ui| {
            for (t, label) in [Tab::Rom, Tab::Eeprom, Tab::Config].into_iter().zip(labels) {
                ui.selectable_value(&mut self.tab, t, RichText::new(label).size(14.0));
            }
            ui.add_space(12.0);
            self.ro_rw_toggle(ui, compact);
            if ui
                .small_button(format!(
                    "{} {}",
                    egui_phosphor::regular::NOTE_PENCIL,
                    if compact { "Editor…" } else { t!("Editor de código…", "Code editor…") }
                ))
                .on_hover_text(t!(
                    "Tablas de ROM y EEPROM (también con doble clic en el visor)",
                    "ROM and EEPROM tables (also by double-clicking the viewer)"
                ))
                .clicked()
            {
                self.open_code_editor();
            }
        });
        ui.horizontal(|ui| {
            let edits = self.edited_rom.len() + self.edited_ee.len();
            if edits > 0 {
                ui.label(RichText::new(tf!("{edits} cambio(s) sin grabar", "{edits} unwritten change(s)", edits = edits)).color(EDITED))
                    .on_hover_text(t!(
                        "Valores cambiados a mano (en naranja). Se graban con Programar o se guardan con Guardar.",
                        "Values changed by hand (orange). Write them with Program or keep them with Save."
                    ));
            }
            let f = self.file.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| t!("(sin archivo)", "(no file)").into());
            // Se corta por delante: lo que importa es el nombre, al final de la ruta.
            let chars = ((ui.available_width() - 70.0) / 8.0).max(12.0) as usize;
            ui.label(RichText::new(t!("Archivo:", "File:")).color(GRAY));
            let open = self.file.is_some() || self.memory_unsaved();
            let close = egui::Button::new(format!("{} {}", egui_phosphor::regular::X, t!("Limpiar", "Clear"))).small();
            let hint = t!(
                "Quitar el programa abierto y dejar la memoria en blanco (no borra el PIC ni el archivo)",
                "Remove the open program and blank the memory (does not erase the PIC or the file)"
            );
            if ui.add_enabled(open && self.busy.is_none(), close).on_hover_text(hint).clicked() {
                self.ask_close_file();
            }
            ui.add(egui::Label::new(RichText::new(short(&f, chars)).monospace().color(NAVY)).truncate()).on_hover_text(&f);
        });
        ui.separator();
        match self.tab {
            Tab::Rom => {
                let used = self.image.memory_use(&chip).0;
                ui.label(
                    RichText::new(tf!(
                        "{} de {} palabras con datos{}",
                        "{} of {} words with data{}",
                        used,
                        chip.rom_size,
                        if self.edit_hex {
                            t!(
                                " — clic en una palabra para editarla, doble clic para el editor de código",
                                " — click a word to edit it, double-click for the code editor"
                            )
                        } else {
                            t!(" — doble clic para abrir el editor de código", " — double-click to open the code editor")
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
                    ui.label(t!("Este chip no tiene EEPROM.", "This chip has no EEPROM."));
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
                    // ID y calibración en una línea; las palabras de configuración encabezan cada tarjeta.
                    ui.horizontal_wrapped(|ui| {
                        let id = self.image.id.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ");
                        ui.label(RichText::new("ID").color(GRAY));
                        ui.label(RichText::new(id).monospace().color(NAVY));
                        if let Some(c) = self.image.cal {
                            ui.add_space(12.0);
                            ui.label(RichText::new(t!("Calibración leída", "Calibration read")).color(GRAY));
                            ui.label(RichText::new(format!("{c:04X}")).monospace().color(NAVY));
                        }
                    });
                    self.config2_row(ui, &chip);
                    ui.add_space(4.0);
                    self.config_bits(ui, &chip);
                });
            }
        }
    }

    // ---------- Diálogos ----------

    fn dialogs(&mut self, ctx: &egui::Context) {
        let chip = self.chip().clone();
        if self.show_fuses {
            let mut open = true;
            egui::Window::new(t!("Editar fusibles", "Edit fuses"))
                .open(&mut open)
                .collapsible(false)
                .default_width(470.0)
                .max_height(560.0)
                .show(ctx, |ui| {
                    ui.label(RichText::new(tf!("{} — elija cada opción", "{} — choose each option", chip.name)).strong());
                    readable_dialog(ui);
                    ui.label(RichText::new(t!("ℹ junto al nombre: qué afecta y para qué sirve (clic para ver más). ⚠ en naranja: opciones que suelen causar fallas.", "ℹ next to a name: what it affects and what it is for (click for more). ⚠ in orange: options that often cause failures.")).color(DARK));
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
                                    ui.label(format!("{} (F{})", crate::i18n::label(&l.name), l.fuse + 1)).on_hover_text(crate::fusehelp::tooltip(&l.name));
                                    self.fuse_info_button(ui, li, &l.name);
                                });
                                let text = sel.map(|i| crate::i18n::label(&l.options[i].name).into_owned()).unwrap_or_else(|| t!("(otro)", "(other)").into());
                                egui::ComboBox::from_id_salt(("fl", li)).width(220.0).selected_text(text.clone()).show_ui(ui, |ui| {
                                    for (oi, o) in l.options.iter().enumerate() {
                                        let r = ui.selectable_label(sel == Some(oi), crate::i18n::label(&o.name));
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
                    ui.label(RichText::new(t!("Valor de los fusibles (hex)", "Fuse values (hex)")).strong());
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
                        if ui.button(t!("Valores en blanco del chip", "Chip blank values")).clicked() {
                            self.image.fuses = chip.blank_fuses();
                            self.sync_fuse_text();
                        }
                        if ui.button(t!("Cerrar", "Close")).clicked() {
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
            egui::Window::new(t!("Ajustes avanzados de conexión", "Advanced connection settings")).open(&mut open).collapsible(false).vscroll(true).default_width(520.0).show(ctx, |ui| {
                ui.label(t!("Puerto del programador", "Programmer port"));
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
                    if ui.button(t!("Buscar", "Scan")).clicked() {
                        self.ports = protocol::list_ports_detailed();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(t!("Velocidad", "Speed"));
                    for b in [9600u32, 19200, 38400, 57600] {
                        let text = if b == 19200 { tf!("{} (recomendada)", "{} (recommended)", b) } else { b.to_string() };
                        ui.radio_value(&mut self.s.baud, b, text);
                    }
                    if self.s.baud != 19200 && ui.button(t!("Restaurar 19200", "Restore 19200")).clicked() {
                        self.s.baud = 19200;
                    }
                });
                if self.s.baud != 19200 {
                    ui.label(
                        RichText::new(t!(
                            "El firmware de la placa trabaja a 19200 (cristal de 6 MHz); otra velocidad no está confirmada y lo normal es que no responda.",
                            "The board firmware runs at 19200 (6 MHz crystal); other speeds are unconfirmed and the board will most likely not answer."
                        ))
                        .small()
                        .color(Color32::from_rgb(0xA0, 0x50, 0x00)),
                    );
                }
                ui.horizontal(|ui| {
                    ui.label(t!("Polaridad de reinicio (DTR)", "Reset polarity (DTR)"));
                    ui.radio_value(&mut self.s.dtr_positive, true, t!("Positiva", "Positive"));
                    ui.radio_value(&mut self.s.dtr_positive, false, t!("Negativa", "Negative"));
                });
                ui.checkbox(&mut self.s.simulate, t!("Usar programador simulado (sin placa)", "Use simulated programmer (no board)"));
                ui.horizontal(|ui| {
                    ui.checkbox(
                        &mut self.s.usb_direct,
                        t!(
                            "PL2303 directo por USB (driver propio, sin puerto COM)",
                            "PL2303 over direct USB (built-in driver, no COM port)"
                        ),
                    );
                    if ui.button(t!("Guía del driver propio", "Built-in driver guide")).clicked() {
                        self.show_driver_guide = true;
                    }
                });
                if self.s.usb_direct {
                    let found = crate::pl2303::list();
                    if found.is_empty() {
                        ui.label(
                            RichText::new(t!(
                                "No hay ningún PL2303 con WinUSB: conecte la placa y siga la guía.",
                                "No PL2303 with WinUSB found: plug in the board and follow the guide."
                            ))
                            .color(BAD),
                        );
                    }
                    for a in found {
                        ui.label(
                            RichText::new(tf!(
                                "USB {:04X}:{:04X}  {}  revisión {} ({:04X})  driver {} {}",
                                "USB {:04X}:{:04X}  {}  revision {} ({:04X})  driver {} {}",
                                a.vid,
                                a.pid,
                                a.product,
                                a.revision(),
                                a.bcd_device,
                                a.driver,
                                if a.ready() {
                                    t!("› listo", "› ready")
                                } else {
                                    t!("› falta cambiarlo a WinUSB (vea la guía)", "› still needs WinUSB (see the guide)")
                                }
                            ))
                            .monospace()
                            .color(if a.ready() { OKGREEN } else { BAD }),
                        );
                    }
                }
                if self.ports.is_empty() && !self.s.usb_direct && !self.s.simulate {
                    ui.label(
                        RichText::new(t!(
                            "No se encontraron puertos serie: revise el cable y que el driver del chip USB-serie esté instalado",
                            "No serial ports found: check the cable and that the USB-serial driver is installed"
                        ))
                        .color(BAD),
                    );
                }
                ui.separator();
                ui.label(RichText::new(t!("Adaptadores USB-serie conectados", "Connected USB-serial adapters")).strong());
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
                    if ui.add_enabled(self.busy.is_none(), egui::Button::new(t!("Probar conexión", "Test connection"))).clicked() {
                        ping = true;
                    }
                    if ui.button(t!("Aceptar", "OK")).clicked() {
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
            let mut go = None;
            let mut cancel = false;
            let erase_chip = std::cell::Cell::new(self.erase_chip);
            let flash = chip.flash;
            message_modal(ctx, "erase_modal").show(ctx, |ui| {
                message_card(
                    ui,
                    if erase_chip.get() { Tone::Danger } else { Tone::Info },
                    t!("Borrar", "Erase"),
                    |ui| {
                        let mut v = erase_chip.get();
                        ui.radio_value(&mut v, false, t!("Comprobar borrado (blank check)", "Check that it is erased (blank check)"));
                        ui.radio_value(&mut v, true, t!("Borrar el chip", "Erase the chip"));
                        erase_chip.set(v);
                        if v {
                            ui.label(
                                RichText::new(t!(
                                    "Se pierde todo lo que tenga el chip (programa, EEPROM y fusibles).",
                                    "Everything on the chip is lost (program, EEPROM and fuses)."
                                ))
                                .color(GRAY),
                            );
                        }
                        if !flash {
                            ui.label(
                                RichText::new(t!(
                                    "Este chip no es Flash: solo se puede comprobar",
                                    "This chip is not Flash: it can only be checked"
                                ))
                                .color(BAD),
                            );
                        }
                    },
                    |ui| {
                        if dialog_button(ui, t!("Cancelar", "Cancel"), None).clicked() {
                            cancel = true;
                        }
                        let (label, tone) =
                            if erase_chip.get() { (t!("Borrar", "Erase"), Tone::Danger) } else { (t!("Comprobar", "Check"), Tone::Info) };
                        if dialog_button(ui, label, Some(tone)).clicked() {
                            go = Some(if erase_chip.get() { Op::Erase { check_id: true } } else { Op::Blank });
                        }
                    },
                );
            });
            self.erase_chip = erase_chip.get();
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                cancel = true;
            }
            if let Some(op) = go {
                self.show_erase = false;
                self.start(ctx, op);
            } else if cancel {
                self.show_erase = false;
            }
        }
        if self.show_cal {
            let mut open = true;
            let mut go = None;
            egui::Window::new(t!("OSCAL / calibración", "OSCAL / calibration")).open(&mut open).collapsible(false).resizable(false).show(
                ctx,
                |ui| {
                    if !chip.cal_word {
                        ui.label(
                            RichText::new(tf!("{} no usa palabra de calibración", "{} does not use a calibration word", chip.name))
                                .color(GRAY),
                        );
                    }
                    if let Some(c) = self.image.cal {
                        ui.label(RichText::new(tf!("Último valor leído: {c:04X}", "Last value read: {c:04X}", c = c)).monospace());
                    }
                    ui.horizontal(|ui| {
                        ui.label(t!("Valor OSCAL (hex)", "OSCAL value (hex)"));
                        ui.add(egui::TextEdit::singleline(&mut self.cal_text).desired_width(60.0).font(egui::TextStyle::Monospace));
                    });
                    if (0x3400..=0x34FF).contains(&u16::from_str_radix(self.cal_text.trim(), 16).unwrap_or(0)) {
                        ui.label(RichText::new(t!("RETLW (formato correcto)", "RETLW (valid format)")).color(OKGREEN));
                    }
                    ui.horizontal(|ui| {
                        if ui.add_enabled(self.busy.is_none(), egui::Button::new(t!("Leer", "Read"))).clicked() {
                            go = Some(Op::Info);
                        }
                        if ui.add_enabled(self.busy.is_none() && chip.cal_word, egui::Button::new(t!("Escribir", "Write"))).clicked() {
                            if let Ok(v) = u16::from_str_radix(self.cal_text.trim(), 16) {
                                go = Some(Op::WriteCal(v));
                            }
                        }
                        if ui.button(t!("Cerrar", "Close")).clicked() {
                            self.show_cal = false;
                        }
                    });
                },
            );
            if let Some(op) = go {
                self.start(ctx, op);
            }
            if !open {
                self.show_cal = false;
            }
        }
        if self.show_chip_list {
            let mut open = true;
            egui::Window::new(t!("Lista de chips", "Chip list")).open(&mut open).default_size([520.0, 420.0]).show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    egui::Grid::new("chips").striped(true).num_columns(5).show(ui, |ui| {
                        for h in ["Chip", "ROM", "EEPROM", t!("Núcleo", "Core"), t!("Zócalo", "Socket")] {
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
            egui::Window::new(t!("Firmware del programador", "Programmer firmware")).open(&mut open).default_width(620.0).show(ctx, |ui| {
                ui.label(RichText::new(path.display().to_string()).monospace().color(NAVY));
                ui.separator();
                for l in &report.lines {
                    let color =
                        if ["ACTIVADA", "no reconocido", "ENABLED", "not recognized"].iter().any(|k| l.contains(k)) { BAD } else { DARK };
                    ui.label(RichText::new(l).monospace().size(12.5).color(color));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(t!("Abrir para grabarlo en un 16F628A", "Open it to write it to a 16F628A")).clicked() {
                        load = true;
                    }
                    if ui.button(t!("Copiar informe", "Copy report")).clicked() {
                        ui.ctx().copy_text(report.lines.join("\n"));
                    }
                });
            });
            if load {
                if let Some(i) = self.chips.iter().position(|c| c.name.eq_ignore_ascii_case("16F628A")) {
                    self.select_chip(i);
                    self.load_hex(path.clone());
                    self.push_log(
                        t!(
                            "Firmware abierto para un 16F628A: grábelo con OTRA placa; esta no puede grabar su propio chip",
                            "Firmware opened for a 16F628A: write it with ANOTHER board; this one cannot program its own chip"
                        )
                        .into(),
                        NAVY,
                    );
                } else {
                    self.push_log(t!("La lista de chips no tiene el 16F628A", "The chip list has no 16F628A").into(), BAD);
                }
            }
            if !open {
                self.fw_report = None;
            }
        }
        if self.show_driver_guide {
            let mut open = true;
            egui::Window::new(t!("Driver propio para el PL2303", "Built-in driver for the PL2303"))
                .open(&mut open)
                .default_size([720.0, 500.0])
                .show(ctx, |ui| {
                    readable_dialog(ui);
                    doc_scroll(ui, |ui| doc_view(ui, crate::pl2303::guide()));
                });
            self.show_driver_guide = open;
        }
        if self.show_notes {
            let mut open = true;
            egui::Window::new(t!("Notas: 16F887, chipdata.cid y velocidad", "Notes: 16F887, chipdata.cid and speed"))
                .open(&mut open)
                .default_size([760.0, 540.0])
                .show(ctx, |ui| {
                    readable_dialog(ui);
                    doc_scroll(ui, |ui| doc_view(ui, crate::notes::text()));
                });
            self.show_notes = open;
        }
        if self.show_protocol {
            let mut open = true;
            egui::Window::new(t!("Protocolo", "Protocol")).open(&mut open).collapsible(false).default_width(520.0).show(ctx, |ui| {
                readable_dialog(ui);
                doc_scroll(ui, |ui| {
                    ui.label(RichText::new(t!("Protocolo serie P18A", "P18A serial protocol")).size(22.0).strong().color(NAVY));
                    ui.separator();
                    ui.add(
                        egui::Label::new(t!(
                            "Protocolo del firmware K150 (8N1, reinicio por DTR).",
                            "K150 firmware protocol (8N1, DTR reset)."
                        ))
                        .wrap(),
                    );
                    ui.add(
                        egui::Label::new(t!(
                            "Al reiniciar la placa envía 'B' y el tipo de firmware (3 = K150).",
                            "On reset the board sends 'B' and the firmware type (3 = K150)."
                        ))
                        .wrap(),
                    );
                    ui.add_space(6.0);
                    ui.label(RichText::new(t!("Cada operación", "Each operation")).strong());
                    for step in [
                        t!("'P' › 'P'", "'P' › 'P'"),
                        t!("configurar chip (3) › 'I'", "configure chip (3) › 'I'"),
                        t!("voltajes (4) › 'V'", "voltages on (4) › 'V'"),
                        t!("comando", "command"),
                        t!("voltajes apagados (5) › 'v'", "voltages off (5) › 'v'"),
                        t!("salir (1) › 'Q'", "quit (1) › 'Q'"),
                    ] {
                        ui.horizontal_top(|ui| {
                            ui.add_space(14.0);
                            ui.label(RichText::new("•").color(NAVY).strong());
                            ui.add(egui::Label::new(RichText::new(step).monospace().size(14.0)).wrap());
                        });
                    }
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add(
                        egui::Label::new(tf!(
                            "Programador elegido: {}  •  {} a {} baudios",
                            "Selected programmer: {}  •  {} at {} baud",
                            self.s.programmer,
                            self.s.port,
                            self.s.baud
                        ))
                        .wrap(),
                    );
                });
            });
            self.show_protocol = open;
        }
        if self.show_about {
            let mut open = true;
            egui::Window::new(t!("Acerca de", "About")).open(&mut open).collapsible(false).resizable(false).default_width(460.0).show(
                ctx,
                |ui| {
                    readable_dialog(ui);
                    egui::Frame::new().inner_margin(egui::Margin::symmetric(24, 18)).show(ui, |ui| {
                        ui.label(RichText::new(format!("PicBrnCraft {}", version_label())).size(24.0).strong().color(NAVY));
                        ui.separator();
                        ui.add(
                            egui::Label::new(t!(
                                "Programador de microcontroladores PIC para placas K150 y compatibles.",
                                "PIC microcontroller programmer for K150 and compatible boards."
                            ))
                            .wrap(),
                        );
                        ui.add(
                            egui::Label::new(t!(
                                "Habla directo con la placa (protocolo P18A); no necesita MicroBrn.",
                                "Talks to the board directly (P18A protocol); MicroBrn is not needed."
                            ))
                            .wrap(),
                        );
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(tf!("Lista de chips propia: {}", "App chip list: {}", crate::chipdb::own_db_path().display()))
                                .wrap(),
                        );
                        ui.add(
                            egui::Label::new(t!(
                                "También se usa desde la línea de comandos: PicBrnCraft cli help",
                                "It also works from the command line: PicBrnCraft cli help"
                            ))
                            .wrap(),
                        );
                    });
                },
            );
            self.show_about = open;
        }
    }

    /// Secuencia de encendido, ProgramDelay y prueba de voltajes sin chip.
    fn power_dialog(&mut self, ctx: &egui::Context, chip: &Chip) {
        let mut open = true;
        let mut go = None;
        egui::Window::new(t!("Voltajes y tiempos", "Voltages and timing")).open(&mut open).collapsible(false).default_width(480.0).show(ctx, |ui| {
            ui.label(
                RichText::new(tf!("{}: del chip {} y ProgramDelay {}", "{}: chip default {} and ProgramDelay {}", chip.name, chip.power_sequence, chip.program_delay)).strong(),
            );
            ui.label(t!("Los cambios valen para este chip y esta sesión; chipdata.cid no se toca.", "Changes apply to this chip and this session; chipdata.cid is not modified."));
            ui.add_space(4.0);
            let from_chip = tf!("Del chip ({})", "Chip default ({})", chip.power_sequence);
            let current = if self.s.power_override.is_empty() { from_chip.clone() } else { self.s.power_override.clone() };
            ui.horizontal(|ui| {
                ui.label(t!("Secuencia de encendido", "Power-up sequence"));
                egui::ComboBox::from_id_salt("power").width(250.0).selected_text(current).show_ui(ui, |ui| {
                    if ui.selectable_label(self.s.power_override.is_empty(), &from_chip).clicked() {
                        self.s.power_override = String::new();
                    }
                    for (name, what) in [
                        ("Vcc", t!("solo VCC", "VCC only")),
                        ("VccVpp1", t!("VCC, 8,2 ms, VPP1", "VCC, 8.2 ms, VPP1")),
                        ("VccVpp2", t!("VCC, 8,2 ms, VPP2", "VCC, 8.2 ms, VPP2")),
                        ("Vpp1Vcc", t!("VPP1, 8,2 ms, VCC (VPP primero)", "VPP1, 8.2 ms, VCC (VPP first)")),
                        ("Vpp2Vcc", t!("VPP2, 8,2 ms, VCC (VPP primero)", "VPP2, 8.2 ms, VCC (VPP first)")),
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
                RichText::new(t!("VPP1 = pin 1 del zócalo (MCLR de 28/40 pines). VPP2 = MCLR de los chips de 8/14/18 pines (inferido).", "VPP1 = socket pin 1 (MCLR of 28/40-pin chips). VPP2 = MCLR of 8/14/18-pin chips (inferred)."))
                    .color(GRAY)
                    .size(12.0),
            );
            ui.horizontal(|ui| {
                ui.label("ProgramDelay");
                let mut d = if self.s.delay_override > 0 { self.s.delay_override } else { chip.program_delay };
                if ui.add(egui::DragValue::new(&mut d).range(1..=255)).changed() {
                    self.s.delay_override = if d == chip.program_delay { 0 } else { d };
                }
                ui.label(tf!("≈ {:.1} ms por escritura (unidad ≈ 0,1 ms)", "≈ {:.1} ms per write (unit ≈ 0.1 ms)", d as f32 * 0.0987));
                if ui.button(t!("Del chip", "Chip default")).clicked() {
                    self.s.delay_override = 0;
                }
            });
            ui.separator();
            ui.label(RichText::new(t!("Prueba de voltajes", "Voltage test")).strong());
            ui.label(
                RichText::new(t!("SAQUE EL CHIP DEL ZÓCALO. Enciende VCC y VPP con la secuencia elegida y los deja encendidos para medirlos.", "REMOVE THE CHIP FROM THE SOCKET. Turns VCC and VPP on with the chosen sequence and leaves them on so you can measure."))
                    .color(BAD),
            );
            ui.horizontal(|ui| {
                ui.label(t!("Segundos", "Seconds"));
                ui.add(egui::DragValue::new(&mut self.s.vtest_secs).range(1..=120));
                if ui.add_enabled(self.busy.is_none(), egui::Button::new(t!("Encender y medir", "Turn on and measure"))).clicked() {
                    go = Some(Op::VoltageTest(self.s.vtest_secs));
                }
            });
            ui.add_space(4.0);
            if ui.button(t!("Cerrar", "Close")).clicked() {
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
                Ok(()) => eprintln!("{}", tf!("Captura guardada en {}", "Screenshot saved to {}", shot.path.display())),
                Err(e) => eprintln!("{}", tf!("No se pudo guardar la captura: {e}", "Could not save the screenshot: {e}", e = e)),
            }
            std::process::exit(0);
        }
        if shot.frames > 900 {
            eprintln!("{}", t!("No llegó la captura", "The screenshot never arrived"));
            std::process::exit(2);
        }
    }
}

fn open_folder(path: &std::path::Path) {
    #[cfg(windows)]
    let mut command = std::process::Command::new("explorer");
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = std::process::Command::new("xdg-open");
    let _ = command.arg(path).spawn();
}

impl eframe::App for App {
    /// PICBRNCRAFT_CLICK="x,y;=texto;<3": clics, texto escrito y retrocesos simulados dentro de
    /// una captura, uno cada 10 cuadros. `>x,y` es un clic derecho.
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
            let (mouse, part) = match part.strip_prefix('>') {
                Some(rest) => (egui::PointerButton::Secondary, rest),
                None => (egui::PointerButton::Primary, part),
            };
            let Some((Ok(x), Ok(y))) = part.split_once(',').map(|(x, y)| (x.trim().parse(), y.trim().parse())) else { continue };
            let pos = egui::pos2(x, y);
            let button = |pressed| egui::Event::PointerButton { pos, button: mouse, pressed, modifiers: Default::default() };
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
            if self.frames == 1 {
                crate::splash::progress(85);
            }
            if self.frames == 1 && crate::START_MAXIMIZED.load(std::sync::atomic::Ordering::Relaxed) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
            if self.frames == 3 {
                crate::splash::ready();
            }
            ctx.request_repaint();
        }
        // Una sola vez, con la ventana ya dibujada; las capturas no tocan la red.
        if self.frames == 2 && self.s.check_updates && self.shot.is_none() {
            self.check_updates(ctx, false);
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
                    self.port_menu(ui);
                    ui.label(RichText::new(format!(" {} ", self.s.programmer)).monospace().background_color(PANEL));
                    ui.label(
                        RichText::new(if self.icsp_mode { " ICSP " } else { t!(" ZÓCALO ", " SOCKET ") })
                            .monospace()
                            .background_color(PANEL),
                    );
                    let bar = (ui.available_width() * 0.25).clamp(100.0, 220.0);
                    progress_bar(ui, self.progress, bar);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("v{}", version_label())).monospace().color(DARK));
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
        // Plegado usa otro panel, así el desplegado conserva la altura que se le dio.
        let log = if self.log_collapsed {
            egui::TopBottomPanel::bottom("log_collapsed").resizable(false)
        } else {
            egui::TopBottomPanel::bottom("log")
                .resizable(true)
                .default_height(120.0)
                // Que el registro no deje sin sitio al visor cuando la ventana es baja.
                .max_height((ctx.screen_rect().height() * 0.3).max(90.0))
        };
        log.frame(egui::Frame::new().fill(Color32::WHITE).inner_margin(6.0).stroke(Stroke::new(1.0_f32, GRAY))).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            self.log_panel(ui);
        });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(0xF4, 0xF4, 0xEE)).inner_margin(8.0))
            .show(ctx, |ui| self.memory_view(ui));
        self.dialogs(ctx);
        self.driver_confirm_window(ctx);
        self.chip_editor_window(ctx);
        self.atpack_window(ctx);
        self.wizard_window(ctx);
        self.code_editor_window(ctx);
        self.fuse_info_window(ctx);
        self.config2_window(ctx);
        self.untested_window(ctx);
        self.hex_window(ctx);
        self.chip_id_window(ctx);
        self.icsp_window(ctx);
        self.notice_window(ctx);
        self.pk3_loading_window(ctx);
        self.update_window(ctx);
        self.close_window(ctx);
        crate::splash::overlay(ctx);
        self.take_screenshot(ctx);
    }
}

/// Barra de avance de la franja inferior. En reposo (0 %) es un cuadro blanco con el texto normal;
/// solo se rellena de color cuando hay avance. (`egui::ProgressBar` dibuja con 0 % un círculo
/// azul que tapa el texto.)
fn progress_bar(ui: &mut egui::Ui, progress: f32, width: f32) {
    let progress = progress.clamp(0.0, 1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, ui.spacing().interact_size.y), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    p.rect_filled(rect, 2.0, Color32::WHITE);
    let text = format!("{:.0}%", progress * 100.0);
    let font = egui::FontId::proportional(13.0);
    let inner = rect.shrink(1.0);
    p.text(rect.center(), egui::Align2::CENTER_CENTER, &text, font.clone(), DARK);
    if progress > 0.0 {
        let fill = egui::Rect::from_min_size(inner.min, Vec2::new(inner.width() * progress, inner.height()));
        p.rect_filled(fill, 1.0, Color32::from_rgb(0x30, 0x50, 0xA0));
        // El mismo texto en blanco, recortado a la parte rellena: se lee sobre los dos fondos.
        p.with_clip_rect(fill).text(rect.center(), egui::Align2::CENTER_CENTER, &text, font, Color32::WHITE);
    }
    p.rect_stroke(rect, 2.0, Stroke::new(1.0_f32, GRAY), egui::StrokeKind::Inside);
}

fn short(s: &str, n: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    if c.len() <= n {
        s.to_string()
    } else {
        format!("…{}", c[c.len() - n..].iter().collect::<String>())
    }
}

/// Tono de un cuadro de mensaje: decide el color de la cabecera, el icono y el botón principal.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Tone {
    Info,
    Warn,
    Danger,
}

impl Tone {
    fn color(self) -> Color32 {
        match self {
            Tone::Info => NAVY,
            Tone::Warn => Color32::from_rgb(0xB8, 0x55, 0x00),
            Tone::Danger => BAD,
        }
    }
    fn tint(self) -> Color32 {
        match self {
            Tone::Info => Color32::from_rgb(0xDC, 0xE3, 0xF3),
            Tone::Warn => Color32::from_rgb(0xFA, 0xE8, 0xD0),
            Tone::Danger => Color32::from_rgb(0xF5, 0xD9, 0xD6),
        }
    }
    fn icon(self) -> &'static str {
        if self == Tone::Info {
            "ℹ"
        } else {
            "⚠"
        }
    }
}

/// Botón de un cuadro de mensaje: con `Some(tono)` es el principal (relleno de color), sin tono el neutro.
pub(crate) fn dialog_button(ui: &mut egui::Ui, text: &str, tone: Option<Tone>) -> egui::Response {
    let b = match tone {
        Some(t) => egui::Button::new(RichText::new(text).strong().color(Color32::WHITE)).fill(t.color()),
        None => egui::Button::new(text),
    };
    ui.add(b.min_size(Vec2::new(112.0, 32.0)))
}

/// Cuadro de mensaje con un diseño común: cabecera de color con icono y título, cuerpo con margen y
/// pie con los botones a la derecha. En `buttons` se agrega primero el botón de la derecha (el neutro,
/// «Cancelar») y luego el de la acción.
fn message_card(ui: &mut egui::Ui, tone: Tone, title: &str, body: impl FnOnce(&mut egui::Ui), buttons: impl FnOnce(&mut egui::Ui)) {
    readable_dialog(ui);
    let w = (ui.ctx().screen_rect().width() - 48.0).min(540.0);
    let inner = w - 48.0;
    let r = 6;
    ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
    egui::Frame::new()
        .fill(tone.tint())
        .corner_radius(egui::CornerRadius { nw: r, ne: r, sw: 0, se: 0 })
        .inner_margin(egui::Margin::symmetric(24, 16))
        .show(ui, |ui| {
            ui.set_width(inner);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tone.icon()).size(28.0).color(tone.color()));
                ui.add(egui::Label::new(RichText::new(title).size(20.0).strong().color(tone.color())).wrap());
            });
        });
    let (line, _) = ui.allocate_exact_size(Vec2::new(w, 2.0), egui::Sense::hover());
    ui.painter().rect_filled(line, 0.0, tone.color());
    egui::Frame::new().inner_margin(egui::Margin::symmetric(24, 18)).show(ui, |ui| {
        ui.set_width(inner);
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 10.0);
        body(ui);
    });
    egui::Frame::new()
        .fill(Color32::from_black_alpha(16))
        .corner_radius(egui::CornerRadius { nw: 0, ne: 0, sw: r, se: r })
        .inner_margin(egui::Margin::symmetric(24, 12))
        .show(ui, |ui| {
            ui.set_width(inner);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), buttons);
        });
}

/// Modal sin margen propio: el diseño de `message_card` lo pone todo.
fn message_modal(ctx: &egui::Context, id: &str) -> egui::Modal {
    egui::Modal::new(egui::Id::new(id)).frame(egui::Frame::popup(&ctx.style()).inner_margin(0.0))
}

fn readable_modal(ctx: &egui::Context, id: &str) -> egui::Modal {
    egui::Modal::new(egui::Id::new(id)).frame(egui::Frame::popup(&ctx.style()).inner_margin(16.0))
}

fn readable_dialog(ui: &mut egui::Ui) {
    use egui::{FontId, TextStyle};
    let style = ui.style_mut();
    style.spacing.item_spacing.y = 10.0;
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.text_styles.insert(TextStyle::Body, FontId::proportional(16.0));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(15.0));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(22.0));
}

/// Desplazable con margen interior para texto de ayuda: la barra queda en el borde de la
/// ventana y el contenido respira a los lados en vez de quedar pegado.
fn doc_scroll(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let max_h = (ui.ctx().screen_rect().height() - 120.0).max(240.0);
    egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(max_h).show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin { left: 24, right: 24, top: 16, bottom: 20 }).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            add(ui);
        });
    });
}

/// Texto largo de ayuda con jerarquía: título, secciones numeradas (`1. …`), subtítulos
/// (línea corta que acaba en «:»), viñetas, listas numeradas con sangría, tablas en
/// monoespaciada y párrafos separados por las líneas en blanco del original.
fn doc_view(ui: &mut egui::Ui, text: &str) {
    ui.spacing_mut().item_spacing.y = 4.0;
    let lines: Vec<&str> = text.lines().collect();
    let has_title =
        lines.len() > 1 && lines[1].trim().is_empty() && lines[0].chars().count() < 90 && !lines[0].trim_end().ends_with(['.', ':']);
    let wrap = |ui: &mut egui::Ui, t: RichText| {
        ui.add(egui::Label::new(t).wrap());
    };
    let mut in_list = false;
    for (n, raw) in lines.iter().enumerate() {
        let line = raw.trim_end();
        let body = line.trim_start();
        let indent = line.len() - body.len();
        if body.is_empty() {
            ui.add_space(8.0);
            in_list = false;
            continue;
        }
        if n == 0 && has_title {
            wrap(ui, RichText::new(body).size(22.0).strong().color(NAVY));
            ui.add_space(2.0);
            ui.separator();
            continue;
        }
        let digits = body.chars().take_while(|c| c.is_ascii_digit()).count();
        let numbered = digits > 0 && body[digits..].starts_with(". ");
        if indent == 0 && numbered {
            ui.add_space(10.0);
            wrap(ui, RichText::new(body).size(18.0).strong().color(NAVY));
            ui.add_space(2.0);
            in_list = false;
        } else if indent == 0 && body.chars().count() < 70 && body.ends_with(':') && (n == 0 || lines[n - 1].trim().is_empty()) {
            ui.add_space(4.0);
            wrap(ui, RichText::new(body).strong());
            in_list = false;
        } else if indent >= 1 && (body.starts_with("• ") || numbered) {
            let (mark, rest) = if numbered {
                let cut = digits + 2;
                (body[..cut].trim_end().to_string(), body[cut..].trim_start())
            } else {
                ("•".to_string(), body[body.find(' ').unwrap_or(1)..].trim_start())
            };
            ui.horizontal_top(|ui| {
                ui.add_space(14.0);
                ui.add_sized([22.0, 0.0], egui::Label::new(RichText::new(mark).color(NAVY).strong()));
                ui.add(egui::Label::new(rest).wrap());
            });
            in_list = true;
        } else if in_list && indent >= 2 {
            ui.horizontal_top(|ui| {
                ui.add_space(14.0 + 22.0 + ui.spacing().item_spacing.x);
                ui.add(egui::Label::new(body).wrap());
            });
        } else if indent >= 1 && body.contains("  ") {
            ui.horizontal_top(|ui| {
                ui.add_space(14.0);
                ui.add(egui::Label::new(RichText::new(body).monospace().size(14.0).color(DARK)).wrap());
            });
            in_list = false;
        } else if indent >= 1 {
            ui.horizontal_top(|ui| {
                ui.add_space(14.0);
                ui.add(egui::Label::new(body).wrap());
            });
            in_list = false;
        } else {
            wrap(ui, RichText::new(body));
            in_list = false;
        }
    }
}

fn setup_style(ctx: &egui::Context) {
    theme::install(ctx);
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
    // Tamaños enteros: los fraccionarios (13,5) salen borrosos con el suavizado de Windows.
    use egui::{
        FontFamily::{Monospace, Proportional},
        FontId, TextStyle,
    };
    style.text_styles = [
        (TextStyle::Small, FontId::new(11.0, Proportional)),
        (TextStyle::Body, FontId::new(14.0, Proportional)),
        (TextStyle::Button, FontId::new(14.0, Proportional)),
        (TextStyle::Heading, FontId::new(19.0, Proportional)),
        (TextStyle::Monospace, FontId::new(14.0, Monospace)),
    ]
    .into();
    ctx.set_style(style);
}

/// Jumpers de la base ZIF: J1 (dos columnas, posiciones A, B y C) y J2 y J3 (patas 1, 2 y 3), a la altura a la que
/// están en la placa. El capuchón negro cubre lo que hay que puentear.
fn draw_jumpers(p: &egui::Painter, at: egui::Pos2, pitch: f32, [j1, j2, j3]: [&str; 3]) {
    let metal = Color32::from_rgb(0xD8, 0xDC, 0xE0);
    let cap = Color32::from_rgb(0x10, 0x10, 0x12);
    let step = 13.0;
    let title = |y: f32, name: &str, value: &str| {
        p.text(egui::pos2(at.x, y), egui::Align2::CENTER_CENTER, format!("{name}: {value}"), egui::FontId::monospace(11.0), Color32::WHITE);
    };
    let small = |pos: egui::Pos2, text: &str| {
        p.text(pos, egui::Align2::CENTER_CENTER, text, egui::FontId::monospace(9.0), Color32::from_gray(190));
    };
    let jumper = |a: egui::Pos2, b: egui::Pos2| {
        let r = egui::Rect::from_two_pos(a, b).expand(5.0);
        p.rect_filled(r, 2.0, cap);
        p.rect_stroke(r, 2.0, Stroke::new(1.0_f32, Color32::from_rgb(0xFF, 0xD8, 0x30)), egui::StrokeKind::Outside);
    };

    let y = at.y + 4.0;
    title(y - 8.0, "J1", j1);
    for (k, name) in ["A", "B", "C"].into_iter().enumerate() {
        let row = y + 8.0 + step * k as f32;
        let (left, right) = (egui::pos2(at.x - 6.0, row), egui::pos2(at.x + 6.0, row));
        if name == j1 {
            jumper(left, right);
        }
        p.circle_filled(left, 2.5, metal);
        p.circle_filled(right, 2.5, metal);
        small(egui::pos2(at.x + 19.0, row), name);
    }
    for (name, value, row) in [("J2", j2, 6.5), ("J3", j3, 13.0)] {
        // Con poco alto, los bloques no se acercan más de lo que miden.
        let y = at.y + (pitch * row).max(row * 8.7);
        title(y - 8.0, name, value);
        let pin = |n: u32| egui::pos2(at.x, y + 8.0 + step * (n - 1) as f32);
        let (first, second) = if value == "1-2" { (1, 2) } else { (2, 3) };
        jumper(pin(first), pin(second));
        for n in 1..=3 {
            p.circle_filled(pin(n), 2.5, metal);
            small(pin(n) + Vec2::new(14.0, 0.0), &n.to_string());
        }
    }
}

/// Dónde va el pin 1 y cómo quedan J1, J2 y J3 en la base ZIF, según la tabla impresa bajo la placa. En 28 y 40
/// patas está comprobado con un 16F887; la posición de los de 8 a 20 sale de una reseña de ese adaptador.
/// Dónde va este chip en la base ZIF del PICkit 3; `None` si solo se puede con el cable ICSP. Lo usan el dibujo
/// y las instrucciones del asistente, para que no se contradigan.
fn pk3_socket(chip: &Chip) -> Option<(u32, [&'static str; 3])> {
    match crate::icsp::support(chip) {
        crate::icsp::Support::Yes(pins) if pins.is_dip() => pk3_zif(pins.count),
        _ => None,
    }
}

fn pk3_zif(pins: u32) -> Option<(u32, [&'static str; 3])> {
    match pins {
        28 | 40 => Some((1, ["A", "2-3", "2-3"])),
        8 | 14 | 18 | 20 => Some((11, ["B", "2-3", "2-3"])),
        _ => None,
    }
}

/// Cómo poner el chip con el PICkit 3: en la base ZIF o cableado por ICSP.
fn draw_pk3(ui: &mut egui::Ui, chip: &Chip, icsp: bool, lvp: bool) {
    // Los pines de `icsp.rs` corrigen el encapsulado de la lista (hay chips de 20 patas marcados como de 14).
    let pins = match crate::icsp::support(chip) {
        crate::icsp::Support::Yes(pins) if pins.is_dip() => Some(pins),
        _ => None,
    };
    let warn = Color32::from_rgb(0xA0, 0x50, 0x00);
    let Some(pins) = pins else {
        ui.label(RichText::new(t!("La app no tiene los pines de este chip.", "The app does not have this chip's pins.")).color(warn));
        return;
    };
    if !icsp {
        let Some((pin1, jumpers)) = pk3_zif(pins.count) else {
            ui.label(
                RichText::new(t!(
                    "Este chip no va en la base ZIF: use el cable ICSP.",
                    "This chip does not fit the ZIF board: use the ICSP cable."
                ))
                .color(warn),
            );
            return;
        };
        let w = ui.available_width().min(270.0);
        let h = (ui.available_height() - 60.0).clamp(230.0, 360.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
        let p = ui.painter_at(rect);
        theme::keep(&p, || {
            p.rect_filled(rect, 6.0, Color32::from_rgb(0x8C, 0x24, 0x1C));
            draw_zif(&p, rect, chip, pin1, pins.count, Some(jumpers));
        });
        ui.label(
            RichText::new(t!("Compare con la tabla impresa bajo su base.", "Check it against the table printed under your board."))
                .size(11.0)
                .color(GRAY),
        );
        return;
    }
    theme::keep(&ui.painter().clone(), || draw_pk3_cable(ui, chip, &pins, lvp));
}

/// El PICkit 3 de frente con sus seis patas (la 1, junto a la flecha) y a qué pata del chip va cada cable.
fn draw_pk3_cable(ui: &mut egui::Ui, chip: &Chip, pins: &crate::icsp::Pins, lvp: bool) {
    let list = |v: &[u32]| {
        let joined = v.iter().map(u32::to_string).collect::<Vec<_>>().join(tr_and());
        if v.len() > 1 {
            tf!("patas {}", "pins {}", joined)
        } else {
            tf!("pata {}", "pin {}", joined)
        }
    };
    let w = ui.available_width().min(270.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 262.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6.0, Color32::WHITE);
    let dark = Color32::from_rgb(0x1A, 0x1A, 0x1A);
    let red = Color32::from_rgb(0xD3, 0x1F, 0x26);
    let text = |pos: egui::Pos2, align: egui::Align2, s: String, size: f32, color: Color32| {
        p.text(pos, align, s, egui::FontId::proportional(size), color);
    };
    text(
        egui::pos2(rect.center().x, rect.top() + 14.0),
        egui::Align2::CENTER_CENTER,
        tf!("PICkit 3 › {}", "PICkit 3 › {}", chip.name),
        13.0,
        dark,
    );

    // Cuerpo del PICkit 3, con su botón, sus tres LED y la flecha de la pata 1.
    let body = egui::Rect::from_min_size(rect.min + Vec2::new(10.0, 32.0), Vec2::new(72.0, 204.0));
    p.rect_filled(body, 14.0, red);
    p.circle_stroke(egui::pos2(body.center().x - 8.0, body.bottom() - 26.0), 11.0, Stroke::new(3.0_f32, dark));
    text(egui::pos2(body.center().x - 4.0, body.center().y - 8.0), egui::Align2::CENTER_CENTER, "PICkit 3".into(), 15.0, Color32::WHITE);
    for (k, (name, led)) in [
        ("POWER", Color32::from_rgb(0x40, 0xE0, 0x60)),
        ("ACTIVE", Color32::from_rgb(0x30, 0xA0, 0xFF)),
        ("STATUS", Color32::from_rgb(0xFF, 0xD8, 0x30)),
    ]
    .into_iter()
    .enumerate()
    {
        let y = body.center().y + 20.0 + 15.0 * k as f32;
        p.circle_filled(egui::pos2(body.left() + 14.0, y), 3.5, led);
        text(egui::pos2(body.left() + 22.0, y), egui::Align2::LEFT_CENTER, name.into(), 9.0, Color32::WHITE);
    }

    let rows: [f32; 6] = std::array::from_fn(|i| body.top() + 22.0 + 30.0 * i as f32);
    let center = (rows[0] + rows[5]) / 2.0;
    let tip = egui::pos2(body.right() - 4.0, center - 27.0);
    p.add(egui::Shape::convex_polygon(vec![tip, tip + Vec2::new(-10.0, -6.0), tip + Vec2::new(-10.0, 6.0)], Color32::WHITE, Stroke::NONE));
    text(tip + Vec2::new(-13.0, 0.0), egui::Align2::RIGHT_CENTER, t!("pata 1", "pin 1").into(), 10.0, Color32::WHITE);

    let start = body.right() + 46.0;
    let end = rect.right() - 8.0;
    icsp_view::pk3_header(&p, body.right(), center, &rows, end, lvp && pins.pgm.is_some());
    use crate::icsp::Signal;
    let wires = [
        ("1 MCLR/VPP", list(&[pins.vpp]), Signal::Vpp),
        ("2 VDD", list(pins.vdd), Signal::Vdd),
        ("3 VSS (GND)", list(pins.vss), Signal::Gnd),
        ("4 PGD", list(&[pins.pgd]), Signal::Pgd),
        ("5 PGC", list(&[pins.pgc]), Signal::Pgc),
        (
            "6 PGM (LVP)",
            pins.pgm.filter(|_| lvp).map_or_else(|| t!("sin conectar", "not connected").to_string(), |n| tf!("pata {n}", "pin {n}", n = n)),
            Signal::Nc,
        ),
    ];
    for (i, (signal, to, s)) in wires.into_iter().enumerate() {
        let (y, color) = (rows[i], icsp_view::pk3_color(s));
        // La pata 6 solo lleva cable si va a PGM.
        let wired = i < 5 || (lvp && pins.pgm.is_some());
        if wired {
            p.add(egui::Shape::convex_polygon(
                vec![egui::pos2(end + 4.0, y), egui::pos2(end - 5.0, y - 4.5), egui::pos2(end - 5.0, y + 4.5)],
                color,
                Stroke::NONE,
            ));
        }
        text(egui::pos2(start, y - 8.0), egui::Align2::LEFT_CENTER, signal.into(), 11.0, color);
        text(egui::pos2(end - 8.0, y + 9.0), egui::Align2::RIGHT_CENTER, to, 12.0, dark);
    }
    text(
        egui::pos2(rect.center().x, rect.bottom() - 12.0),
        egui::Align2::CENTER_CENTER,
        t!("La flecha del PICkit 3 marca la pata 1", "The arrow on the PICkit 3 marks pin 1").into(),
        11.0,
        dark,
    );
}

/// «11 y 32».
fn tr_and() -> &'static str {
    t!(" y ", " and ")
}

/// Resultado de grabar o borrar que espera el «Aceptar».
struct Notice {
    name: String,
    ok: bool,
    detail: String,
    /// Recién creado: falta llamar la atención en la barra de tareas.
    fresh: bool,
}

enum LogAction {
    Copy(String),
    CopyAll,
    Clear,
    OpenDir,
}

type LogSelection = (egui::text::CCursorRange, String);

fn log_menu(ui: &mut egui::Ui, line: Option<&str>, selection: Option<&LogSelection>, action: &mut Option<LogAction>) {
    ui.set_min_width(220.0);
    let mut item = |ui: &mut egui::Ui, text: &str, chosen: LogAction| {
        if ui.button(text).clicked() {
            *action = Some(chosen);
            ui.close_menu();
        }
    };
    if let Some((_, text)) = selection {
        item(ui, t!("Copiar selección", "Copy selection"), LogAction::Copy(text.clone()));
    }
    if let Some(line) = line {
        item(ui, t!("Copiar esta línea", "Copy this line"), LogAction::Copy(line.to_string()));
    }
    item(ui, t!("Copiar todo", "Copy all"), LogAction::CopyAll);
    item(ui, t!("Limpiar", "Clear"), LogAction::Clear);
    ui.separator();
    item(ui, t!("Abrir carpeta de registros", "Open logs folder"), LogAction::OpenDir);
}

/// Sitio del botón de una tarjeta de la franja: igual en todas, a la derecha y a la misma altura.
fn card_button_rect(ui: &egui::Ui) -> egui::Rect {
    let size = Vec2::new((ui.max_rect().width() * 0.4).clamp(96.0, 150.0), 26.0);
    egui::Rect::from_min_size(egui::pos2(ui.max_rect().right() - size.x, ui.max_rect().top() + 26.0), size)
}

/// El botón se dibuja aparte para que no estire la tarjeta.
fn card_button(ui: &mut egui::Ui, rect: egui::Rect, enabled: bool, button: egui::Button) -> egui::Response {
    let layout = egui::Layout::centered_and_justified(egui::Direction::LeftToRight);
    ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout)).add_enabled(enabled, button.truncate())
}

/// Fila «programador · ZIF | ICSP» sobre el dibujo: la etiqueta centrada y dos botones del mismo ancho, alineada con
/// la tarjeta de abajo. Sin `zif` el chip solo va por cable.
fn socket_tabs(ui: &mut egui::Ui, programmer: &str, zif_label: &str, zif: bool, icsp: &mut bool) {
    let width = ui.available_width().min(270.0);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(Vec2::new(width, 26.0), layout, |ui| {
        const LABEL: f32 = 62.0;
        let gap = ui.spacing().item_spacing.x;
        let button = Vec2::new((width - LABEL - 2.0 * gap) / 2.0, 24.0);
        ui.allocate_ui_with_layout(Vec2::new(LABEL, 26.0), layout, |ui| {
            ui.set_min_width(LABEL);
            ui.label(RichText::new(programmer).strong());
        });
        let tab = |ui: &mut egui::Ui, on: bool, enabled: bool, text: &str| {
            let text = if on { RichText::new(text).color(Color32::WHITE) } else { RichText::new(text) };
            let fill = if on { NAVY } else { Color32::from_rgb(0xF4, 0xF4, 0xEE) };
            ui.add_enabled_ui(enabled, |ui| ui.add_sized(button, egui::Button::new(text).fill(fill))).inner.clicked()
        };
        if tab(ui, zif && !*icsp, zif, zif_label) {
            *icsp = false;
        }
        if tab(ui, !zif || *icsp, true, t!("Cable ICSP", "ICSP cable")) {
            *icsp = true;
        }
    });
    ui.add_space(4.0);
}

/// Dibuja el zócalo ZIF de 40 pines con el chip colocado, o el conector ICSP.
fn draw_socket(ui: &mut egui::Ui, chip: &Chip, icsp: bool) {
    let w = ui.available_width().min(270.0);
    // El alto se adapta al espacio libre para que el zócalo se vea entero.
    // El conector ICSP mide lo que ocupa; el zócalo crece con el hueco.
    let cable = icsp || chip.icsp_only || chip.socket_pin1().is_none();
    // Debajo quedan la línea de la lista y, con la base del PICkit 3, su nota.
    let h = if cable { 270.0 } else { (ui.available_height() - 44.0).clamp(230.0, 360.0) };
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
                t!("Este chip solo se programa por ICSP", "This chip is programmed through ICSP only"),
                egui::FontId::proportional(12.0),
                Color32::from_rgb(0xA0, 0x50, 0x00),
            );
        }
        return;
    }
    draw_zif(&p, rect, chip, pin1.unwrap(), chip.pins().max(8), None);
}

/// Zócalo ZIF visto desde arriba: 20 ranuras por lado y el chip encima de las suyas. Con `jumpers` es la base ZIF
/// del PICkit 3, con J1, J2 y J3 a la derecha.
/// Cuerpo de un DIP visto desde arriba: el mismo en la base ZIF y en la ventana ICSP. `notch` es el color de lo que
/// hay debajo, que asoma por la muesca.
fn draw_dip_body(p: &egui::Painter, body: egui::Rect, k: f32, marks: bool, notch: Color32) {
    p.rect_filled(body, 3.0, Color32::from_rgb(0x16, 0x16, 0x18));
    p.rect_stroke(body, 3.0, Stroke::new(1.0_f32, Color32::from_gray(90)), egui::StrokeKind::Outside);
    p.rect_stroke(body.shrink(2.5), 2.0, Stroke::new(1.0_f32, Color32::from_gray(48)), egui::StrokeKind::Inside);
    // Las dos marcas redondas del molde en los chips largos.
    if marks {
        for y in [body.top() + 30.0 * k, body.bottom() - 30.0 * k] {
            p.circle_filled(egui::pos2(body.center().x, y), 5.0 * k, Color32::from_gray(10));
            p.circle_stroke(egui::pos2(body.center().x, y), 5.0 * k, Stroke::new(1.0_f32, Color32::from_gray(55)));
        }
    }
    // La muesca es una media luna hundida en el borde superior (como en el chip real), no una bolita que sobresale.
    let c = body.center_top();
    let r = 5.0 * k.max(0.7);
    let arc: Vec<egui::Pos2> = (0..=16)
        .map(|i| {
            let a = std::f32::consts::PI * i as f32 / 16.0;
            egui::pos2(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect();
    p.add(egui::Shape::convex_polygon(arc.clone(), notch, Stroke::NONE));
    p.add(egui::Shape::line(arc, Stroke::new(1.0_f32, Color32::from_gray(120))));
}

fn draw_zif(p: &egui::Painter, rect: egui::Rect, chip: &Chip, pin1: u32, pins: u32, jumpers: Option<[&str; 3]>) {
    let h = rect.height();
    let rows = pins / 2;
    let first = pin1 - 1;

    let yellow = Color32::from_rgb(0xFF, 0xD8, 0x30);
    let metal = Color32::from_rgb(0xD8, 0xDC, 0xE0);
    // Con jumpers, el zócalo se corre a la izquierda para hacerles sitio.
    let cx = if jumpers.is_some() { rect.left() + 128.0 } else { rect.center().x };
    let top = rect.top() + 40.0;
    let pitch = (h - 72.0) / 20.0;
    let row_y = |i: u32| top + pitch * (i as f32 + 0.5);
    // El ancho se encoge igual que el paso entre patas: así los chips no se deforman en ventanas bajas.
    // A 14,4 px de paso (zócalo de 360 px de alto) las proporciones son las reales.
    let k = (pitch / 14.4).clamp(0.5, 1.0);
    let half = k * if jumpers.is_some() { 40.0 } else { 50.0 }; // del centro a cada fila de ranuras
    let (lx, rx) = (cx - half, cx + half);

    p.text(
        egui::pos2(cx, rect.top() + 13.0),
        egui::Align2::CENTER_CENTER,
        if jumpers.is_some() { t!("Base ZIF del PICkit 3", "PICkit 3 ZIF board") } else { t!("Zócalo ZIF 40 pines", "40-pin ZIF socket") },
        egui::FontId::proportional(13.0),
        Color32::WHITE,
    );

    // Las ranuras de un ZIF son largas: admiten chips de 300 y de 600 milésimas.
    let slot_in = half * 0.36;
    // Cuerpo del zócalo, canal central y palanca.
    let body = egui::Rect::from_min_max(egui::pos2(lx - 22.0 * k, top - 12.0), egui::pos2(rx + 22.0 * k, top + pitch * 20.0 + 8.0));
    p.rect_filled(body, 8.0, Color32::from_rgb(0x00, 0x80, 0x80));
    p.rect_filled(
        egui::Rect::from_min_max(egui::pos2(cx - slot_in, top - 4.0), egui::pos2(cx + slot_in, top + pitch * 20.0)),
        2.0,
        Color32::from_rgb(0x00, 0x5C, 0x5C),
    );
    // Divisiones horizontales del zócalo ZIF: tres bloques (ranuras 1-4, 5-16 y 17-20), con la línea entre una ranura y la siguiente.
    for k in [4u32, 16] {
        let y = top + pitch * k as f32;
        p.line_segment(
            [egui::pos2(body.left() + 3.0, y), egui::pos2(body.right() - 3.0, y)],
            Stroke::new(1.5_f32, Color32::from_rgb(0x00, 0xB0, 0xB0)),
        );
    }
    let knob = egui::pos2(body.left() - 9.0 * k, body.top() + 2.0);
    p.line_segment([egui::pos2(body.left() + 2.0, body.top() + 22.0), knob], Stroke::new(4.0_f32, metal));
    p.circle_filled(knob, 5.5, metal);

    // Ranuras: todas visibles, las vacías apagadas.
    for i in 0..20u32 {
        for x in [lx - 7.0 * k, rx + 7.0 * k] {
            let inner = egui::pos2(cx + slot_in * (x - cx).signum(), row_y(i));
            let slot = egui::Rect::from_two_pos(inner, egui::pos2(x, row_y(i))).expand2(Vec2::new(0.0, pitch / 2.0 - 2.0));
            p.rect_filled(slot, 1.5, Color32::from_rgb(0x00, 0x34, 0x34));
            p.rect_stroke(slot, 1.5, Stroke::new(1.0_f32, Color32::from_rgb(0x70, 0xC8, 0xC8)), egui::StrokeKind::Inside);
        }
    }

    // Chip: patas metálicas dentro de sus ranuras y cuerpo negro encima.
    // 8 a 20 patas y los 28N miden 300 milésimas entre filas; 28W y 40, el doble.
    let narrow = pins < 28 || chip.socket.to_ascii_uppercase().contains("28N");
    // Como en el zócalo real: el ancho casi lo llena y las patas asoman a los dos lados.
    let chip_half = if narrow { half * 0.40 } else { half - 5.0 * k };
    let shoulder = chip_half + 5.0 * k;
    let leg_end = chip_half + k * if narrow { 10.0 } else { 14.0 };
    for i in first..first + rows {
        let y = row_y(i);
        for side in [-1.0_f32, 1.0] {
            // Hombro ancho pegado al cuerpo y punta fina hacia la ranura.
            for (from, to, tall) in [(chip_half, shoulder, pitch * 0.66), (shoulder, leg_end, pitch * 0.36)] {
                let leg =
                    egui::Rect::from_two_pos(egui::pos2(cx + side * from, y - tall / 2.0), egui::pos2(cx + side * to, y + tall / 2.0));
                p.rect_filled(leg, 1.0, metal);
            }
        }
    }
    let chip_rect = egui::Rect::from_min_max(
        egui::pos2(cx - chip_half, top + pitch * first as f32 + 0.5),
        egui::pos2(cx + chip_half, top + pitch * (first + rows) as f32 - 0.5),
    );
    draw_dip_body(p, chip_rect, k, rows >= 14, Color32::from_rgb(0x00, 0x5C, 0x5C));
    p.circle_filled(egui::pos2(chip_rect.left() + 6.0 * k, row_y(first)), 3.5 * k.max(0.7), yellow);

    // Nombre del chip a lo largo, como viene impreso; de lado solo en los cortos donde cabe.
    let label = |size: f32| p.layout_no_wrap(chip.name.clone(), egui::FontId::monospace(size), Color32::from_gray(215));
    let base = (k * if narrow { 11.0 } else { 15.0 }).max(9.0);
    let flat = label(base);
    // Letra más grande con la que el nombre cabe girado a lo largo del cuerpo.
    let fit = (chip_rect.height() - 10.0) / label(10.0).size().x * 10.0;
    if rows < 10 && flat.size().x + 4.0 <= chip_rect.width() {
        p.galley(chip_rect.center() - flat.size() / 2.0, flat, Color32::WHITE);
    } else if fit >= 8.5 {
        let name = label(base.min(fit));
        let size = name.size();
        let pos = chip_rect.center() + Vec2::new(-size.y / 2.0, size.x / 2.0);
        p.add(egui::epaint::TextShape::new(pos, name, Color32::WHITE).with_angle(-std::f32::consts::FRAC_PI_2));
    } else {
        // En los chips cortos de una ventana baja no cabe dentro: va en una etiqueta debajo (o encima, si no hay sitio).
        let name = label(11.0);
        let size = name.size() + Vec2::new(10.0, 4.0);
        let below = chip_rect.bottom() + size.y + 4.0 <= top + pitch * 20.0;
        let y = if below { chip_rect.bottom() + 4.0 + size.y / 2.0 } else { chip_rect.top() - 4.0 - size.y / 2.0 };
        let tag = egui::Rect::from_center_size(egui::pos2(cx, y), size);
        p.rect_filled(tag, 3.0, Color32::from_rgb(0x16, 0x16, 0x18));
        p.rect_stroke(tag, 3.0, Stroke::new(1.0_f32, Color32::from_gray(120)), egui::StrokeKind::Outside);
        p.galley(tag.center() - name.size() / 2.0, name, Color32::WHITE);
    }

    // Números del zócalo: solo los que ayudan a ubicar el chip.
    let last = first + rows - 1;
    for i in 0..20u32 {
        let mine = i == first || i == last;
        // Los extremos se omiten si quedarían encima de un número del chip.
        let crowded = i.abs_diff(first) < 2 || i.abs_diff(last) < 2;
        if !(mine || (i == 0 || i == 19) && !crowded) {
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

    if let Some(jumpers) = jumpers {
        draw_jumpers(p, egui::pos2(body.right() + 38.0, top), pitch, jumpers);
    }

    p.text(
        egui::pos2(rect.center().x, rect.bottom() - 12.0),
        egui::Align2::CENTER_CENTER,
        tf!("Pin 1 del chip en el pin {pin1} del zócalo", "Chip pin 1 at socket pin {pin1}", pin1 = pin1),
        egui::FontId::proportional(12.0),
        yellow,
    );
}
