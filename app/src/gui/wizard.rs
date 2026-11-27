//! Asistentes paso a paso para usuarios finales:
//! * Configurar el K150 (primer uso): conectar › driver y conexión › probar › listo.
//! * Grabar un PIC: chip › archivo HEX › colocar el chip › grabar y ver el resultado.
//! Usan las mismas piezas que la ventana (detección, drivers, operaciones), sin lógica propia.

use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Setup,
    Burn,
}

pub struct Wizard {
    pub kind: Kind,
    step: usize,
    filter: String,
    placed: bool,
    /// Momento en que se lanzó la grabación (para mostrar su resultado).
    burn_started: Option<i64>,
    ping_started: bool,
}

impl Wizard {
    pub fn new(kind: Kind) -> Wizard {
        Wizard { kind, step: 0, filter: String::new(), placed: false, burn_started: None, ping_started: false }
    }

    fn titles(&self) -> &'static [&'static str] {
        match self.kind {
            Kind::Setup => &["Bienvenida", "Conectar", "Driver", "Probar", "Listo"],
            Kind::Burn => &["Chip", "Archivo", "Colocar", "Grabar"],
        }
    }
}

const STEP_ON: Color32 = Color32::from_rgb(0x24, 0x57, 0xA6);

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(18.0).strong().color(DARK));
    ui.add_space(4.0);
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.5).color(Color32::from_gray(70)));
}

fn ok_line(ui: &mut egui::Ui, ok: bool, text: &str) {
    let (mark, color) = if ok { ("✔", OKGREEN) } else { ("✖", BAD) };
    ui.label(RichText::new(format!("{mark} {text}")).size(13.5).color(color));
}

impl App {
    /// Abre un asistente (cierra el que hubiera).
    pub(super) fn open_wizard(&mut self, kind: Kind) {
        self.wizard = Some(Wizard::new(kind));
    }

    pub(super) fn wizard_window(&mut self, ctx: &egui::Context) {
        let Some(mut wz) = self.wizard.take() else { return };
        let titles = wz.titles();
        let title = match wz.kind {
            Kind::Setup => "Asistente: configurar el K150",
            Kind::Burn => "Asistente: grabar un PIC",
        };
        let mut open = true;
        let mut close = false;
        egui::Window::new(title)
            .id(egui::Id::new("wizard"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(600.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(600.0);
                // Pasos arriba.
                ui.horizontal(|ui| {
                    for (i, t) in titles.iter().enumerate() {
                        let color = if i == wz.step { STEP_ON } else if i < wz.step { OKGREEN } else { GRAY };
                        let mark = if i < wz.step { "✔".to_string() } else { (i + 1).to_string() };
                        ui.label(RichText::new(format!("{mark} {t}")).strong().color(color));
                        if i + 1 < titles.len() {
                            ui.label(RichText::new("›").color(GRAY));
                        }
                    }
                });
                ui.separator();
                let can_next = egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(4, 6))
                    .show(ui, |ui| {
                        ui.set_min_height(300.0);
                        match wz.kind {
                            Kind::Setup => self.setup_step(ui, ctx, &mut wz),
                            Kind::Burn => self.burn_step(ui, ctx, &mut wz),
                        }
                    })
                    .inner;
                ui.separator();
                ui.horizontal(|ui| {
                    let last = wz.step + 1 == titles.len();
                    if ui.add_enabled(wz.step > 0 && self.busy.is_none(), egui::Button::new("‹ Atrás")).clicked() {
                        wz.step -= 1;
                    }
                    if !last {
                        let b = egui::Button::new(RichText::new("Siguiente ›").strong());
                        if ui.add_enabled(can_next && self.busy.is_none(), b).clicked() {
                            wz.step += 1;
                            wz.ping_started = false;
                        }
                    } else if ui.add_enabled(self.busy.is_none(), egui::Button::new(RichText::new("Terminar").strong())).clicked() {
                        if wz.kind == Kind::Setup {
                            self.s.wizard_done = true;
                            self.s.save();
                        }
                        close = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(self.busy.is_none(), egui::Button::new("Cerrar")).clicked() {
                            if wz.kind == Kind::Setup {
                                self.s.wizard_done = true;
                                self.s.save();
                            }
                            close = true;
                        }
                    });
                });
            });
        if !open {
            if wz.kind == Kind::Setup {
                self.s.wizard_done = true;
                self.s.save();
            }
            close = true;
        }
        // Un paso puede haber pedido abrir otro asistente.
        if self.wizard.is_none() && !close {
            self.wizard = Some(wz);
        }
    }

    // ------------------------------------------------------------------ primer uso

    fn setup_step(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, wz: &mut Wizard) -> bool {
        match wz.step {
            0 => {
                heading(ui, "Bienvenido a PicBrnCraft");
                hint(ui, "Este asistente deja el programador K150 listo en tres pasos:");
                ui.label("  1. Conectar la placa por USB.");
                ui.label("  2. Elegir cómo se comunica la app (driver).");
                ui.label("  3. Probar que la placa responde (no enciende voltajes ni toca ningún chip).");
                ui.add_space(8.0);
                hint(ui, "Lo puede volver a abrir cuando quiera en Ayuda › Asistentes.");
                true
            }
            1 => {
                heading(ui, "1. Conecte el K150");
                hint(ui, "Conecte el cable USB del K150 al computador. No hace falta poner ningún chip en el zócalo.");
                ui.add_space(8.0);
                let found = self.presence.adapter.is_some() || (self.presence.present && !self.s.simulate);
                if found {
                    ok_line(ui, true, &format!("Adaptador detectado: {}", self.presence.label));
                } else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Buscando el adaptador USB... (se revisa cada 2 segundos)").color(GRAY));
                    });
                    hint(ui, "Si no aparece: pruebe otro puerto USB y revise que el cable sea de datos.");
                }
                ui.add_space(8.0);
                if ui.small_button("No tengo la placa: practicar con el simulador").clicked() {
                    self.s.simulate = true;
                    self.s.save();
                    wz.step = 3;
                }
                found
            }
            2 => {
                heading(ui, "2. Driver y conexión");
                let svc = self.presence.adapter.as_ref().map(|(_, _, s)| s.clone()).unwrap_or_default();
                ui.label(format!("Windows usa ahora: {}", if self.presence.driver.is_empty() { "—" } else { &self.presence.driver }));
                ui.add_space(6.0);
                let winusb = svc.eq_ignore_ascii_case("winusb");
                if winusb {
                    hint(ui, "El adaptador tiene WinUSB: la app se comunica directo por USB con su driver propio.");
                    if !self.s.usb_direct || self.s.simulate {
                        self.s.simulate = false;
                        self.s.usb_direct = true;
                        self.s.save();
                    }
                    ok_line(ui, true, "Conexión: Integrado (USB directo)");
                } else {
                    hint(ui, "El adaptador tiene el driver del fabricante: la app usa su puerto COM (lo recomendado).");
                    if self.s.usb_direct || self.s.simulate {
                        self.use_com_port();
                    }
                    ok_line(ui, true, &format!("Conexión: Windows (puerto COM) en {}", self.s.port));
                }
                ui.add_space(10.0);
                ui.collapsing("Opciones avanzadas: cambiar el driver de Windows", |ui| {
                    hint(ui, "Solo si el adaptador da error 10 o quiere usar el modo USB directo.");
                    for (i, o) in self.driver_options.clone().iter().enumerate() {
                        let in_use = o.service.eq_ignore_ascii_case(&svc);
                        ui.horizontal(|ui| {
                            ui.label(if in_use { format!("{} (en uso)", o.label) } else { o.label.clone() });
                            if !in_use && ui.small_button("Instalar...").clicked() {
                                self.driver_pick = i;
                                self.driver_confirm = true;
                            }
                        });
                    }
                });
                true
            }
            3 => {
                heading(ui, "3. Probar la conexión");
                hint(ui, "La app reinicia la placa y le pregunta su versión. No enciende voltajes.");
                ui.add_space(8.0);
                if !wz.ping_started && self.busy.is_none() {
                    wz.ping_started = true;
                    self.board = None;
                    self.start(ctx, Op::Ping);
                }
                let ok = self.board.is_some();
                if self.busy.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Hablando con la placa...");
                    });
                } else if let Some((fw, _)) = &self.board {
                    ok_line(ui, true, &format!("La placa respondió: firmware {fw}, protocolo P18A"));
                } else {
                    ok_line(ui, false, "La placa no respondió");
                    hint(ui, "Revise el cable y la alimentación, o vuelva al paso 2 y elija la otra conexión.");
                    if let Some((t, _)) = self.log.iter().rev().find(|(_, c)| *c == BAD) {
                        ui.label(RichText::new(t).size(11.5).color(BAD));
                    }
                    if ui.button("Probar de nuevo").clicked() {
                        wz.ping_started = false;
                    }
                }
                ok
            }
            _ => {
                heading(ui, "¡Listo!");
                ok_line(ui, true, "El programador está conectado y responde.");
                ui.add_space(6.0);
                hint(ui, "El indicador verde de arriba muestra en todo momento que el K150 está listo.");
                ui.add_space(10.0);
                if ui.button(RichText::new("Grabar un PIC ahora ›").strong()).clicked() {
                    self.s.wizard_done = true;
                    self.s.save();
                    self.open_wizard(Kind::Burn);
                }
                true
            }
        }
    }

    // ------------------------------------------------------------------ grabar

    fn burn_step(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, wz: &mut Wizard) -> bool {
        match wz.step {
            0 => {
                heading(ui, "1. ¿Qué PIC va a grabar?");
                ui.horizontal(|ui| {
                    ui.label("Buscar:");
                    ui.add(egui::TextEdit::singleline(&mut wz.filter).hint_text("ej. 16F887").desired_width(160.0));
                });
                let f = wz.filter.trim().to_ascii_uppercase();
                let mut pick = None;
                egui::ScrollArea::vertical().max_height(170.0).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (i, c) in self.chips.iter().enumerate() {
                            if !f.is_empty() && !c.name.to_ascii_uppercase().contains(&f) {
                                continue;
                            }
                            let text = if c.user { format!("★{}", c.name) } else { c.name.clone() };
                            if ui.selectable_label(i == self.chip_idx, RichText::new(text).monospace()).clicked() {
                                pick = Some(i);
                            }
                        }
                    });
                });
                if let Some(i) = pick {
                    self.select_chip(i);
                }
                let c = self.chip().clone();
                ui.add_space(6.0);
                ok_line(ui, true, &format!("Elegido: {}", c.description()));
                ui.horizontal(|ui| {
                    hint(ui, "¿No está en la lista?");
                    if ui.small_button("Añadir un chip propio...").clicked() {
                        self.chip_editor = Some(crate::chip_editor::ChipEditor::new(self.chip(), true));
                    }
                });
                true
            }
            1 => {
                heading(ui, "2. Elija el archivo .hex");
                hint(ui, "Es el programa compilado (MPLAB, XC8, CCS...) que va a quedar dentro del PIC.");
                ui.add_space(6.0);
                if ui.button("📂 Elegir archivo HEX...").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Archivo HEX", &["hex", "HEX"]).pick_file() {
                        self.load_hex(p);
                    }
                }
                let chip = self.chip().clone();
                let has = self.file.is_some();
                if let Some(f) = &self.file {
                    ok_line(ui, true, &format!("Archivo: {}", f.display()));
                    let used = self.image.used_rom_words(&chip);
                    ui.label(format!(
                        "   {used} de {} palabras de programa · {} bytes de EEPROM · fusibles {}",
                        chip.rom_size,
                        self.image.used_eeprom_bytes(),
                        self.image.fuses.iter().map(|f| format!("{f:04X}")).collect::<Vec<_>>().join(" ")
                    ));
                    if used == 0 {
                        ok_line(ui, false, "El archivo no tiene programa para este chip: ¿es el chip correcto?");
                    }
                    let meaning: Vec<String> = chip
                        .lists
                        .iter()
                        .filter_map(|l| {
                            let w = *self.image.fuses.get(l.fuse)?;
                            l.selected(w).map(|i| format!("{}: {}", l.name, l.options[i].name))
                        })
                        .collect();
                    if !meaning.is_empty() {
                        ui.label(RichText::new(format!("   {}", meaning.join(" · "))).size(11.5).color(GRAY));
                    }
                    if ui.small_button("Revisar o cambiar fusibles...").clicked() {
                        self.sync_fuse_text();
                        self.show_fuses = true;
                    }
                } else {
                    ok_line(ui, false, "Todavía no eligió un archivo");
                }
                has
            }
            2 => {
                let chip = self.chip().clone();
                heading(ui, "3. Coloque el chip");
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(250.0);
                        draw_socket(ui, &chip, self.icsp_mode);
                    });
                    ui.vertical(|ui| {
                        if chip.icsp_only || chip.socket_pin1().is_none() || self.icsp_mode {
                            ui.label("1. Conecte el cable ICSP a la placa con su circuito.");
                            ui.label("2. Revise VPP, VDD, VSS, PGD y PGC como en el dibujo.");
                        } else {
                            ui.label("1. Levante la palanca del zócalo.");
                            ui.label(format!(
                                "2. Ponga el {} con la muesca hacia la palanca: el pin 1 del chip en el pin {} del zócalo.",
                                chip.name,
                                chip.socket_pin1().unwrap_or(1)
                            ));
                            ui.label("3. Baje la palanca.");
                        }
                        ui.add_space(8.0);
                        ui.checkbox(&mut wz.placed, RichText::new("El chip está colocado").strong());
                        ui.add_space(4.0);
                        hint(ui, "Un chip al revés se puede dañar al encender los voltajes.");
                    });
                });
                wz.placed
            }
            _ => {
                heading(ui, "4. Grabar");
                let chip = self.chip().clone();
                let file = self.file.as_ref().map(|f| f.display().to_string()).unwrap_or_default();
                ui.label(format!("{} › {}", file, chip.name));
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut self.s.erase_first, "Borrar antes").changed()
                        | ui.checkbox(&mut self.s.verify_after, "Verificar después").changed()
                    {
                        self.s.save();
                    }
                });
                if chip.is_16f88x() {
                    hint(ui, "Nota: con este firmware la segunda palabra de configuración (0x2008) no se graba.");
                }
                ui.add_space(6.0);
                let busy = self.busy.is_some();
                if ui
                    .add_enabled(!busy, egui::Button::new(RichText::new("▶ Grabar ahora").size(16.0).strong()).min_size(Vec2::new(180.0, 34.0)))
                    .clicked()
                {
                    wz.burn_started = Some(crate::status::now_secs());
                    self.start(ctx, Op::Program(self.image.clone(), self.program_options()));
                }
                if busy {
                    ui.add(egui::ProgressBar::new(self.progress).show_percentage());
                    ui.label(RichText::new(&self.status).color(GRAY));
                } else if let (Some(start), Some(p)) = (wz.burn_started, &self.s.last_programmed) {
                    if p.at >= start {
                        ok_line(ui, p.ok, &p.message);
                        ui.horizontal(|ui| {
                            if ui.button("Grabar otro chip igual").clicked() {
                                wz.burn_started = None;
                                wz.placed = false;
                                wz.step = 2;
                            }
                        });
                    }
                }
                true
            }
        }
    }
}
