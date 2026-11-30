//! Asistentes paso a paso para usuarios finales:
//! * Configurar el K150 (primer uso): conectar › driver y conexión › probar › listo.
//! * Grabar un PIC: chip › archivo HEX › colocar el chip › grabar y ver el resultado.
//!
//! Usan las mismas piezas que la ventana (detección, drivers, operaciones), sin lógica propia.

use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Setup,
    Burn,
    /// Cambiar el driver de Windows y la conexión de la app.
    Driver,
}

/// Conexiones que se pueden elegir en el asistente de driver.
const COM: usize = 0;
const USB: usize = 1;
const SIM: usize = 2;

pub struct Wizard {
    pub kind: Kind,
    step: usize,
    filter: String,
    placed: bool,
    /// Momento en que se lanzó la grabación (para mostrar su resultado).
    burn_started: Option<i64>,
    ping_started: bool,
    /// Asistente de driver: conexión elegida (COM, USB, SIM) y si ya se aplicó.
    choice: Option<usize>,
    applied: bool,
    /// Paso más lejano alcanzado (hasta ahí se puede saltar con las pestañas).
    max_step: usize,
}

impl Wizard {
    pub fn new(kind: Kind) -> Wizard {
        Wizard {
            kind,
            step: 0,
            filter: String::new(),
            placed: false,
            burn_started: None,
            ping_started: false,
            choice: None,
            applied: false,
            max_step: 0,
        }
    }

    fn titles(&self) -> &'static [&'static str] {
        match self.kind {
            Kind::Setup => &["Bienvenida", "Conectar", "Driver", "Probar", "Listo"],
            Kind::Burn => &["Chip", "Archivo", "Colocar", "Grabar"],
            Kind::Driver => &["Estado actual", "Elegir", "Aplicar y probar", "Listo"],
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
        self.last_driver_result = None;
        self.refresh_driver_options(true);
        self.wizard = Some(Wizard::new(kind));
    }

    /// El asistente se muestra como modal (fondo oscurecido, centrado) con pestañas arriba.
    /// Si el asistente abrió otro diálogo (fusibles, editor de chips, confirmación de driver,
    /// guía), el modal se oculta hasta que ese diálogo se cierre.
    pub(super) fn wizard_window(&mut self, ctx: &egui::Context) {
        let Some(mut wz) = self.wizard.take() else { return };
        if self.show_icsp || self.show_fuses || self.chip_editor.is_some() || self.driver_confirm || self.show_driver_guide {
            self.wizard = Some(wz);
            return;
        }
        let titles = wz.titles();
        let title = match wz.kind {
            Kind::Setup => "Configurar el K150",
            Kind::Burn => "Grabar un PIC",
            Kind::Driver => "Driver y conexión",
        };
        let busy = self.busy.is_some();
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("wizard_modal")).show(ctx, |ui| {
            ui.set_width(640.0);
            // Encabezado.
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).size(20.0).strong().color(STEP_ON));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(!busy, egui::Button::new(RichText::new("✖").size(15.0)).frame(false))
                        .on_hover_text("Cerrar")
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
            ui.add_space(4.0);
            // Pestañas: las ya visitadas se pueden abrir; en "Driver y conexión", todas.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (i, t) in titles.iter().enumerate() {
                    let reachable = wz.kind == Kind::Driver || i <= wz.max_step;
                    let selected = i == wz.step;
                    let mark = if i < wz.max_step && !selected { "✔ " } else { "" };
                    let text = RichText::new(format!("{mark}{}. {t}", i + 1)).size(13.5).strong().color(if selected {
                        Color32::WHITE
                    } else if reachable {
                        DARK
                    } else {
                        GRAY
                    });
                    let tab = egui::Button::new(text)
                        .fill(if selected { STEP_ON } else { Color32::from_rgb(0xE4, 0xE2, 0xDA) })
                        .stroke(Stroke::new(1.0_f32, if selected { STEP_ON } else { GRAY }))
                        .corner_radius(egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 })
                        .min_size(Vec2::new(0.0, 28.0));
                    if ui.add_enabled(reachable && !busy, tab).clicked() && !selected {
                        wz.step = i;
                        wz.ping_started = false;
                    }
                }
            });
            // Línea bajo las pestañas.
            let r = ui.available_rect_before_wrap();
            ui.painter().hline(r.x_range(), r.top(), Stroke::new(2.0_f32, STEP_ON));
            ui.add_space(4.0);
            {
                let can_next = egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(4, 6))
                    .show(ui, |ui| {
                        ui.set_min_height(300.0);
                        match wz.kind {
                            Kind::Setup => self.setup_step(ui, ctx, &mut wz),
                            Kind::Burn => self.burn_step(ui, ctx, &mut wz),
                            Kind::Driver => self.driver_step(ui, ctx, &mut wz),
                        }
                    })
                    .inner;
                ui.separator();
                ui.horizontal(|ui| {
                    let last = wz.step + 1 == titles.len();
                    if ui.add_enabled(wz.step > 0 && !busy, egui::Button::new("‹ Atrás")).clicked() {
                        wz.step -= 1;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !last {
                            let b = egui::Button::new(RichText::new("Siguiente ›").strong()).fill(STEP_ON.gamma_multiply(0.15));
                            if ui.add_enabled(can_next && !busy, b).clicked() {
                                wz.step += 1;
                                wz.max_step = wz.max_step.max(wz.step);
                                wz.ping_started = false;
                            }
                        } else if ui.add_enabled(!busy, egui::Button::new(RichText::new("Terminar").strong())).clicked() {
                            close = true;
                        }
                        if ui.add_enabled(!busy, egui::Button::new("Cerrar")).clicked() {
                            close = true;
                        }
                    });
                });
            }
        });
        // Escape o clic fuera del modal también lo cierran (si no hay una operación en curso).
        if modal.should_close() && !busy {
            close = true;
        }
        if close && wz.kind == Kind::Setup {
            self.s.wizard_done = true;
            self.s.save();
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

    // ------------------------------------------------------------------ driver y conexión

    fn driver_step(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, wz: &mut Wizard) -> bool {
        let svc = self.presence.adapter.as_ref().map(|(_, _, s)| s.clone()).unwrap_or_default();
        let has_winusb = svc.eq_ignore_ascii_case("winusb");
        let vendor = self.driver_options.iter().find(|o| !o.winusb).cloned();
        let winusb_opt = self.driver_options.iter().find(|o| o.winusb).cloned();
        let current = if self.s.simulate {
            SIM
        } else if self.s.usb_direct {
            USB
        } else {
            COM
        };
        let (ok, status) = self.driver_status();
        // Recomendación: lo actual si funciona; si no, lo que el driver de Windows ya permite.
        let recommended = if ok {
            current
        } else if has_winusb {
            USB
        } else {
            COM
        };
        let choice = *wz.choice.get_or_insert(recommended);
        let needs_install = match choice {
            COM => has_winusb,
            USB => !has_winusb,
            _ => false,
        };
        let install_opt = match choice {
            COM => vendor.clone(),
            USB => winusb_opt.clone(),
            _ => None,
        };
        let mode_name = |c: usize| match c {
            COM => "Puerto COM (driver del fabricante)",
            USB => "USB directo (WinUSB + driver propio de PicBrnCraft)",
            _ => "Simulador (sin placa)",
        };

        match wz.step {
            0 => {
                heading(ui, "Estado actual");
                egui::Grid::new("drv_state").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                    ui.label(RichText::new("Adaptador").color(GRAY));
                    let adapter = match &self.presence.adapter {
                        Some((v, p, _)) => {
                            let rev = crate::pl2303::list()
                                .into_iter()
                                .find(|a| a.vid == *v && a.pid == *p)
                                .map(|a| format!(" · revisión {}", a.revision()))
                                .unwrap_or_default();
                            let (chip, _) = crate::protocol::usb_chip(*v, *p);
                            format!("{chip} (USB {v:04X}:{p:04X}){rev}")
                        }
                        None => "no detectado".into(),
                    };
                    ui.label(adapter);
                    ui.end_row();
                    ui.label(RichText::new("Driver de Windows").color(GRAY));
                    ui.label(if self.presence.driver.is_empty() { "—".to_string() } else { self.presence.driver.clone() });
                    ui.end_row();
                    ui.label(RichText::new("Paquete instalado").color(GRAY));
                    ui.label(
                        self.driver_in_use()
                            .and_then(|i| self.driver_options.get(i))
                            .map(|o| o.label.clone())
                            .unwrap_or_else(|| "—".into()),
                    );
                    ui.end_row();
                    ui.label(RichText::new("Conexión de la app").color(GRAY));
                    ui.label(if current == COM {
                        format!("{} en {}", mode_name(COM), self.s.port)
                    } else {
                        mode_name(current).to_string()
                    });
                    ui.end_row();
                    ui.label(RichText::new("Placa").color(GRAY));
                    ui.label(match &self.board {
                        Some((fw, at)) => format!("respondió (firmware {fw}) el {}", crate::status::fmt_time(*at)),
                        None => "sin comprobar".into(),
                    });
                    ui.end_row();
                });
                ui.add_space(8.0);
                ok_line(ui, ok, &status);
                ui.add_space(8.0);
                hint(ui, "Driver de Windows y conexión de la app deben ir juntos:");
                ui.label("  • Driver del fabricante (Prolific) › la app usa el puerto COM.");
                ui.label("  • WinUSB › la app habla directo por USB con su driver propio.");
                true
            }
            1 => {
                heading(ui, "¿Cómo quiere conectar el K150?");
                let mut c = choice;
                ui.radio_value(&mut c, COM, RichText::new(mode_name(COM)).strong());
                hint(ui, "      Lo clásico: también lo ven MicroBrn y otros programas. Necesita el driver Prolific que acepte su chip.");
                if vendor.is_none() {
                    ui.label(RichText::new("      No hay un driver del fabricante instalado para este adaptador.").size(11.5).color(BAD));
                }
                ui.add_space(4.0);
                ui.radio_value(&mut c, USB, RichText::new(mode_name(USB)).strong());
                hint(
                    ui,
                    "      No depende del driver de Prolific (sirve con chips antiguos o clones). El adaptador deja de ser puerto COM.",
                );
                ui.add_space(4.0);
                ui.radio_value(&mut c, SIM, RichText::new(mode_name(SIM)).strong());
                hint(ui, "      Para practicar sin la placa.");
                if c != choice {
                    wz.choice = Some(c);
                    wz.applied = false;
                    wz.ping_started = false;
                }
                ui.add_space(10.0);
                ui.label(RichText::new("Qué se hará:").strong());
                let plan = match (c, c == COM && has_winusb || c == USB && !has_winusb) {
                    (SIM, _) => "Nada en Windows; la app usa el simulador.".to_string(),
                    (_, true) => format!(
                        "Instalar el driver «{}» (Windows pide permisos de administrador) y luego probar la placa.",
                        match c {
                            COM => vendor.as_ref().map(|o| o.label.clone()).unwrap_or_else(|| "—".into()),
                            _ => winusb_opt.as_ref().map(|o| o.label.clone()).unwrap_or_else(|| "WinUSB".into()),
                        }
                    ),
                    (_, false) => {
                        "Nada en Windows (el driver ya es el correcto); solo cambia la conexión de la app y se prueba la placa.".into()
                    }
                };
                ui.label(plan);
                !(c == COM && vendor.is_none() && has_winusb)
            }
            2 => {
                heading(ui, "Aplicar y probar");
                // 1) Driver de Windows, si hace falta.
                if needs_install {
                    let Some(opt) = install_opt else {
                        ok_line(ui, false, "No hay un paquete de driver para instalar");
                        return false;
                    };
                    ui.label(format!("Hace falta cambiar el driver de Windows a: {}", opt.label));
                    if self.driver_rx.is_some() {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Instalando... acepte el aviso de permisos de Windows.");
                        });
                    } else {
                        if let Some(Err(e)) = &self.last_driver_result {
                            ok_line(ui, false, e);
                            if ui.small_button("Hacerlo a mano (Administrador de dispositivos y guía)").clicked() {
                                self.show_driver_guide = true;
                                open_device_manager();
                            }
                        }
                        if let Some(Ok(msg)) = &self.last_driver_result {
                            ok_line(ui, true, msg);
                            hint(ui, "Esperando a que Windows termine de cambiar el driver (unos segundos)...");
                        } else if ui.button(RichText::new("Instalar driver ahora").strong()).clicked() {
                            self.begin_driver_install(ctx, &opt);
                        }
                    }
                    return false;
                }
                // 2) Conexión de la app.
                if !wz.applied {
                    match choice {
                        SIM => {
                            self.s.simulate = true;
                            self.s.save();
                            wz.applied = true;
                        }
                        USB => {
                            self.s.simulate = false;
                            self.s.usb_direct = true;
                            self.s.save();
                            wz.applied = true;
                        }
                        _ => wz.applied = self.use_com_port(),
                    }
                    self.board = None;
                    wz.ping_started = false;
                }
                if !wz.applied {
                    ok_line(ui, false, "No aparece el puerto COM del adaptador todavía");
                    if ui.button("Buscar de nuevo").clicked() {
                        wz.applied = false;
                    }
                    return false;
                }
                ok_line(ui, true, &format!("Conexión de la app: {}", mode_name(choice)));
                // 3) Probar la placa.
                if !wz.ping_started && self.busy.is_none() {
                    wz.ping_started = true;
                    self.start(ctx, Op::Ping);
                }
                if self.busy.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Probando la placa (sin voltajes)...");
                    });
                    false
                } else if let Some((fw, _)) = &self.board {
                    ok_line(ui, true, &format!("La placa respondió: firmware {fw}"));
                    true
                } else {
                    ok_line(ui, false, "La placa no respondió");
                    if let Some((t, _)) = self.log.iter().rev().find(|(_, c)| *c == BAD) {
                        ui.label(RichText::new(t).size(11.5).color(BAD));
                    }
                    if ui.button("Probar de nuevo").clicked() {
                        wz.ping_started = false;
                    }
                    false
                }
            }
            _ => {
                heading(ui, "¡Listo!");
                let (ok, status) = self.driver_status();
                ok_line(ui, ok, &status);
                if let Some((fw, at)) = &self.board {
                    ok_line(ui, true, &format!("Placa {fw} respondió el {}", crate::status::fmt_time(*at)));
                }
                ui.add_space(6.0);
                hint(ui, "Puede volver a este asistente con el botón «Cambiar...» de la tarjeta Driver.");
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
                        // Los favoritos primero, en el mismo orden que el resto.
                        let mut order: Vec<usize> = (0..self.chips.len()).collect();
                        order.sort_by_key(|i| !self.favs.has(&self.chips[*i].name));
                        for i in order {
                            let c = &self.chips[i];
                            if !f.is_empty() && !c.name.to_ascii_uppercase().contains(&f) {
                                continue;
                            }
                            let mark = if self.favs.has(&c.name) {
                                "★"
                            } else if c.user {
                                "✏"
                            } else {
                                ""
                            };
                            let text = format!("{mark}{}", c.name);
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
                            ui.label("2. Conecte VPP, VDD, GND, PGD y PGC como en el dibujo.");
                            if ui.button("Ver dónde va cada cable...").clicked() {
                                self.show_icsp = true;
                            }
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
                    .add_enabled(
                        !busy,
                        egui::Button::new(RichText::new("▶ Grabar ahora").size(16.0).strong()).min_size(Vec2::new(180.0, 34.0)),
                    )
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

/// Abre el Administrador de dispositivos sin que parpadee una ventana de comandos.
fn open_device_manager() {
    let mut command = std::process::Command::new("cmd");
    command.args(["/C", "start", "", "devmgmt.msc"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = command.spawn();
}
