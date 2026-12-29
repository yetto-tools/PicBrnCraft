//! Archivo › Importar chip desde .atpack: la ventana de `cli import-dfp`.

use super::*;
use crate::dfp;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

const SOCKETS: [&str; 7] = ["8pin", "14pin", "18pin", "28Npin", "28Wpin", "40pin", "0pin"];

pub(super) struct Import {
    file: String,
    source: dfp::Source,
    names: Vec<String>,
    psids: BTreeMap<String, String>,
    query: String,
    /// Chip del que se hereda lo que el paquete no dice (vacío: los de su misma especificación de programación).
    like: String,
    /// Encapsulado: el paquete no dice en qué zócalo va.
    socket: Option<&'static str>,
    chosen: Option<String>,
    /// Si la K150 puede con cada chip; se calcula al mostrarlo, porque hay que leer su archivo.
    board: HashMap<String, bool>,
    preview: Option<Result<Preview, String>>,
}

struct Preview {
    imported: dfp::Imported,
    text: String,
    /// Diferencias con el chip de la lista, si ya está: no se reemplaza.
    differences: Option<Vec<String>>,
    /// Motivo por el que la placa lo dañaría o no puede: no se arregla eligiendo nada.
    refused: Option<String>,
    /// Lo que se hereda de un chip de otra especificación de programación.
    foreign: bool,
    /// Se guardará solo para el PICkit 3.
    pk3_only: bool,
    /// Voltajes de programación según el paquete.
    volts: Option<String>,
    pins: usize,
}

impl Import {
    pub(super) fn open(path: &Path) -> Result<Import, String> {
        let source = dfp::Source::open(path)?;
        let names = source.names();
        let psids = source.psids();
        let file = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        Ok(Import {
            file,
            source,
            names,
            psids,
            query: String::new(),
            like: String::new(),
            socket: None,
            chosen: None,
            board: HashMap::new(),
            preview: None,
        })
    }

    /// Deja elegido `name`, si el paquete lo tiene.
    pub(super) fn choose(&mut self, name: &str, chips: &[Chip]) {
        if let Some(name) = self.names.iter().find(|n| n.eq_ignore_ascii_case(name)).cloned() {
            self.query = name.clone();
            self.socket = self.source.device(&name).ok().and_then(|d| dfp::socket_for(d.pins));
            self.chosen = Some(name);
            self.build(chips);
        }
    }

    fn build(&mut self, chips: &[Chip]) {
        let Some(name) = self.chosen.clone() else { return };
        self.preview = Some(self.preview_of(&name, chips));
    }

    fn preview_of(&self, name: &str, chips: &[Chip]) -> Result<Preview, String> {
        let device = self.source.device(name)?;
        let like = self.like.trim();
        let template = if like.is_empty() {
            let same: Vec<&Chip> =
                chips.iter().filter(|c| !c.user && self.psids.get(&c.name.to_ascii_uppercase()) == Some(&device.psid)).collect();
            dfp::Template::from_group(&same)
        } else {
            let chip = chips
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(like))
                .ok_or_else(|| tf!("La lista no tiene el chip {like}", "The list has no chip {like}", like = like))?;
            Some(dfp::Template::from_chip(chip))
        };
        let mut imported = dfp::to_chip(&device, template.as_ref(), self.socket);
        let pk3_only = dfp::adapt_for_pk3(&device, &mut imported);
        let note = tf!(
            "importado de un DFP de Microchip: PIC{n} (psid {psid}, núcleo {arch})",
            "imported from a Microchip DFP: PIC{n} (psid {psid}, core {arch})",
            n = device.name,
            psid = device.psid,
            arch = device.arch
        );
        let differences = chips.iter().find(|c| c.name.eq_ignore_ascii_case(&device.name)).map(|c| dfp::diff(c, &imported.chip));
        let text = dfp::render(&imported, &note);
        let foreign = !like.is_empty() && self.psids.get(&like.to_ascii_uppercase()) != Some(&device.psid);
        let volts = device.vdd_min.zip(device.vdd_max).zip(device.vpp).map(|((min, max), (_, vpp, _))| {
            tf!(
                "Voltajes: VDD {min} a {max} V · VPP (pata MCLR) {vpp} V",
                "Voltages: VDD {min} to {max} V · VPP (MCLR pin) {vpp} V",
                min = min,
                max = max,
                vpp = vpp
            )
        });
        Ok(Preview { pk3_only, pins: device.pins, volts, imported, text, differences, refused: dfp::refusal(&device), foreign })
    }
}

/// Primero qué pasa y qué hacer; lo técnico, plegado.
fn preview_ui(ui: &mut egui::Ui, p: &Preview) {
    let name = &p.imported.chip.name;
    let board = if p.refused.is_some() {
        t!("K150: no puede", "K150: it cannot")
    } else if p.pk3_only {
        t!("K150: falta saber cómo programarlo", "K150: how to program it is unknown")
    } else {
        t!("K150: el chip admite sus voltajes", "K150: the chip takes its voltages")
    };
    let pickit = if crate::pk3_device::algorithm(name).is_none() {
        t!("PICkit 3: PicBrnCraft todavía no lo maneja (MPLAB sí puede)", "PICkit 3: PicBrnCraft does not handle it yet (MPLAB can)")
    } else if !crate::pk3::untested(name) {
        t!("PICkit 3: probado, lee y graba", "PICkit 3: tested, reads and programs")
    } else {
        t!("PICkit 3: sin probar; lee, y grabar pide confirmación", "PICkit 3: untested; reads, and programming asks first")
    };
    ui.label(RichText::new(board).color(if p.refused.is_some() || p.pk3_only { BAD } else { OKGREEN }));
    ui.label(RichText::new(pickit).color(NAVY));
    if p.pins > 0 {
        ui.label(tf!(
            "Patas: {} (encapsulado por defecto del paquete; confírmelo con el suyo)",
            "Pins: {} (the pack's default package; check yours)",
            p.pins
        ));
    }
    if let Some(volts) = &p.volts {
        ui.label(volts);
    }
    ui.add_space(4.0);
    if p.differences.is_some() {
        ui.label(
            RichText::new(t!(
                "Este chip ya está en la lista: no hace falta importarlo.",
                "This chip is already in the list: there is no need to import it."
            ))
            .color(NAVY)
            .strong(),
        );
    } else if p.pk3_only {
        ui.label(
            RichText::new(t!("Se puede guardar solo para el PICkit 3.", "It can be saved for the PICkit 3 only.")).color(OKGREEN).strong(),
        );
        match &p.refused {
            Some(why) => {
                ui.colored_label(BAD, why);
                ui.label(t!("No lo ponga en la placa K150.", "Do not put it on the K150 board."));
            }
            None => {
                ui.label(t!(
                    "Para usarlo también con la K150, escriba arriba un chip que se programe igual.",
                    "To use it with the K150 too, type above a chip that is programmed the same way."
                ));
            }
        }
    } else if let Some(why) = &p.refused {
        ui.colored_label(BAD, why);
        ui.label(t!(
            "No lo ponga en la placa. Para grabarlo use MPLAB con el PICkit 3.",
            "Do not put it on the board. Use MPLAB with the PICkit 3 to program it."
        ));
    } else if p.imported.blocked.is_some() {
        ui.label(RichText::new(t!("Falta un dato para poder guardarlo:", "One thing is needed before saving it:")).color(NAVY).strong());
        // Sin zócalo elegido queda «0pin»; lo demás que falte sale de un chip parecido.
        if p.imported.chip.socket == "0pin" {
            ui.label(t!("• Elija arriba el Zócalo (el número de patas del chip).", "• Pick the Socket above (the chip's pin count)."));
        }
        if p.imported.needs_template {
            ui.label(t!(
                "• Escriba arriba un chip que se programe igual: el que comparta su «Programming Specification» de Microchip. Si no sabe cuál, no lo guarde: un método equivocado puede dañar el chip.",
                "• Type above a chip that is programmed the same way: one sharing its Microchip “Programming Specification”. If you do not know which, do not save it: a wrong method can damage the chip."
            ));
        }
    } else {
        ui.label(RichText::new(t!("Listo para guardar.", "Ready to save.")).color(OKGREEN).strong());
        ui.label(t!("Un chip importado está sin probar en la placa.", "An imported chip is untested on the board."));
    }
    if p.foreign {
        ui.colored_label(
            BAD,
            t!(
                "El chip que escribió usa otra especificación de programación: confírmelo antes de grabar.",
                "The chip you typed uses a different programming specification: check before programming."
            ),
        );
    }
    ui.add_space(6.0);
    egui::CollapsingHeader::new(t!("Detalles técnicos", "Technical details")).show(ui, |ui| {
        for line in p.differences.iter().flatten().chain(&p.imported.notes) {
            ui.label(RichText::new(line).color(GRAY));
        }
        ui.label(RichText::new(&p.text).monospace());
    });
}

impl App {
    pub(super) fn pick_atpack(&mut self) {
        let dialog = rfd::FileDialog::new().add_filter(t!("Paquete de Microchip", "Microchip pack"), &["atpack", "zip", "PIC"]);
        let Some(path) = dialog.pick_file() else { return };
        match Import::open(&path) {
            Ok(import) => self.atpack = Some(import),
            Err(e) => self.push_log(e, BAD),
        }
    }

    pub(super) fn atpack_window(&mut self, ctx: &egui::Context) {
        let Some(import) = self.atpack.as_mut() else { return };
        let chips = &self.chips;
        let mut save = None;
        let mut close = false;
        let height = (ctx.screen_rect().height() - 260.0).clamp(200.0, 460.0);
        let modal = readable_modal(ctx, "atpack").show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 80.0).min(760.0));
            ui.heading(t!("Importar chip desde .atpack", "Import a chip from an .atpack"));
            ui.label(RichText::new(tf!("{} — {} chips", "{} — {} chips", import.file, import.names.len())).color(GRAY));
            let mut rebuild = false;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(220.0);
                    ui.add(egui::TextEdit::singleline(&mut import.query).hint_text(t!("Buscar chip", "Search chip")));
                    let query = import.query.to_ascii_uppercase();
                    let shown: Vec<&String> = import.names.iter().filter(|n| n.contains(&query)).collect();
                    let row = ui.spacing().interact_size.y;
                    let list = egui::ScrollArea::vertical().id_salt("atpack_names").min_scrolled_height(height).max_height(height);
                    list.show_rows(ui, row, shown.len(), |ui, rows| {
                        for name in &shown[rows] {
                            let source = &import.source;
                            let board = *import
                                .board
                                .entry((*name).clone())
                                .or_insert_with(|| source.device(name).is_ok_and(|d| dfp::refusal(&d).is_none()));
                            ui.horizontal(|ui| {
                                if ui.selectable_label(import.chosen.as_ref() == Some(*name), *name).clicked() {
                                    import.chosen = Some((*name).clone());
                                    // Zócalo propuesto según las patas del encapsulado por defecto; se puede cambiar.
                                    import.socket = source.device(name).ok().and_then(|d| dfp::socket_for(d.pins));
                                    rebuild = true;
                                }
                                if board {
                                    ui.label(RichText::new("K150").small().color(OKGREEN));
                                }
                                if crate::pk3_device::algorithm(name).is_some() {
                                    ui.label(RichText::new("PK3").small().color(NAVY));
                                }
                            });
                        }
                    });
                });
                ui.vertical(|ui| {
                    // Si la placa lo dañaría no hay nada que elegir.
                    // En un chip solo para el PICkit 3 por voltaje tampoco.
                    if !matches!(&import.preview, Some(Ok(p)) if p.refused.is_some()) {
                        ui.label(t!("Programar igual que el chip (vacío: automático):", "Program like the chip (empty: automatic):"));
                        rebuild |= ui.add(egui::TextEdit::singleline(&mut import.like)).changed();
                        ui.horizontal_wrapped(|ui| {
                            ui.label(t!("Zócalo:", "Socket:"));
                            for socket in SOCKETS {
                                if ui.selectable_label(import.socket == Some(socket), socket).clicked() {
                                    import.socket = Some(socket);
                                    rebuild = true;
                                }
                            }
                        });
                    }
                    egui::ScrollArea::vertical().id_salt("atpack_preview").min_scrolled_height(height).max_height(height).show(ui, |ui| {
                        match &import.preview {
                            None => {
                                ui.label(t!("Elija un chip de la lista.", "Pick a chip from the list."));
                            }
                            Some(Err(e)) => {
                                ui.colored_label(BAD, e);
                            }
                            Some(Ok(p)) => preview_ui(ui, p),
                        }
                    });
                });
            });
            if rebuild {
                import.build(chips);
            }
            ui.separator();
            ui.horizontal(|ui| {
                let ready = match &import.preview {
                    Some(Ok(p)) if p.differences.is_none() && p.imported.blocked.is_none() => Some(&p.imported.chip),
                    _ => None,
                };
                if ui.add_enabled(ready.is_some(), egui::Button::new(t!("Guardar en mis chips", "Save to my chips"))).clicked() {
                    save = ready.cloned();
                }
                close = ui.button(t!("Cerrar", "Close")).clicked();
            });
        });
        if let Some(chip) = save {
            let name = chip.name.clone();
            let mut user = chipdb::load_user();
            user.retain(|c| !c.name.eq_ignore_ascii_case(&name));
            user.push(chip);
            match chipdb::save_user(&user) {
                Ok(()) => {
                    self.push_log(tf!("Chip {name} importado", "Chip {name} imported", name = name), OKGREEN);
                    self.reload_chips(&name);
                    self.atpack = None;
                }
                Err(e) => self.push_log(e, BAD),
            }
        } else if close || modal.should_close() {
            self.atpack = None;
        }
    }
}
