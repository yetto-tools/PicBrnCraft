//! Ventana para añadir o corregir chips que la lista base no tiene. Lo guardado va a
//! `user_chips.cid` (formato chipdata.cid) y lo ven la ventana, la CLI y VS Code.
//!
//! La ventana guía a quien agrega un PIC: parte de un chip parecido (de ahí salen el núcleo, el
//! modo de borrado y la secuencia de encendido, que ninguna hoja de datos da), dice en qué
//! parte de la hoja de datos está cada valor y avisa de incoherencias antes de guardar.

use crate::chipdb::{self, Chip, FuseList, FuseOption, CORE_TYPES, POWER_SEQUENCES, SOCKETS};
use crate::gui::{dialog_button, Tone};
use egui::{Color32, RichText};
use egui_phosphor::regular as ph;

const NAVY: Color32 = Color32::from_rgb(0x00, 0x00, 0x80);
const BLUE: Color32 = Color32::from_rgb(0x24, 0x57, 0xA6);
const OK: Color32 = Color32::from_rgb(0x00, 0x70, 0x20);
const BAD: Color32 = Color32::from_rgb(0xB0, 0x10, 0x10);
const WARN: Color32 = Color32::from_rgb(0xB8, 0x55, 0x00);
const HINT: Color32 = Color32::from_gray(95);

pub enum Action {
    None,
    /// Guardar este chip (y el nombre que tenía antes, si se renombró).
    Save(Chip, Option<String>),
    /// Borrar el chip propio con este nombre.
    Delete(String),
    Close,
}

/// Una opción de una lista de fusibles tal como se edita: nombre y valor en hexadecimal.
#[derive(Clone, Debug, PartialEq)]
struct OptRow {
    name: String,
    value: String,
}

/// Una lista de fusibles tal como se edita (`fuse` desde 0 = FUSE1).
#[derive(Clone, Debug, PartialEq)]
struct ListRow {
    fuse: usize,
    name: String,
    opts: Vec<OptRow>,
}

fn rows_from_lists(lists: &[FuseList]) -> Vec<ListRow> {
    lists
        .iter()
        .map(|l| ListRow {
            fuse: l.fuse,
            name: l.name.clone(),
            opts: l.options.iter().map(|o| OptRow { name: o.name.clone(), value: format!("{:04X}", o.value) }).collect(),
        })
        .collect()
}

/// Convierte lo editado en listas del chip; el error dice cuál lista y por qué.
fn rows_to_lists(rows: &[ListRow]) -> Result<Vec<FuseList>, String> {
    let mut out = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let name = r.name.trim();
        if name.is_empty() || name.contains('"') {
            return Err(tf!(
                "Lista {n} de fusibles: el nombre no puede estar vacío ni llevar comillas",
                "Fuse list {n}: the name cannot be empty or contain quotes",
                n = i + 1
            ));
        }
        if r.opts.is_empty() {
            return Err(tf!("Lista «{name}»: agregue al menos una opción", "List “{name}”: add at least one option", name = name));
        }
        let mut options = Vec::new();
        for o in &r.opts {
            let on = o.name.trim();
            if on.is_empty() || on.contains('"') {
                return Err(tf!(
                    "Lista «{name}»: cada opción necesita un nombre, sin comillas",
                    "List “{name}”: every option needs a name, without quotes",
                    name = name
                ));
            }
            let value = u16::from_str_radix(o.value.trim().trim_start_matches("0x"), 16).map_err(|_| {
                tf!(
                    "Lista «{name}», opción «{on}»: el valor debe ser hexadecimal de hasta 4 dígitos (ej. 3FF7)",
                    "List “{name}”, option “{on}”: the value must be hexadecimal, up to 4 digits (e.g. 3FF7)",
                    name = name,
                    on = on
                )
            })?;
            options.push(FuseOption { name: on.to_string(), value });
        }
        out.push(FuseList { fuse: r.fuse, name: name.to_string(), options });
    }
    Ok(out)
}

pub struct ChipEditor {
    chip: Chip,
    /// Nombre del chip propio que se está editando (para renombrar o borrar).
    original: Option<String>,
    rom: String,
    eeprom: String,
    blank: String,
    chip_id: String,
    /// Listas de fusibles: filas del editor estructurado y su texto (vista «como texto»).
    rows: Vec<ListRow>,
    lists_text: String,
    lists_as_text: bool,
    raw: bool,
    message: String,
    /// Se edita un chip de la lista base (también los ocultos): se guarda como versión propia
    /// con el mismo nombre, que reemplaza al de la lista base.
    editing_base: Option<String>,
    /// Chip de referencia elegido en el selector y el que ya se copió.
    ref_pick: String,
    ref_all: bool,
    copied_from: Option<String>,
    /// Es un chip nuevo (no una edición): las advertencias de «parámetros sin confirmar» aplican.
    is_new: bool,
}

fn hex_u32(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim().trim_start_matches("0x").trim_start_matches("0X"), 16).ok()
}

/// Descripción de cada EraseMode, de `notes.rs` (sección 7) y MECHANICS.md.
fn erase_mode_text(n: u8) -> &'static str {
    match n {
        0 => t!("quita la protección estilo 16F84 (0x01, 0x07, 0x08)", "removes protection, 16F84 style (0x01, 0x07, 0x08)"),
        1 | 3 => t!("0x00 + 0x09, 66 ms", "0x00 + 0x09, 66 ms"),
        2 => t!("0x09, Load Configuration, 0x09 y 0x0B (el de los 16F88x)", "0x09, Load Configuration, 0x09 and 0x0B (the 16F88x one)"),
        4 => t!("borrado de 18F", "18F erase"),
        5 => t!("0x00 + 0x1F", "0x00 + 0x1F"),
        _ => t!("va al final de la memoria + 0x09, 66 ms (10F/12F5xx)", "goes to the end of memory + 0x09, 66 ms (10F/12F5xx)"),
    }
}

/// Nombres de hasta seis chips que cumplen `pred`, para «lo usan: …».
fn used_by(chips: &[Chip], pred: impl Fn(&Chip) -> bool) -> String {
    let names: Vec<&str> = chips.iter().filter(|c| pred(c)).map(|c| c.name.as_str()).collect();
    match names.len() {
        0 => t!("ninguno de la lista", "none in the list").to_string(),
        n if n <= 6 => names.join(", "),
        n => format!("{}… (+{})", names[..6].join(", "), n - 6),
    }
}

impl ChipEditor {
    /// Editar una copia de `from` (un chip de la lista o uno propio).
    pub fn new(from: &Chip, as_copy: bool) -> ChipEditor {
        let mut chip = from.clone();
        let original = if from.user && !as_copy { Some(from.name.clone()) } else { None };
        let editing_base = if !from.user && !as_copy { Some(from.name.clone()) } else { None };
        if as_copy {
            chip.name = format!("{}_nuevo", from.name);
        }
        chip.user = true;
        let is_new = original.is_none() && editing_base.is_none();
        ChipEditor {
            editing_base,
            rom: format!("{:X}", chip.rom_size),
            eeprom: format!("{:X}", chip.eeprom_size),
            blank: chip.fuse_blank.iter().map(|f| format!("{f:04X}")).collect::<Vec<_>>().join(" "),
            chip_id: format!("{:04X}", chip.chip_id),
            rows: rows_from_lists(&chip.lists),
            lists_text: chipdb::lists_to_text(&chip.lists),
            lists_as_text: false,
            chip,
            is_new,
            original,
            raw: false,
            message: String::new(),
            ref_pick: if as_copy { from.name.clone() } else { String::new() },
            ref_all: false,
            // Una copia ya parte de un chip real; solo el chip en blanco carece de referencia.
            copied_from: if as_copy { Some(from.name.clone()) } else { None },
        }
    }

    pub fn blank() -> ChipEditor {
        let mut e = ChipEditor::new(&Chip::empty("16FXXX"), false);
        // `Chip::empty` está marcado como propio; aquí aún no existe en la lista, es uno nuevo.
        e.original = None;
        e.is_new = true;
        e
    }

    /// Las listas según la vista activa (estructurada o texto).
    fn current_lists(&self) -> Result<Vec<FuseList>, String> {
        if self.lists_as_text {
            let (lists, bad) = chipdb::lists_from_text(&self.lists_text);
            if bad > 0 {
                return Err(tf!(
                    "{bad} línea(s) de fusibles no se entienden. Formato: LIST1 FUSE1 \"WDT\" \"Activado\"=3FFF \"Desactivado\"=3FF7",
                    "{bad} fuse line(s) not understood. Format: LIST1 FUSE1 \"WDT\" \"Enabled\"=3FFF \"Disabled\"=3FF7",
                    bad = bad
                ));
            }
            Ok(lists)
        } else {
            rows_to_lists(&self.rows)
        }
    }

    /// Arma el chip con lo escrito; devuelve el error si algo no se entiende.
    fn build(&self) -> Result<Chip, String> {
        let mut c = self.chip.clone();
        c.name = c.name.trim().to_uppercase();
        if c.name.is_empty() || c.name.contains(char::is_whitespace) {
            return Err(t!(
                "El nombre no puede estar vacío ni tener espacios (ej. 16F1827)",
                "The name cannot be empty or contain spaces (e.g. 16F1827)"
            )
            .into());
        }
        c.rom_size = hex_u32(&self.rom)
            .ok_or(t!("Tamaño de ROM: escriba un número hexadecimal (ej. 2000)", "ROM size: enter a hexadecimal number (e.g. 2000)"))?;
        if c.rom_size == 0 {
            return Err(t!("El tamaño de ROM no puede ser 0", "ROM size cannot be 0").into());
        }
        c.eeprom_size = hex_u32(&self.eeprom).ok_or(t!(
            "Tamaño de EEPROM: escriba un número hexadecimal (0 si no tiene)",
            "EEPROM size: enter a hexadecimal number (0 if none)"
        ))?;
        c.chip_id = hex_u32(&self.chip_id)
            .filter(|v| *v <= 0xFFFF)
            .ok_or(t!("ID del chip: 4 dígitos hexadecimales (FFFF si no tiene)", "Chip ID: 4 hexadecimal digits (FFFF if none)"))?
            as u16;
        let blank: Result<Vec<u16>, _> = self.blank.split_whitespace().map(|w| u16::from_str_radix(w, 16)).collect();
        c.fuse_blank = blank.map_err(|_| {
            t!(
                "Fusibles en blanco: palabras hexadecimales separadas por espacios (ej. 3FFF 3FFF)",
                "Blank fuses: hexadecimal words separated by spaces (e.g. 3FFF 3FFF)"
            )
        })?;
        if c.fuse_blank.is_empty() {
            return Err(t!("Fusibles en blanco: al menos una palabra (ej. 3FFF)", "Blank fuses: at least one word (e.g. 3FFF)").into());
        }
        c.lists = self.current_lists()?;
        c.user = true;
        Ok(c)
    }

    /// Avisos que no impiden guardar pero que conviene mirar antes de grabar un chip real.
    fn warnings(&self, c: &Chip) -> Vec<String> {
        let mut w = Vec::new();
        if self.is_new && self.copied_from.is_none() {
            w.push(t!(
                "Aún no eligió un chip de referencia: núcleo, borrado y encendido son los de un 16F88x. Elija un chip con la misma especificación de programación.",
                "You have not picked a reference chip yet: core, erase and power-up are those of a 16F88x. Pick a chip with the same programming specification."
            )
            .into());
        }
        if !c.has_chip_id() {
            w.push(
                t!(
                    "Sin ID de chip (0000 o FFFF): la app no comprobará que el chip del zócalo sea este.",
                    "No chip ID (0000 or FFFF): the app will not check that the chip in the socket is this one."
                )
                .into(),
            );
        }
        let mask = c.family().word_mask();
        for (i, f) in c.fuse_blank.iter().enumerate() {
            if f & !mask != 0 {
                w.push(tf!(
                    "Fusible en blanco {i}: {f:04X} usa más bits de los que tiene el núcleo ({})",
                    "Blank fuse {i}: {f:04X} uses more bits than the core has ({})",
                    c.family().label(),
                    i = i + 1,
                    f = f
                ));
            }
        }
        for l in &c.lists {
            if l.fuse >= c.fuse_blank.len() {
                w.push(tf!(
                    "«{name}» usa FUSE{n}, pero «Fusibles en blanco» solo tiene {len} palabra(s)",
                    "“{name}” uses FUSE{n}, but “Blank fuses” has only {len} word(s)",
                    name = l.name,
                    n = l.fuse + 1,
                    len = c.fuse_blank.len()
                ));
            }
            if l.mask() == 0 {
                w.push(tf!(
                    "«{name}» no cambia ningún bit: todas sus opciones valen lo mismo",
                    "“{name}” changes no bit: all its options have the same value",
                    name = l.name
                ));
            }
            if l.options.iter().any(|o| o.value & !mask != 0) {
                w.push(tf!(
                    "«{name}» tiene un valor con más bits de los que tiene el núcleo ({})",
                    "“{name}” has a value with more bits than the core has ({})",
                    c.family().label(),
                    name = l.name
                ));
            }
        }
        for (i, a) in c.lists.iter().enumerate() {
            for b in &c.lists[i + 1..] {
                if a.fuse == b.fuse && a.mask() & b.mask() != 0 {
                    w.push(tf!(
                        "«{a}» y «{b}» cambian los mismos bits de FUSE{n}",
                        "“{a}” and “{b}” change the same bits of FUSE{n}",
                        a = a.name,
                        b = b.name,
                        n = a.fuse + 1
                    ));
                }
            }
        }
        w
    }

    /// Copia de `from` lo que dice cómo se graba, sin tocar nombre, encapsulado, memorias ni ID
    /// (esos salen de la hoja de datos del chip nuevo).
    fn copy_programming(&mut self, from: &Chip) {
        let c = &mut self.chip;
        c.core_type = from.core_type.clone();
        c.power_sequence = from.power_sequence.clone();
        c.erase_mode = from.erase_mode;
        c.program_delay = from.program_delay;
        c.program_tries = from.program_tries;
        c.panel_sizing = from.panel_sizing;
        c.flash = from.flash;
        c.cal_word = from.cal_word;
        c.band_gap = from.band_gap;
        c.fuse_blank = from.fuse_blank.clone();
        c.lists = from.lists.clone();
        self.blank = from.fuse_blank.iter().map(|f| format!("{f:04X}")).collect::<Vec<_>>().join(" ");
        self.rows = rows_from_lists(&from.lists);
        self.lists_text = chipdb::lists_to_text(&from.lists);
        self.copied_from = Some(from.name.clone());
    }

    pub fn show(&mut self, ctx: &egui::Context, chips: &[Chip]) -> Action {
        let mut action = Action::None;
        let mut open = true;
        let title = match (&self.original, &self.editing_base) {
            (Some(n), _) => tf!("Chip propio: {n}", "Custom chip: {n}", n = n),
            (None, Some(n)) => tf!("Editar {n} (se guarda como versión propia)", "Edit {n} (saved as your own version)", n = n),
            _ => t!("Nuevo chip propio", "New custom chip").to_string(),
        };
        let screen_h = ctx.screen_rect().height();
        let width = (ctx.screen_rect().width() - 40.0).clamp(560.0, 720.0);
        egui::Window::new(title)
            .id(egui::Id::new("chip_editor"))
            .open(&mut open)
            .default_width(width)
            .max_width(width + 40.0)
            .show(ctx, |ui| {
                // El pie (estado y botones) tiene que verse también en una ventana baja.
                let body_h = (screen_h - 270.0).clamp(140.0, 900.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(t!(
                                "Parámetros de grabado del K150 (mismo formato que chipdata.cid). Se guarda en su lista propia; la lista base no se toca.",
                                "K150 programming parameters (same format as chipdata.cid). Saved to your own list; the base list is not modified."
                            ))
                            .size(12.0)
                            .color(HINT),
                        )
                        .wrap(),
                    );
                });
                ui.checkbox(&mut self.raw, t!("Ver como texto (bloque chipdata.cid)", "View as text (chipdata.cid block)"));
                ui.separator();
                let mut scroll = egui::ScrollArea::vertical().max_height(body_h).auto_shrink([false, true]);
                // Solo para capturas: PICBRNCRAFT_EDITOR_SCROLL=px baja la lista para ver las secciones de abajo.
                if let Some(px) = std::env::var("PICBRNCRAFT_EDITOR_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
                    scroll = scroll.vertical_scroll_offset(px);
                }
                scroll.show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.set_width((ui.available_width() - 10.0).max(0.0));
                    if self.raw {
                        let text = match self.build() {
                            Ok(c) => c.to_cid_block(),
                            Err(e) => format!("; {e}\n{}", self.chip.to_cid_block()),
                        };
                        if ui.button(format!("{} {}", ph::COPY, t!("Copiar bloque", "Copy block"))).clicked() {
                            ui.ctx().copy_text(text.clone());
                        }
                        let mut shown = text.as_str();
                        ui.add(egui::TextEdit::multiline(&mut shown).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY));
                        return;
                    }
                    self.body(ui, chips);
                });
                ui.separator();
                self.footer(ui, &mut action);
            });
        if !open {
            action = Action::Close;
        }
        action
    }

    fn body(&mut self, ui: &mut egui::Ui, chips: &[Chip]) {
        if let Some(n) = &self.editing_base {
            ui.add(
                egui::Label::new(
                    RichText::new(tf!(
                        "Está editando {n} de la lista base{}. Al guardar con el mismo nombre, su versión reemplaza a la original; \
                         para volver a la original, abra el chip y use «Quitar cambios».",
                        "You are editing {n} from the base list{}. Saving under the same name replaces the original with your version; \
                         to get the original back, open the chip and use “Discard changes”.",
                        if self.chip.include { "" } else { t!(" (oculto, INCLUDE=N)", " (hidden, INCLUDE=N)") },
                        n = n
                    ))
                    .size(12.5)
                    .color(BLUE),
                )
                .wrap(),
            );
        }
        if self.is_new {
            self.guide(ui);
            self.reference(ui, chips);
        }
        card(ui, ph::IDENTIFICATION_CARD, t!("Identificación", "Identification"), |ui| {
            egui::Grid::new("chip_id_grid").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                field(ui, t!("Nombre", "Name"), t!("Como en la hoja de datos, sin espacios (ej. 16F1827).", "As in the datasheet, no spaces (e.g. 16F1827)."), |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.chip.name).desired_width(170.0));
                });
                field(
                    ui,
                    t!("ID del chip (hex)", "Chip ID (hex)"),
                    t!(
                        "Tabla «Device ID» de la especificación de programación del chip (Memory Programming Specification). Los 5 bits bajos son la revisión: la app los ignora al comparar, ponga 0. 0000 o FFFF = sin ID.",
                        "“Device ID” table in the chip's programming specification (Memory Programming Specification). The low 5 bits are the revision: the app ignores them when comparing, enter 0. 0000 or FFFF = no ID."
                    ),
                    |ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.chip_id).desired_width(80.0).font(egui::TextStyle::Monospace));
                    },
                );
                field(
                    ui,
                    t!("Encapsulado (zócalo)", "Package (socket)"),
                    t!(
                        "Pines del chip (Pin Diagram de la hoja de datos). 28N y 28W se deducen de sus nombres como DIP-28 angosto y ancho; «0pin» = no cabe en el zócalo.",
                        "Chip pin count (datasheet Pin Diagram). 28N and 28W are inferred from their names as narrow and wide DIP-28; “0pin” = does not fit the socket."
                    ),
                    |ui| combo(ui, "socket", &mut self.chip.socket, &SOCKETS),
                );
            });
        });
        card(ui, ph::MEMORY, t!("Memoria", "Memory"), |ui| {
            egui::Grid::new("chip_mem_grid").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                let rom = hex_u32(&self.rom);
                field(
                    ui,
                    t!("ROM (palabras, hex)", "ROM (words, hex)"),
                    t!(
                        "Memoria de programa en palabras: Device Overview › Program Memory de la hoja de datos, pasada a hexadecimal (8192 palabras = 2000).",
                        "Program memory in words: datasheet Device Overview › Program Memory, converted to hexadecimal (8192 words = 2000)."
                    ),
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.rom).desired_width(80.0).font(egui::TextStyle::Monospace));
                            match rom {
                                Some(v) => ui.label(tf!("= {} palabras", "= {} words", v)),
                                None => ui.label(RichText::new(t!("no es hexadecimal", "not hexadecimal")).color(BAD)),
                            };
                        });
                    },
                );
                let ee = hex_u32(&self.eeprom);
                field(
                    ui,
                    t!("EEPROM (bytes, hex)", "EEPROM (bytes, hex)"),
                    t!(
                        "Memoria de datos EEPROM en bytes: Device Overview › Data EEPROM, en hexadecimal (256 bytes = 100). 0 si no tiene.",
                        "Data EEPROM in bytes: Device Overview › Data EEPROM, in hexadecimal (256 bytes = 100). 0 if none."
                    ),
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.eeprom).desired_width(80.0).font(egui::TextStyle::Monospace));
                            match ee {
                                Some(v) => ui.label(tf!("= {} bytes", "= {} bytes", v)),
                                None => ui.label(RichText::new(t!("no es hexadecimal", "not hexadecimal")).color(BAD)),
                            };
                        });
                    },
                );
            });
        });
        card(ui, ph::LIGHTNING, t!("Cómo se graba", "How it is programmed"), |ui| {
            match (&self.copied_from, self.is_new) {
                (Some(n), true) => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(tf!(
                                "{} Copiado de {n}. Compare cada valor con la especificación de programación del chip nuevo.",
                                "{} Copied from {n}. Compare every value with the new chip's programming specification.",
                                ph::INFO,
                                n = n
                            ))
                            .size(12.5)
                            .color(BLUE),
                        )
                        .wrap(),
                    );
                }
                (None, true) => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{} {}",
                                ph::WARNING,
                                t!(
                                    "Estos valores son los de un 16F88x. Elija un chip de referencia arriba.",
                                    "These values are those of a 16F88x. Pick a reference chip above."
                                )
                            ))
                            .size(12.5)
                            .color(WARN),
                        )
                        .wrap(),
                    );
                }
                _ => {}
            }
            egui::Grid::new("chip_prog_grid").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                let core = self.chip.core_type.clone();
                field_extra(
                    ui,
                    t!("Núcleo (CoreType)", "Core (CoreType)"),
                    t!(
                        "No sale de ninguna hoja de datos: elige las rutinas del firmware K150. Use el de un chip con la misma especificación de programación.",
                        "It is not in any datasheet: it picks the K150 firmware routines. Use the one of a chip with the same programming specification."
                    ),
                    Some(tf!("Lo usan: {}", "Used by: {}", used_by(chips, |c| c.core_type.eq_ignore_ascii_case(&core)))),
                    |ui| combo(ui, "core", &mut self.chip.core_type, &CORE_TYPES),
                );
                let seq = self.chip.power_sequence.clone();
                field_extra(
                    ui,
                    t!("Secuencia de encendido", "Power-up sequence"),
                    t!(
                        "Orden en que se encienden VCC y VPP. Se toma de un chip parecido. Qué salida de VPP va a qué pin está inferido (VPP1 = MCLR de los de 28 y 40 pines) y Vpp1Vcc no se ha probado en la placa.",
                        "Order in which VCC and VPP are turned on. Take it from a similar chip. Which VPP output goes to which pin is inferred (VPP1 = MCLR of the 28 and 40 pin ones) and Vpp1Vcc has not been tested on the board."
                    ),
                    Some(tf!("Lo usan: {}", "Used by: {}", used_by(chips, |c| c.power_sequence.eq_ignore_ascii_case(&seq)))),
                    |ui| combo(ui, "power", &mut self.chip.power_sequence, &POWER_SEQUENCES),
                );
                let em = self.chip.erase_mode;
                field_extra(
                    ui,
                    t!("Modo de borrado", "Erase mode"),
                    t!(
                        "Es un modo del firmware P18A, no un dato de la hoja. Copie el de un chip con la misma especificación de programación.",
                        "It is a P18A firmware mode, not a datasheet value. Copy the one of a chip with the same programming specification."
                    ),
                    Some(tf!("Lo usan: {}", "Used by: {}", used_by(chips, |c| c.erase_mode == em))),
                    |ui| {
                        egui::ComboBox::from_id_salt("erase_mode")
                            .width(380.0)
                            .selected_text(format!("{} — {}", em, erase_mode_text(em)))
                            .show_ui(ui, |ui| {
                                for n in 0..=7u8 {
                                    if ui.selectable_label(em == n, format!("{} — {}", n, erase_mode_text(n))).clicked() {
                                        self.chip.erase_mode = n;
                                    }
                                }
                            });
                    },
                );
                field(
                    ui,
                    t!("ProgramDelay (≈0,1 ms)", "ProgramDelay (≈0.1 ms)"),
                    t!(
                        "Espera tras cada escritura. Tiempo de programación de la especificación (TPROG o TPINT) ÷ 0,0987 ms, con algo de margen.",
                        "Wait after each write. Programming time from the specification (TPROG or TPINT) ÷ 0.0987 ms, with some margin."
                    ),
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut self.chip.program_delay).range(1..=255));
                            ui.label(format!("≈ {:.1} ms", self.chip.program_delay as f32 * 0.0987));
                        });
                    },
                );
                field(
                    ui,
                    t!("Tipo de memoria", "Memory type"),
                    t!(
                        "Flash o EEPROM se borran; sin marcar (OTP, UV) el chip solo se puede comprobar, no borrar.",
                        "Flash or EEPROM can be erased; unticked (OTP, UV) the chip can only be checked, not erased."
                    ),
                    |ui| {
                        ui.checkbox(&mut self.chip.flash, t!("Flash (borrable)", "Flash (erasable)"));
                    },
                );
                field(
                    ui,
                    t!("Calibración", "Calibration"),
                    t!(
                        "Marque lo que la hoja de datos mencione: calibración del oscilador (OSCAL, en una palabra de ROM tipo RETLW) y calibración BandGap.",
                        "Tick what the datasheet mentions: oscillator calibration (OSCAL, in a RETLW-type ROM word) and BandGap calibration."
                    ),
                    |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut self.chip.cal_word, t!("Calibración en ROM (OSCAL)", "Calibration in ROM (OSCAL)"));
                            ui.checkbox(&mut self.chip.band_gap, "BandGap");
                        });
                    },
                );
            });
        });
        self.fuses_card(ui);
        egui::CollapsingHeader::new(RichText::new(t!("Opciones avanzadas", "Advanced options")).strong()).default_open(false).show(ui, |ui| {
            egui::Grid::new("chip_adv_grid").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                field(
                    ui,
                    t!("Visibilidad y avisos", "Visibility and warnings"),
                    t!(
                        "«Solo ICSP» muestra el conector en vez del zócalo; «Aviso de protección» lo muestra en la ficha del chip; «Visible» lo deja en la lista.",
                        "“ICSP only” shows the connector instead of the socket; “Protection warning” shows it in the chip card; “Shown” keeps it in the list."
                    ),
                    |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut self.chip.icsp_only, t!("Solo ICSP", "ICSP only"));
                            ui.checkbox(&mut self.chip.cp_warn, t!("Aviso de protección", "Protection warning"));
                            ui.checkbox(&mut self.chip.include, t!("Visible en la lista (INCLUDE=Y)", "Shown in the list (INCLUDE=Y)"));
                        });
                    },
                );
                field(
                    ui,
                    "ProgramFlag2 / PanelSizing",
                    t!(
                        "El firmware P18A del K150 los recibe pero nunca los lee: no hacen nada. Se guardan por compatibilidad con chipdata.cid.",
                        "The K150 P18A firmware receives them but never reads them: they do nothing. They are kept for chipdata.cid compatibility."
                    ),
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut self.chip.program_tries).range(0..=255));
                            ui.add(egui::DragValue::new(&mut self.chip.panel_sizing).range(0..=255));
                        });
                    },
                );
            });
        });
    }

    /// Qué hay que sacar de la hoja de datos y qué no.
    fn guide(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(
            RichText::new(format!("{} {}", ph::BOOK_OPEN, t!("¿Qué necesito de la hoja de datos?", "What do I need from the datasheet?")))
                .strong()
                .color(NAVY),
        )
        .default_open(self.copied_from.is_none())
        .show(ui, |ui| {
            let step = |ui: &mut egui::Ui, n: &str, text: &str| {
                ui.horizontal_top(|ui| {
                    ui.add_sized([20.0, 0.0], egui::Label::new(RichText::new(n).strong().color(NAVY)));
                    ui.add(egui::Label::new(text).wrap());
                });
            };
            step(
                ui,
                "1.",
                t!(
                    "Hoja de datos del chip, Device Overview: memoria de programa (palabras), EEPROM (bytes) y pines.",
                    "Chip datasheet, Device Overview: program memory (words), EEPROM (bytes) and pins."
                ),
            );
            step(
                ui,
                "2.",
                t!(
                    "Especificación de programación (Memory Programming Specification): Device ID, valor de las palabras de configuración con el chip borrado y tiempos de programación.",
                    "Programming specification (Memory Programming Specification): Device ID, configuration word value when erased, and programming times."
                ),
            );
            step(
                ui,
                "3.",
                t!(
                    "Registro «Configuration Word» de la hoja: la tabla de bits para armar las listas de fusibles.",
                    "“Configuration Word” register in the datasheet: the bit table to build the fuse lists."
                ),
            );
            step(
                ui,
                "4.",
                t!(
                    "Núcleo, modo de borrado y encendido NO están en ninguna hoja: se copian de un chip con la misma especificación de programación (selector de abajo).",
                    "Core, erase mode and power-up are in no datasheet: copy them from a chip with the same programming specification (selector below)."
                ),
            );
            step(
                ui,
                "5.",
                t!(
                    "Antes de grabar por primera vez, use «Info chip» (lee el ID y los fusibles, no graba) para comprobar que el ID coincide.",
                    "Before programming for the first time, use “Chip info” (reads the ID and fuses, does not write) to check that the ID matches."
                ),
            );
        });
    }

    /// «Partir de un chip parecido»: copia núcleo, borrado, encendido y fusibles de un chip de la lista.
    fn reference(&mut self, ui: &mut egui::Ui, chips: &[Chip]) {
        card(ui, ph::COPY, t!("Partir de un chip parecido", "Start from a similar chip"), |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(t!(
                        "Lo más seguro es copiar los parámetros de grabado de un chip de su misma familia y cambiar solo lo que dice la hoja de datos: nombre, encapsulado, memorias, ID y fusibles.",
                        "The safest way is to copy the programming parameters of a chip of the same family and change only what the datasheet says: name, package, memories, ID and fuses."
                    ))
                    .size(12.5)
                    .color(HINT),
                )
                .wrap(),
            );
            let family = self.chip.family_group();
            let same: Vec<&Chip> = chips.iter().filter(|c| !c.user && c.family_group() == family).collect();
            let list: Vec<&Chip> = if self.ref_all || same.is_empty() { chips.iter().filter(|c| !c.user).collect() } else { same.clone() };
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("ref_chip")
                    .width(160.0)
                    .selected_text(if self.ref_pick.is_empty() {
                        t!("Elegir chip…", "Pick a chip…").to_string()
                    } else {
                        self.ref_pick.clone()
                    })
                    .show_ui(ui, |ui| {
                        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            for c in &list {
                                if ui.selectable_label(self.ref_pick == c.name, &c.name).clicked() {
                                    self.ref_pick = c.name.clone();
                                }
                            }
                        });
                    });
                let target = chips.iter().find(|c| c.name == self.ref_pick).cloned();
                if dialog_button(ui, t!("Copiar parámetros", "Copy parameters"), Some(Tone::Info)).clicked() {
                    if let Some(t) = &target {
                        self.copy_programming(t);
                    }
                }
                ui.checkbox(&mut self.ref_all, t!("Mostrar todos", "Show all"));
            });
            if !self.ref_all && !same.is_empty() {
                ui.label(
                    RichText::new(tf!(
                        "Se muestran los de la familia {f}; marque «Mostrar todos» para ver los demás.",
                        "Showing the {f} family; tick “Show all” to see the rest.",
                        f = family
                    ))
                    .size(11.5)
                    .color(HINT),
                );
            }
        });
    }

    fn fuses_card(&mut self, ui: &mut egui::Ui) {
        card(ui, ph::SLIDERS_HORIZONTAL, t!("Fusibles", "Fuses"), |ui| {
            egui::Grid::new("chip_blank_grid").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                field(
                    ui,
                    t!("Fusibles en blanco", "Blank fuses"),
                    t!(
                        "Valor de cada palabra de configuración con el chip borrado (en la especificación de programación, normalmente 3FFF en 14 bits). Una palabra por fusible, separadas por espacio.",
                        "Value of each configuration word when the chip is erased (in the programming specification, usually 3FFF for 14 bits). One word per fuse word, separated by spaces."
                    ),
                    |ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.blank).desired_width(260.0).font(egui::TextStyle::Monospace));
                    },
                );
            });
            ui.add(
                egui::Label::new(
                    RichText::new(t!(
                        "Cada lista es un campo del registro «Configuration Word» (WDT, oscilador…). El valor de cada opción es la palabra completa con ese campo elegido y los demás bits como en blanco. Ejemplo: con blanco 3FFF, WDT activado = 3FFF y desactivado = 3FF7 (cambia el bit 3).",
                        "Each list is a field of the “Configuration Word” register (WDT, oscillator…). Each option's value is the whole word with that field chosen and the other bits as in blank. Example: with blank 3FFF, WDT enabled = 3FFF and disabled = 3FF7 (bit 3 changes)."
                    ))
                    .size(12.0)
                    .color(HINT),
                )
                .wrap(),
            );
            let was_text = self.lists_as_text;
            ui.checkbox(&mut self.lists_as_text, t!("Editar como texto (formato chipdata.cid)", "Edit as text (chipdata.cid format)"));
            if self.lists_as_text != was_text {
                if self.lists_as_text {
                    if let Ok(l) = rows_to_lists(&self.rows) {
                        self.lists_text = chipdb::lists_to_text(&l);
                    }
                } else {
                    let (lists, bad) = chipdb::lists_from_text(&self.lists_text);
                    if bad > 0 {
                        self.lists_as_text = true;
                        self.message = tf!(
                            "{bad} línea(s) no se entienden: corríjalas antes de volver a la vista por campos",
                            "{bad} line(s) not understood: fix them before going back to the field view",
                            bad = bad
                        );
                    } else {
                        self.rows = rows_from_lists(&lists);
                    }
                }
            }
            if self.lists_as_text {
                ui.add(
                    egui::TextEdit::multiline(&mut self.lists_text)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(8)
                        .desired_width(f32::INFINITY),
                );
                return;
            }
            let fuse_words = self.blank.split_whitespace().count().max(1);
            let mut remove = None;
            let blank0 = self.blank.split_whitespace().next().unwrap_or("3FFF").to_string();
            for (i, l) in self.rows.iter_mut().enumerate() {
                egui::Frame::new().fill(Color32::from_black_alpha(10)).corner_radius(4).inner_margin(egui::Margin::symmetric(10, 8)).show(
                    ui,
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{}", i + 1)).strong().color(NAVY));
                            ui.add(
                                egui::TextEdit::singleline(&mut l.name)
                                    .hint_text(t!("Campo (ej. WDT)", "Field (e.g. WDT)"))
                                    .desired_width(170.0),
                            );
                            egui::ComboBox::from_id_salt(("fuse_word", i))
                                .width(80.0)
                                .selected_text(format!("FUSE{}", l.fuse + 1))
                                .show_ui(ui, |ui| {
                                    for f in 0..fuse_words.max(l.fuse + 1) {
                                        if ui.selectable_label(l.fuse == f, format!("FUSE{}", f + 1)).clicked() {
                                            l.fuse = f;
                                        }
                                    }
                                });
                            let mask =
                                l.opts.iter().map(|o| u16::from_str_radix(o.value.trim(), 16).ok()).collect::<Option<Vec<u16>>>().map(
                                    |v| {
                                        let and = v.iter().fold(0xFFFFu16, |a, x| a & x);
                                        let or = v.iter().fold(0u16, |a, x| a | x);
                                        and ^ or
                                    },
                                );
                            if let Some(m) = mask {
                                ui.label(
                                    RichText::new(tf!("bits que cambia: {m:04X}", "bits it changes: {m:04X}", m = m))
                                        .size(11.5)
                                        .color(HINT),
                                );
                            }
                            if ui.small_button(ph::TRASH).on_hover_text(t!("Quitar esta lista", "Remove this list")).clicked() {
                                remove = Some(i);
                            }
                        });
                        let mut rm_opt = None;
                        // egui no parte en líneas grupos de widgets: se reparten a mano según el ancho.
                        let per_row = ((ui.available_width() / 232.0) as usize).max(1);
                        for (ci, chunk) in l.opts.chunks_mut(per_row).enumerate() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                for (k, o) in chunk.iter_mut().enumerate() {
                                    egui::Frame::new()
                                        .fill(Color32::from_black_alpha(10))
                                        .corner_radius(3)
                                        .inner_margin(egui::Margin::symmetric(4, 3))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 3.0;
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut o.name)
                                                        .hint_text(t!("Opción", "Option"))
                                                        .desired_width(110.0),
                                                );
                                                ui.label("=");
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut o.value)
                                                        .desired_width(42.0)
                                                        .char_limit(4)
                                                        .font(egui::TextStyle::Monospace),
                                                );
                                                if ui
                                                    .small_button(ph::X)
                                                    .on_hover_text(t!("Quitar esta opción", "Remove this option"))
                                                    .clicked()
                                                {
                                                    rm_opt = Some(ci * per_row + k);
                                                }
                                            });
                                        });
                                }
                            });
                        }
                        if ui.small_button(format!("{} {}", ph::PLUS, t!("Opción", "Option"))).clicked() {
                            l.opts.push(OptRow { name: String::new(), value: blank0.clone() });
                        }
                        if let Some(j) = rm_opt {
                            l.opts.remove(j);
                        }
                    },
                );
            }
            if let Some(i) = remove {
                self.rows.remove(i);
            }
            if ui.button(format!("{} {}", ph::PLUS, t!("Agregar lista de fusibles", "Add fuse list"))).clicked() {
                self.rows.push(ListRow {
                    fuse: 0,
                    name: String::new(),
                    opts: vec![OptRow { name: String::new(), value: blank0.clone() }, OptRow { name: String::new(), value: blank0 }],
                });
            }
        });
    }

    fn footer(&mut self, ui: &mut egui::Ui, action: &mut Action) {
        let built = self.build();
        match &built {
            Ok(c) => {
                ui.add(
                    egui::Label::new(
                        RichText::new(tf!(
                            "{} {}: ROM {} palabras, EEPROM {} bytes, {} fusible(s), {} lista(s) de opciones",
                            "{} {}: ROM {} words, EEPROM {} bytes, {} fuse word(s), {} option list(s)",
                            ph::CHECK_CIRCLE,
                            c.name,
                            c.rom_size,
                            c.eeprom_size,
                            c.fuse_count(),
                            c.lists.len()
                        ))
                        .color(OK),
                    )
                    .wrap(),
                );
                let warns = self.warnings(c);
                if !warns.is_empty() {
                    egui::ScrollArea::vertical().max_height(70.0).id_salt("chip_warns").show(ui, |ui| {
                        for w in &warns {
                            ui.add(egui::Label::new(RichText::new(format!("{} {w}", ph::WARNING)).size(12.5).color(WARN)).wrap());
                        }
                    });
                }
            }
            Err(e) => {
                ui.add(egui::Label::new(RichText::new(format!("{} {e}", ph::X_CIRCLE)).color(BAD)).wrap());
            }
        }
        if !self.message.is_empty() {
            ui.add(egui::Label::new(RichText::new(&self.message).color(BAD)).wrap());
        }
        ui.add_space(4.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if dialog_button(ui, t!("Cerrar", "Close"), None).clicked() {
                *action = Action::Close;
            }
            if dialog_button(ui, t!("Guardar", "Save"), Some(Tone::Info)).clicked() {
                match &built {
                    Ok(c) => *action = Action::Save(c.clone(), self.original.clone()),
                    Err(e) => self.message = e.clone(),
                }
            }
            if let Some(n) = &self.original {
                if ui
                    .button(t!("Quitar cambios / eliminar", "Discard changes / delete"))
                    .on_hover_text(t!(
                        "Borra este chip de su lista propia; si existe en la lista base, vuelve el original",
                        "Removes this chip from your list; if the base list has it, the original comes back"
                    ))
                    .clicked()
                {
                    *action = Action::Delete(n.clone());
                }
            }
        });
    }
}

/// Tarjeta con título e icono para agrupar campos.
fn card(ui: &mut egui::Ui, icon: &str, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(Color32::from_black_alpha(8))
        .stroke(egui::Stroke::new(1.0_f32, Color32::from_gray(190)))
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width().max(0.0));
            ui.label(RichText::new(format!("{icon}  {title}")).size(15.5).strong().color(NAVY));
            ui.add_space(2.0);
            add(ui);
        });
}

/// Una fila etiqueta + control, con la pista de dónde sacar el valor debajo.
fn field(ui: &mut egui::Ui, label: &str, hint: &str, add: impl FnOnce(&mut egui::Ui)) {
    field_extra(ui, label, hint, None, add);
}

fn field_extra(ui: &mut egui::Ui, label: &str, hint: &str, extra: Option<String>, add: impl FnOnce(&mut egui::Ui)) {
    ui.scope(|ui| {
        ui.set_min_width(150.0);
        ui.set_max_width(150.0);
        ui.add(egui::Label::new(RichText::new(label).strong()).wrap());
    });
    ui.vertical(|ui| {
        add(ui);
        ui.add(egui::Label::new(RichText::new(hint).size(11.5).color(HINT)).wrap());
        if let Some(e) = extra {
            ui.add(egui::Label::new(RichText::new(e).size(11.5).color(BLUE)).wrap());
        }
    });
    ui.end_row();
}

fn combo(ui: &mut egui::Ui, id: &str, value: &mut String, options: &[&str]) {
    egui::ComboBox::from_id_salt(id).selected_text(value.as_str()).show_ui(ui, |ui| {
        for o in options {
            if ui.selectable_label(value.eq_ignore_ascii_case(o), *o).clicked() {
                *value = o.to_string();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La vista por campos y la de texto producen exactamente las mismas listas que la lista base:
    /// el `.cid` que se guarda no cambia por editar con una u otra.
    #[test]
    fn fuse_lists_round_trip_through_rows_and_text() {
        for chip in chipdb::builtin() {
            let direct = chipdb::lists_to_text(&chip.lists);
            let rows = rows_from_lists(&chip.lists);
            let via_rows = chipdb::lists_to_text(&rows_to_lists(&rows).unwrap());
            assert_eq!(direct, via_rows, "{}: filas", chip.name);
            let (parsed, bad) = chipdb::lists_from_text(&direct);
            assert_eq!(bad, 0, "{}: líneas ilegibles", chip.name);
            assert_eq!(rows_from_lists(&parsed), rows, "{}: texto", chip.name);
        }
    }

    #[test]
    fn rows_reject_bad_values() {
        let mut rows = vec![ListRow { fuse: 0, name: "WDT".into(), opts: vec![OptRow { name: "On".into(), value: "ZZ".into() }] }];
        assert!(rows_to_lists(&rows).is_err());
        rows[0].opts[0].value = "3FFF".into();
        rows[0].name = "a\"b".into();
        assert!(rows_to_lists(&rows).is_err());
    }
}
