//! Modal con la información completa de un fusible (se abre con clic en ℹ): qué afecta,
//! para qué se usa, cuidados, recomendación, en qué palabra y bits está, y **todas** sus
//! opciones (como la lista desplegable del original) con su significado, valor y avisos,
//! con un botón para elegir cada una. Dos columnas: texto a la izquierda, opciones a la
//! derecha, para que listas largas (8 modos de oscilador) se vean sin desplazarse.

use super::*;
use crate::chipdb::CoreFamily;

impl App {
    /// Botón ℹ junto al nombre de un fusible: tooltip corto y clic para el modal.
    pub(super) fn fuse_info_button(&mut self, ui: &mut egui::Ui, list_index: usize, name: &str) {
        let b = egui::Button::new(RichText::new("ℹ").color(Color32::from_rgb(0x24, 0x57, 0xA6))).frame(false).small();
        if ui.add(b).on_hover_text(crate::fusehelp::tooltip(name)).clicked() {
            self.fuse_info = Some(list_index);
        }
    }

    pub(super) fn fuse_info_window(&mut self, ctx: &egui::Context) {
        let Some(li) = self.fuse_info else { return };
        let chip = self.chip().clone();
        let Some(list) = chip.lists.get(li).cloned() else {
            self.fuse_info = None;
            return;
        };
        let help = crate::fusehelp::for_list(&list.name);
        let word = self.image.fuses.get(list.fuse).copied();
        let current = word.and_then(|w| list.selected(w));
        let mask = list.mask();
        let bits: Vec<String> = (0..16).filter(|b| mask >> b & 1 == 1).map(|b| b.to_string()).collect();
        let address = match chip.family() {
            CoreFamily::Bit16 => format!("0x{:06X}", 0x300000 + 2 * list.fuse),
            CoreFamily::Bit14 => format!("0x{:04X}", 0x2007 + list.fuse),
            CoreFamily::Bit12 => format!("0x{:04X}", 0xFFF + list.fuse),
        };
        let mut close = false;
        let mut choose = None;
        let blue = Color32::from_rgb(0x24, 0x57, 0xA6);
        // Alto disponible: la ventana menos márgenes, cabecera y pie.
        let body_h = (ctx.screen_rect().height() - 220.0).clamp(240.0, 640.0);
        let width = (ctx.screen_rect().width() - 40.0).min(960.0);
        let left_w = (width - 40.0) * 0.43;
        let right_w = width - 40.0 - left_w;
        let modal = egui::Modal::new(egui::Id::new("fuse_info_modal")).show(ctx, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                let title = help.as_ref().map(|h| h.title).unwrap_or(t!("Fusible", "Fuse"));
                ui.label(RichText::new(format!("ℹ  {} — {}", crate::i18n::label(&list.name), title)).size(19.0).strong().color(blue));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new("✖").size(15.0)).frame(false)).clicked() {
                        close = true;
                    }
                });
            });
            ui.label(
                RichText::new(tf!(
                    "{} · palabra de configuración {} (FUSE{}) en {address} · bit{} {} · {} opciones",
                    "{} · configuration word {} (FUSE{}) at {address} · bit{} {} · {} options",
                    chip.name,
                    list.fuse + 1,
                    list.fuse + 1,
                    if bits.len() == 1 { "" } else { "s" },
                    if bits.is_empty() { "—".to_string() } else { bits.join(", ") },
                    list.options.len(), address = address
                ))
                .size(12.0)
                .color(GRAY),
            );
            ui.separator();
            ui.horizontal_top(|ui| {
                // ---- Izquierda: explicación ----
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    egui::ScrollArea::vertical().id_salt("fuse_info_text").max_height(body_h).show(ui, |ui| {
                        match &help {
                            Some(h) => {
                                let section = |ui: &mut egui::Ui, title: &str, text: &str, color: Color32| {
                                    ui.label(RichText::new(title).strong().color(color));
                                    ui.label(RichText::new(text).size(13.5));
                                    ui.add_space(6.0);
                                };
                                section(ui, t!("Qué afecta", "What it affects"), h.what, DARK);
                                section(ui, t!("Para qué se usa", "What it is used for"), h.usage, DARK);
                                section(ui, t!("⚠ Cuidado: comportamientos y fallas posibles", "⚠ Careful: possible behaviors and failures"), h.risks, EDITED);
                            }
                            None => {
                                ui.label(t!("No hay una explicación guardada para este fusible. Consulte la hoja de datos del chip (sección «Configuration Word»).", "There is no stored explanation for this fuse. See the chip datasheet (“Configuration Word” section)."));
                                ui.add_space(6.0);
                            }
                        }
                        if let Some(r) = crate::fusehelp::recommendation(&list.name) {
                            egui::Frame::new()
                                .fill(Color32::from_rgb(0xE6, 0xF2, 0xE6))
                                .corner_radius(4.0)
                                .inner_margin(egui::Margin::symmetric(8, 6))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(tf!("✔ Recomendado: {r}", "✔ Recommended: {r}", r = r)).color(OKGREEN));
                                });
                            ui.add_space(6.0);
                        }
                        if let Some(w) = word {
                            ui.label(RichText::new(tf!("Valor actual de la palabra FUSE{}: {w:04X}", "Current value of word FUSE{}: {w:04X}", list.fuse + 1, w = w)).monospace().color(GRAY));
                        }
                    });
                });
                // (Un separador vertical aquí hace crecer el modal sin fin: solo espacio.)
                ui.add_space(16.0);
                // ---- Derecha: todas las opciones ----
                ui.vertical(|ui| {
                    ui.set_width(right_w);
                    ui.label(RichText::new(tf!("Opciones ({})", "Options ({})", list.options.len())).strong());
                    egui::ScrollArea::vertical().id_salt("fuse_info_opts").max_height(body_h - 20.0).show(ui, |ui| {
                        for (oi, o) in list.options.iter().enumerate() {
                            let is_current = current == Some(oi);
                            let fill = if is_current { Color32::from_rgb(0xE3, 0xEC, 0xF8) } else { Color32::from_rgb(0xF4, 0xF4, 0xF4) };
                            egui::Frame::new().fill(fill).corner_radius(4.0).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let mark = if is_current { "▶ " } else { "    " };
                                    ui.label(RichText::new(format!("{mark}{}", crate::i18n::label(&o.name))).strong().color(if is_current { blue } else { DARK }));
                                    ui.label(RichText::new(format!("{:04X} · bits {:04X}", o.value, o.value & mask)).monospace().size(11.5).color(GRAY));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if is_current {
                                            ui.label(RichText::new(t!("✔ en uso", "✔ in use")).color(blue));
                                        } else if word.is_some() && ui.small_button(t!("Usar esta opción", "Use this option")).clicked() {
                                            choose = Some(oi);
                                        }
                                    });
                                });
                                if let Some(m) = crate::fusehelp::option_meaning(&list.name, &o.name) {
                                    ui.label(RichText::new(m).size(12.5).color(DARK));
                                }
                                if let Some(w) = crate::fusehelp::option_warning(&list.name, &o.name) {
                                    ui.label(RichText::new(format!("⚠ {w}")).size(12.0).color(EDITED));
                                }
                            });
                            ui.add_space(2.0);
                        }
                    });
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new(t!("«Usar esta opción» cambia la memoria de la app; se graba con Programar.", "“Use this option” changes the app's memory; write it with Program.")).size(12.0).color(GRAY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t!("Cerrar", "Close")).clicked() {
                        close = true;
                    }
                });
            });
        });
        if let Some(oi) = choose {
            if let Some(w) = self.image.fuses.get_mut(list.fuse) {
                *w = list.apply(*w, oi);
            }
            self.sync_fuse_text();
            self.push_log(
                tf!("Fusible {}: {}", "Fuse {}: {}", crate::i18n::label(&list.name), crate::i18n::label(&list.options[oi].name)),
                EDITED,
            );
        }
        if close || modal.should_close() {
            self.fuse_info = None;
        }
    }
}
