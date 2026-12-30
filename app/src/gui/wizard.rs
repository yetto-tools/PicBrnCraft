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
    /// Gama elegida en el paso del chip (índice de `ranges`); `None` son todas.
    range: Option<usize>,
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
            range: None,
            placed: false,
            burn_started: None,
            ping_started: false,
            choice: None,
            applied: false,
            max_step: 0,
        }
    }

    fn titles(&self) -> &'static [&'static str] {
        use crate::i18n::{lang, Lang};
        match (self.kind, lang()) {
            (Kind::Setup, Lang::Es) => &["Bienvenida", "Conectar", "Driver", "Probar", "Listo"],
            (Kind::Setup, Lang::En) => &["Welcome", "Connect", "Driver", "Test", "Done"],
            (Kind::Burn, Lang::Es) => &["Chip", "Archivo", "Colocar", "Grabar"],
            (Kind::Burn, Lang::En) => &["Chip", "File", "Insert", "Program"],
            (Kind::Driver, Lang::Es) => &["Estado actual", "Elegir", "Aplicar y probar", "Listo"],
            (Kind::Driver, Lang::En) => &["Current state", "Choose", "Apply and test", "Done"],
        }
    }
}

const STEP_ON: Color32 = Color32::from_rgb(0x24, 0x57, 0xA6);

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(18.0).strong().color(DARK));
    ui.add_space(4.0);
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(15.0).line_height(Some(21.0)).color(DARK));
}

fn ok_line(ui: &mut egui::Ui, ok: bool, text: &str) {
    let (mark, color) = if ok { (egui_phosphor::regular::CHECK_CIRCLE, OKGREEN) } else { (egui_phosphor::regular::X_CIRCLE, BAD) };
    ui.label(RichText::new(format!("{mark} {text}")).size(15.0).color(color));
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
        if self.show_icsp
            || self.show_fuses
            || self.chip_editor.is_some()
            || self.driver_confirm
            || self.show_driver_guide
            || self.show_port
        {
            self.wizard = Some(wz);
            return;
        }
        let titles = wz.titles();
        let title = match wz.kind {
            Kind::Setup => t!("Configurar el K150", "Set up the K150"),
            Kind::Burn => t!("Grabar un PIC", "Program a PIC"),
            Kind::Driver => t!("Driver y conexión", "Driver and connection"),
        };
        let busy = self.busy.is_some();
        let mut close = false;
        let modal = readable_modal(ctx, "wizard_modal").show(ctx, |ui| {
            readable_dialog(ui);
            ui.set_width((ctx.screen_rect().width() - 48.0).min(760.0));
            // Encabezado.
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).size(20.0).strong().color(STEP_ON));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(!busy, egui::Button::new(RichText::new(egui_phosphor::regular::X).size(16.0)).frame(false))
                        .on_hover_text(t!("Cerrar", "Close"))
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
            ui.add_space(4.0);
            // Pestañas: las ya visitadas se pueden abrir; en t!("Driver y conexión", "Driver and connection"), todas.
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                for (i, t) in titles.iter().enumerate() {
                    let reachable = (wz.kind == Kind::Driver && i <= 1) || i <= wz.max_step;
                    let selected = i == wz.step;
                    let mark = if i < wz.max_step && !selected { "✔ " } else { "" };
                    let text = RichText::new(format!("{mark}{}. {t}", i + 1)).size(15.0).strong().color(if selected {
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
                        let height = (ctx.screen_rect().height() - 230.0).clamp(120.0, 490.0);
                        egui::ScrollArea::vertical()
                            .id_salt(("wizard_step", title, wz.step))
                            .max_height(height)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_min_height(height.min(250.0));
                                match wz.kind {
                                    Kind::Setup => self.setup_step(ui, ctx, &mut wz),
                                    Kind::Burn => self.burn_step(ui, ctx, &mut wz),
                                    Kind::Driver => self.driver_step(ui, ctx, &mut wz),
                                }
                            })
                            .inner
                    })
                    .inner;
                ui.separator();
                ui.horizontal(|ui| {
                    let last = wz.step + 1 == titles.len();
                    if ui.add_enabled(wz.step > 0 && !busy, egui::Button::new(t!("‹ Atrás", "‹ Back"))).clicked() {
                        wz.step -= 1;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !last {
                            let b =
                                egui::Button::new(RichText::new(t!("Siguiente ›", "Next ›")).strong()).fill(STEP_ON.gamma_multiply(0.15));
                            if ui.add_enabled(can_next && !busy, b).clicked() {
                                wz.step += 1;
                                wz.max_step = wz.max_step.max(wz.step);
                                wz.ping_started = false;
                            }
                        } else if ui.add_enabled(!busy, egui::Button::new(RichText::new(t!("Terminar", "Finish")).strong())).clicked() {
                            close = true;
                        }
                        if ui.add_enabled(!busy, egui::Button::new(t!("Cerrar", "Close"))).clicked() {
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
                heading(ui, t!("Bienvenido a PicBrnCraft", "Welcome to PicBrnCraft"));
                hint(
                    ui,
                    t!(
                        "Este asistente deja el programador K150 listo en tres pasos:",
                        "This wizard gets the K150 programmer ready in three steps:"
                    ),
                );
                ui.label(t!("  1. Conectar la placa por USB.", "  1. Plug in the board over USB."));
                ui.label(t!("  2. Elegir cómo se comunica la app (driver).", "  2. Choose how the app talks to it (driver)."));
                ui.label(t!(
                    "  3. Probar que la placa responde (no enciende voltajes ni toca ningún chip).",
                    "  3. Check that the board answers (no voltages, no chip is touched)."
                ));
                ui.add_space(8.0);
                hint(
                    ui,
                    t!("Lo puede volver a abrir cuando quiera en Ayuda › Asistentes.", "You can reopen it any time from Help › Wizards."),
                );
                true
            }
            1 => {
                heading(ui, t!("1. Conecte el K150", "1. Plug in the K150"));
                hint(
                    ui,
                    t!(
                        "Conecte el cable USB del K150 al computador. No hace falta poner ningún chip en el zócalo.",
                        "Connect the K150's USB cable to the computer. No chip is needed in the socket."
                    ),
                );
                ui.add_space(8.0);
                let found = self.presence.adapter.is_some() || (self.presence.present && !self.s.simulate);
                if found {
                    ok_line(ui, true, &tf!("Adaptador detectado: {}", "Adapter found: {}", self.presence.label));
                } else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new(t!(
                                "Buscando el adaptador USB... (se revisa cada 2 segundos)",
                                "Looking for the USB adapter... (checked every 2 seconds)"
                            ))
                            .color(GRAY),
                        );
                    });
                    hint(
                        ui,
                        t!(
                            "Si no aparece: pruebe otro puerto USB y revise que el cable sea de datos.",
                            "If it does not show up: try another USB port and check that the cable carries data."
                        ),
                    );
                }
                ui.add_space(8.0);
                if ui
                    .small_button(t!("No tengo la placa: practicar con el simulador", "I have no board: practice with the simulator"))
                    .clicked()
                {
                    self.s.simulate = true;
                    self.s.save();
                    wz.step = 3;
                }
                found
            }
            2 => {
                heading(ui, t!("2. Driver y conexión", "2. Driver and connection"));
                let svc = self.presence.adapter.as_ref().map(|(_, _, s)| s.clone()).unwrap_or_default();
                ui.label(tf!(
                    "Windows usa ahora: {}",
                    "Windows is using: {}",
                    if self.presence.driver.is_empty() { "—" } else { &self.presence.driver }
                ));
                ui.add_space(6.0);
                let winusb = self.presence.adapter.as_ref().is_some_and(|(vid, pid, _)| {
                    *vid == crate::pl2303::VID
                        && crate::pl2303::PIDS.contains(pid)
                        && (svc.eq_ignore_ascii_case("winusb") || !cfg!(windows))
                });
                if self.presence.adapter.is_none() && !self.presence.present {
                    ok_line(ui, false, t!("Conecte el K150 para detectar su adaptador.", "Plug in the K150 to detect its adapter."));
                    return false;
                }
                let (ready, status) = self.driver_status();
                if ready {
                    ok_line(ui, true, &status);
                    return true;
                }
                if winusb {
                    hint(
                        ui,
                        t!(
                            "El adaptador tiene WinUSB: la app se comunica directo por USB con su driver propio.",
                            "The adapter uses WinUSB: the app talks to it over direct USB with its built-in driver."
                        ),
                    );
                    if !self.s.usb_direct || self.s.simulate {
                        self.s.simulate = false;
                        self.s.usb_direct = true;
                        self.s.save();
                    }
                    ok_line(ui, true, t!("Conexión: Integrado (USB directo)", "Connection: built-in (direct USB)"));
                    return true;
                }
                if !wz.applied && self.adapter_com_port().is_some() {
                    wz.applied = self.use_com_port();
                    if wz.applied {
                        ok_line(ui, true, &tf!("Puerto del K150: {}", "K150 port: {}", self.s.port));
                        return true;
                    }
                }
                ok_line(ui, false, &status);
                if ui.button(t!("Configurar el controlador…", "Set up the driver…")).clicked() {
                    self.open_wizard(Kind::Driver);
                    if let Some(driver) = &mut self.wizard {
                        driver.step = 1;
                    }
                }
                wz.applied
            }
            3 => {
                heading(ui, t!("3. Probar la conexión", "3. Test the connection"));
                hint(
                    ui,
                    t!(
                        "La app reinicia la placa y le pregunta su versión. No enciende voltajes.",
                        "The app resets the board and asks for its version. No voltages are applied."
                    ),
                );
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
                        ui.label(t!("Hablando con la placa...", "Talking to the board..."));
                    });
                } else if let Some((fw, _)) = &self.board {
                    ok_line(
                        ui,
                        true,
                        &tf!(
                            "La placa respondió: firmware {fw}, protocolo P18A",
                            "The board answered: firmware {fw}, P18A protocol",
                            fw = fw
                        ),
                    );
                } else {
                    ok_line(ui, false, t!("La placa no respondió", "The board did not answer"));
                    hint(
                        ui,
                        t!(
                            "Revise el cable y la alimentación, o vuelva al paso 2 y elija la otra conexión.",
                            "Check the cable and power, or go back to step 2 and choose the other connection."
                        ),
                    );
                    if let Some((t, _)) = self.log.iter().rev().find(|(_, c)| *c == BAD) {
                        ui.label(RichText::new(t).size(11.5).color(BAD));
                    }
                    if ui.button(t!("Probar de nuevo", "Test again")).clicked() {
                        wz.ping_started = false;
                    }
                }
                ok
            }
            _ => {
                heading(ui, t!("¡Listo!", "Done!"));
                ok_line(ui, true, t!("El programador está conectado y responde.", "The programmer is connected and answering."));
                ui.add_space(6.0);
                hint(
                    ui,
                    t!(
                        "El indicador verde de arriba muestra en todo momento que el K150 está listo.",
                        "The green indicator at the top always shows that the K150 is ready."
                    ),
                );
                ui.add_space(10.0);
                if ui.button(RichText::new(t!("Grabar un PIC ahora ›", "Program a PIC now ›")).strong()).clicked() {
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
        // En Linux/macOS nusb usa el driver USB del sistema; no hay que instalar WinUSB.
        let has_winusb = svc.eq_ignore_ascii_case("winusb") || !cfg!(windows);
        let supports_usb =
            self.presence.adapter.as_ref().is_some_and(|(vid, pid, _)| *vid == crate::pl2303::VID && crate::pl2303::PIDS.contains(pid));
        let missing_driver = cfg!(windows) && self.presence.adapter.is_some() && svc.is_empty();
        let vendor = self.driver_options.iter().find(|o| !o.winusb && !o.service.is_empty()).cloned();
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
        let recommended = if ok && current != SIM {
            current
        } else if supports_usb && (has_winusb || missing_driver || !self.presence.present) {
            USB
        } else {
            COM
        };
        let choice = wz.choice.unwrap_or(recommended);
        let needs_install = |mode| match mode {
            COM => (cfg!(windows) && has_winusb) || missing_driver,
            USB => !has_winusb,
            _ => false,
        };
        let install_opt = |mode| match mode {
            COM => vendor.as_ref(),
            USB => winusb_opt.as_ref(),
            _ => None,
        };
        let available = |mode| match mode {
            COM => {
                if needs_install(COM) {
                    vendor.is_some()
                } else {
                    self.presence.adapter.is_some() || (self.presence.present && current == COM)
                }
            }
            USB => supports_usb && (!needs_install(USB) || winusb_opt.is_some()),
            _ => true,
        };
        let mode_name = |c: usize| match c {
            COM => t!("Puerto COM (driver del fabricante)", "COM port (vendor driver)"),
            USB => t!("USB directo (WinUSB + driver propio de PicBrnCraft)", "Direct USB (WinUSB + PicBrnCraft built-in driver)"),
            _ => t!("Simulador (sin placa)", "Simulator (no board)"),
        };

        match wz.step {
            0 => {
                heading(ui, t!("Estado actual", "Current state"));
                egui::Grid::new("drv_state").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                    ui.label(RichText::new(t!("Adaptador", "Adapter")).color(GRAY));
                    let adapter = match &self.presence.adapter {
                        Some((v, p, _)) => {
                            let rev = crate::pl2303::list()
                                .into_iter()
                                .find(|a| a.vid == *v && a.pid == *p)
                                .map(|a| tf!(" · revisión {}", " · revision {}", a.revision()))
                                .unwrap_or_default();
                            let (chip, _) = crate::protocol::usb_chip(*v, *p);
                            format!("{chip} (USB {v:04X}:{p:04X}){rev}")
                        }
                        None => t!("no detectado", "not found").into(),
                    };
                    ui.label(adapter);
                    ui.end_row();
                    ui.label(RichText::new(t!("Driver de Windows", "Windows driver")).color(GRAY));
                    ui.label(if self.presence.driver.is_empty() { "—".to_string() } else { self.presence.driver.clone() });
                    ui.end_row();
                    ui.label(RichText::new(t!("Paquete instalado", "Installed package")).color(GRAY));
                    ui.label(
                        self.driver_in_use()
                            .and_then(|i| self.driver_options.get(i))
                            .map(|o| o.label.clone())
                            .unwrap_or_else(|| "—".into()),
                    );
                    ui.end_row();
                    ui.label(RichText::new(t!("Conexión de la app", "App connection")).color(GRAY));
                    ui.label(if current == COM {
                        tf!("{} en {}", "{} on {}", mode_name(COM), self.s.port)
                    } else {
                        mode_name(current).to_string()
                    });
                    ui.end_row();
                    ui.label(RichText::new(t!("Placa", "Board")).color(GRAY));
                    ui.label(match &self.board {
                        Some((fw, at)) => {
                            tf!("respondió (firmware {fw}) el {}", "answered (firmware {fw}) on {}", crate::status::fmt_time(*at), fw = fw)
                        }
                        None => t!("sin comprobar", "not checked").into(),
                    });
                    ui.end_row();
                });
                ui.add_space(8.0);
                ok_line(ui, ok, &status);
                if self.s.simulate && ui.button(t!("Buscar placa física", "Find physical board")).clicked() {
                    self.s.simulate = false;
                    self.s.save();
                }
                if missing_driver {
                    hint(
                        ui,
                        t!(
                            "Elija una conexión para instalar un controlador. Para un PL2303 puede usar USB directo.",
                            "Choose a connection to install a driver. For a PL2303 you can use direct USB."
                        ),
                    );
                }
                if ui.button(t!("Ajustes avanzados…", "Advanced settings…")).clicked() {
                    self.ports = protocol::list_ports_detailed();
                    self.show_port = true;
                }
                ui.add_space(8.0);
                hint(
                    ui,
                    t!("Driver de Windows y conexión de la app deben ir juntos:", "The Windows driver and the app connection must match:"),
                );
                ui.label(t!(
                    "  • Driver del fabricante (Prolific) › la app usa el puerto COM.",
                    "  • Vendor driver (Prolific) › the app uses the COM port."
                ));
                ui.label(t!(
                    "  • WinUSB › la app habla directo por USB con su driver propio.",
                    "  • WinUSB › the app talks over direct USB with its built-in driver."
                ));
                true
            }
            1 => {
                heading(ui, t!("¿Cómo quiere conectar el K150?", "How do you want to connect the K150?"));
                let mut c = choice;
                ui.add_enabled_ui(available(COM), |ui| ui.radio_value(&mut c, COM, RichText::new(mode_name(COM)).strong()));
                hint(
                    ui,
                    t!(
                        "      Lo clásico: también lo ven MicroBrn y otros programas. Necesita el driver Prolific que acepte su chip.",
                        "      The classic way: MicroBrn and other programs see it too. Needs a Prolific driver that accepts your chip."
                    ),
                );
                if cfg!(windows) && needs_install(COM) && vendor.is_none() {
                    ui.label(
                        RichText::new(t!(
                            "      No hay un driver del fabricante instalado para este adaptador.",
                            "      No vendor driver is installed for this adapter."
                        ))
                        .size(11.5)
                        .color(BAD),
                    );
                    driver_recovery(ui);
                }
                ui.add_space(4.0);
                ui.add_enabled_ui(available(USB), |ui| ui.radio_value(&mut c, USB, RichText::new(mode_name(USB)).strong()));
                hint(
                    ui,
                    t!(
                        "      No depende del driver de Prolific (sirve con chips antiguos o clones). El adaptador deja de ser puerto COM.",
                        "      Independent of Prolific's driver (works with old chips or clones). The adapter is no longer a COM port."
                    ),
                );
                ui.add_space(4.0);
                ui.radio_value(&mut c, SIM, RichText::new(mode_name(SIM)).strong());
                hint(ui, t!("      Para practicar sin la placa.", "      To practice without the board."));
                if c != choice {
                    wz.choice = Some(c);
                    wz.applied = false;
                    wz.ping_started = false;
                    self.last_driver_result = None;
                }
                ui.add_space(10.0);
                ui.label(RichText::new(t!("Qué se hará:", "What will happen:")).strong());
                let plan = match (c, available(c), needs_install(c)) {
                    (SIM, _, _) => {
                        t!("Nada en Windows; la app usa el simulador.", "Nothing in Windows; the app uses the simulator.").to_string()
                    }
                    (_, false, _) => t!(
                        "Conecte un adaptador compatible o elija otra conexión.",
                        "Connect a compatible adapter or choose another connection."
                    )
                    .into(),
                    (_, true, true) => tf!(
                        "Instalar el driver «{}» (Windows pide permisos de administrador) y luego probar la placa.",
                        "Install the “{}” driver (Windows asks for administrator permission) and then test the board.",
                        install_opt(c).map_or("—", |o| o.label.as_str())
                    ),
                    (_, true, false) => t!(
                        "Nada en Windows (el driver ya es el correcto); solo cambia la conexión de la app y se prueba la placa.",
                        "Nothing in Windows (the driver is already right); only the app connection changes and the board is tested."
                    )
                    .into(),
                };
                ui.label(plan);
                available(c)
            }
            2 => {
                heading(ui, t!("Aplicar y probar", "Apply and test"));
                if !available(choice) {
                    ok_line(
                        ui,
                        false,
                        t!(
                            "La conexión elegida ya no está disponible. Vuelva a Elegir.",
                            "The selected connection is no longer available. Go back to Choose."
                        ),
                    );
                    return false;
                }
                wz.choice = Some(choice);
                // 1) Driver de Windows, si hace falta.
                if needs_install(choice) {
                    let Some(opt) = install_opt(choice) else {
                        ok_line(ui, false, t!("No hay un paquete de driver para instalar", "There is no driver package to install"));
                        return false;
                    };
                    ui.label(t!("Seleccione el paquete que Windows debe instalar.", "Choose the package Windows should install."));
                    if self.driver_rx.is_some() {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(t!(
                                "Instalando... acepte el aviso de permisos de Windows.",
                                "Installing... accept the Windows permission prompt."
                            ));
                        });
                    } else {
                        if let Some(Err(e)) = &self.last_driver_result {
                            ok_line(ui, false, e);
                            driver_recovery(ui);
                            if ui
                                .small_button(t!(
                                    "Hacerlo a mano (Administrador de dispositivos y guía)",
                                    "Do it by hand (Device Manager and guide)"
                                ))
                                .clicked()
                            {
                                self.show_driver_guide = true;
                                open_device_manager();
                            }
                        }
                        if let Some(Ok(msg)) = &self.last_driver_result {
                            ok_line(ui, true, msg);
                            hint(
                                ui,
                                t!(
                                    "Si el cambio aún no aparece, vuelva a conectar el K150 o reinicie si Windows lo solicita.",
                                    "If the change is not detected yet, reconnect the K150 or restart if Windows asks."
                                ),
                            );
                            if ui.button(t!("Revisar paquetes", "Check driver packages")).clicked() {
                                self.refresh_driver_options(true);
                                self.last_driver_result = None;
                            }
                        } else {
                            for (index, candidate) in self.driver_options.iter().enumerate() {
                                if candidate.winusb != opt.winusb || candidate.service.is_empty() {
                                    continue;
                                }
                                ui.horizontal_wrapped(|ui| {
                                    if ui.button(t!("Revisar e instalar…", "Review and install…")).clicked() {
                                        self.driver_pick = index;
                                        self.driver_confirm = true;
                                    }
                                    ui.label(&candidate.label);
                                });
                            }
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
                        _ if current == COM && ok => wz.applied = true,
                        _ if self.adapter_com_port().is_some() => wz.applied = self.use_com_port(),
                        _ => {}
                    }
                    self.board = None;
                    wz.ping_started = false;
                }
                if !wz.applied {
                    ok_line(ui, false, t!("No aparece el puerto COM del adaptador todavía", "The adapter's COM port has not shown up yet"));
                    if ui.button(t!("Elegir puerto y probar…", "Choose a port and test…")).clicked() {
                        self.ports = protocol::list_ports_detailed();
                        self.show_port = true;
                    }
                    return false;
                }
                ok_line(ui, true, &tf!("Conexión de la app: {}", "App connection: {}", mode_name(choice)));
                // 3) Probar la placa.
                if !wz.ping_started && self.busy.is_none() {
                    wz.ping_started = true;
                    self.start(ctx, Op::Ping);
                }
                if self.busy.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(t!("Probando la placa (sin voltajes)...", "Testing the board (no voltages)..."));
                    });
                    false
                } else if let Some((fw, _)) = &self.board {
                    ok_line(ui, true, &tf!("La placa respondió: firmware {fw}", "The board answered: firmware {fw}", fw = fw));
                    true
                } else {
                    ok_line(ui, false, t!("La placa no respondió", "The board did not answer"));
                    if let Some((t, _)) = self.log.iter().rev().find(|(_, c)| *c == BAD) {
                        ui.label(RichText::new(t).size(11.5).color(BAD));
                    }
                    if ui.button(t!("Probar de nuevo", "Test again")).clicked() {
                        wz.ping_started = false;
                    }
                    false
                }
            }
            _ => {
                heading(ui, t!("¡Listo!", "Done!"));
                let (ok, status) = self.driver_status();
                ok_line(ui, ok, &status);
                if let Some((fw, at)) = &self.board {
                    ok_line(
                        ui,
                        true,
                        &tf!("Placa {fw} respondió el {}", "Board {fw} answered on {}", crate::status::fmt_time(*at), fw = fw),
                    );
                }
                ui.add_space(6.0);
                hint(
                    ui,
                    t!(
                        "Puede volver a este asistente con el botón «Cambiar...» de la tarjeta Driver.",
                        "You can return to this wizard with the “Change...” button on the Driver card."
                    ),
                );
                true
            }
        }
    }

    // ------------------------------------------------------------------ grabar

    fn programmer_takes(&self, chip: &Chip) -> bool {
        if self.s.pk3() && !self.s.simulate {
            crate::pk3_device::algorithm(&chip.name).is_some()
        } else {
            chip.board_takes()
        }
    }

    fn wizard_programmer(&mut self, ui: &mut egui::Ui) {
        let before = self.s.programmer.clone();
        egui::ComboBox::from_id_salt("wizard_programmer").width(WIDTH).selected_text(&before).show_ui(ui, |ui| {
            for name in ["K128", "K149-A", "K149-B", "K150", "K182", crate::settings::PICKIT3] {
                ui.selectable_value(&mut self.s.programmer, name.to_string(), name);
            }
        });
        if self.s.programmer != before {
            self.board = None;
            self.s.save();
        }
    }

    fn burn_step(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, wz: &mut Wizard) -> bool {
        match wz.step {
            0 => {
                heading(ui, t!("1. ¿Qué PIC va a grabar?", "1. Which PIC are you programming?"));
                let mut pick = None;
                egui::Grid::new("wizard_device").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label(t!("Programador:", "Programmer:"));
                    self.wizard_programmer(ui);
                    ui.end_row();

                    let takes: Vec<usize> = (0..self.chips.len()).filter(|&i| self.programmer_takes(&self.chips[i])).collect();
                    let titles = ranges();
                    // Al cambiar de programador puede que la gama elegida ya no tenga chips.
                    if wz.range.is_some_and(|r| !takes.iter().any(|&i| range_of(&self.chips[i]) == r)) {
                        wz.range = None;
                    }
                    let all = t!("Todas las familias", "All families");
                    ui.label(t!("Familia:", "Family:"));
                    egui::ComboBox::from_id_salt("wizard_family").width(WIDTH).selected_text(wz.range.map_or(all, |r| titles[r])).show_ui(
                        ui,
                        |ui| {
                            ui.selectable_value(&mut wz.range, None, all);
                            for (range, title) in titles.into_iter().enumerate() {
                                if takes.iter().any(|&i| range_of(&self.chips[i]) == range) {
                                    ui.selectable_value(&mut wz.range, Some(range), title);
                                }
                            }
                        },
                    );
                    ui.end_row();

                    // Lo que se escribe filtra la lista del desplegable.
                    ui.label(t!("Buscar:", "Search:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut wz.filter).hint_text(t!("ej. 16F887", "e.g. 16F887")).desired_width(WIDTH - 8.0),
                    );
                    ui.end_row();

                    let f = wz.filter.trim().to_ascii_uppercase();
                    let mut families: std::collections::BTreeMap<(usize, String), Vec<usize>> = Default::default();
                    for i in takes {
                        let c = &self.chips[i];
                        if wz.range.is_none_or(|r| range_of(c) == r) && c.name.to_ascii_uppercase().contains(&f) {
                            families.entry((range_of(c), c.family_group())).or_default().push(i);
                        }
                    }
                    ui.label(t!("Chip:", "Device:"));
                    egui::ComboBox::from_id_salt("wizard_chip").width(WIDTH).height(240.0).selected_text(self.chip().name.clone()).show_ui(
                        ui,
                        |ui| {
                            let entry = |ui: &mut egui::Ui, i: usize, pick: &mut Option<usize>| {
                                if ui.selectable_label(i == self.chip_idx, RichText::new(&self.chips[i].name).monospace()).clicked() {
                                    *pick = Some(i);
                                }
                            };
                            let favs: Vec<usize> =
                                families.values().flatten().copied().filter(|&i| self.favs.has(&self.chips[i].name)).collect();
                            if !favs.is_empty() {
                                ui.label(RichText::new(t!("★ Favoritos", "★ Favorites")).strong().color(NAVY));
                                favs.into_iter().for_each(|i| entry(ui, i, &mut pick));
                            }
                            for ((_, family), chips) in &families {
                                ui.label(RichText::new(family).strong().color(NAVY));
                                chips.iter().for_each(|&i| entry(ui, i, &mut pick));
                            }
                            if families.is_empty() {
                                hint(ui, t!("Ningún chip coincide.", "No chip matches."));
                            }
                        },
                    );
                    ui.end_row();
                });
                if let Some(i) = pick {
                    self.select_chip(i);
                }
                let c = self.chip().clone();
                ui.add_space(6.0);
                let usable = self.programmer_takes(&c);
                if usable {
                    ok_line(ui, true, &tf!("Elegido: {}", "Selected: {}", c.description()));
                } else {
                    ok_line(
                        ui,
                        false,
                        &tf!(
                            "El {} no se puede grabar con este programador: elija otro",
                            "The {} cannot be programmed with this programmer: pick another",
                            c.name
                        ),
                    );
                }
                ui.horizontal(|ui| {
                    hint(ui, t!("¿No está en la lista?", "Not in the list?"));
                    if ui.small_button(t!("Añadir un chip propio...", "Add your own chip...")).clicked() {
                        self.chip_editor = Some(crate::chip_editor::ChipEditor::new(self.chip(), true));
                    }
                });
                usable
            }
            1 => {
                heading(ui, t!("2. Elija el archivo .hex", "2. Choose the .hex file"));
                hint(
                    ui,
                    t!(
                        "Es el programa compilado (MPLAB, XC8, CCS...) que va a quedar dentro del PIC.",
                        "It is the compiled program (MPLAB, XC8, CCS...) that will live inside the PIC."
                    ),
                );
                ui.add_space(6.0);
                if ui
                    .button(format!("{} {}", egui_phosphor::regular::FOLDER_OPEN, t!("Elegir archivo HEX...", "Choose HEX file...")))
                    .clicked()
                {
                    if let Some(p) = rfd::FileDialog::new().add_filter(t!("Archivo HEX", "HEX file"), &["hex", "HEX"]).pick_file() {
                        self.load_hex(p);
                    }
                }
                let chip = self.chip().clone();
                let has = self.file.is_some();
                if let Some(f) = &self.file {
                    ok_line(ui, true, &tf!("Archivo: {}", "File: {}", f.display()));
                    let used = self.image.used_rom_words(&chip);
                    ui.label(tf!(
                        "   {used} de {} palabras de programa · {} bytes de EEPROM · fusibles {}",
                        "   {used} of {} program words · {} EEPROM bytes · fuses {}",
                        chip.rom_size,
                        self.image.used_eeprom_bytes(),
                        self.image.fuses.iter().map(|f| format!("{f:04X}")).collect::<Vec<_>>().join(" "),
                        used = used
                    ));
                    if used == 0 {
                        ok_line(
                            ui,
                            false,
                            t!(
                                "El archivo no tiene programa para este chip: ¿es el chip correcto?",
                                "The file has no program for this chip: is it the right chip?"
                            ),
                        );
                    }
                    let meaning: Vec<String> = chip
                        .lists
                        .iter()
                        .filter_map(|l| {
                            let w = *self.image.fuses.get(l.fuse)?;
                            l.selected(w).map(|i| format!("{}: {}", crate::i18n::label(&l.name), crate::i18n::label(&l.options[i].name)))
                        })
                        .collect();
                    if !meaning.is_empty() {
                        ui.label(RichText::new(format!("   {}", meaning.join(" · "))).size(11.5).color(GRAY));
                    }
                    if ui.small_button(t!("Revisar o cambiar fusibles...", "Review or change fuses...")).clicked() {
                        self.sync_fuse_text();
                        self.show_fuses = true;
                    }
                } else {
                    ok_line(ui, false, t!("Todavía no eligió un archivo", "No file chosen yet"));
                }
                has
            }
            2 => {
                let chip = self.chip().clone();
                let pk3 = self.s.pk3() && !self.s.simulate;
                heading(ui, t!("3. Coloque el chip", "3. Insert the chip"));
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(270.0);
                        if pk3 {
                            draw_pk3(ui, &chip, self.icsp_mode, chip.lvp_enabled(&self.image.fuses));
                        } else {
                            super::theme::keep(&ui.painter().clone(), || draw_socket(ui, &chip, self.icsp_mode));
                        }
                    });
                    ui.vertical(|ui| {
                        // Con el PICkit 3 manda su base ZIF, no el zócalo de la K150.
                        let base = pk3.then(|| super::pk3_socket(&chip)).flatten();
                        let pin1 = if pk3 { base.map(|(pin1, _)| pin1) } else { chip.socket_pin1().filter(|_| !chip.icsp_only) };
                        if pin1.is_none() || self.icsp_mode {
                            ui.label(t!(
                                "1. Conecte el cable ICSP a la placa con su circuito.",
                                "1. Connect the ICSP cable from the board to your circuit."
                            ));
                            ui.label(t!(
                                "2. Conecte VPP, VDD, GND, PGD y PGC como en el dibujo.",
                                "2. Wire VPP, VDD, GND, PGD and PGC as in the drawing."
                            ));
                            if ui.button(t!("Ver dónde va cada cable...", "See where each wire goes...")).clicked() {
                                self.show_icsp = true;
                            }
                        } else {
                            if let Some((_, [j1, j2, j3])) = base {
                                ui.label(tf!(
                                    "Ponga los jumpers: J1 en {}, J2 en {} y J3 en {}.",
                                    "Set the jumpers: J1 to {}, J2 to {} and J3 to {}.",
                                    j1,
                                    j2,
                                    j3
                                ));
                            }
                            ui.label(t!("1. Levante la palanca del zócalo.", "1. Lift the socket lever."));
                            ui.label(tf!(
                                "2. Ponga el {} con la muesca hacia la palanca: el pin 1 del chip en el pin {} del zócalo.",
                                "2. Insert the {} with the notch toward the lever: chip pin 1 at socket pin {}.",
                                chip.name,
                                pin1.unwrap_or(1)
                            ));
                            ui.label(t!("3. Baje la palanca.", "3. Lower the lever."));
                        }
                        ui.add_space(8.0);
                        ui.checkbox(&mut wz.placed, RichText::new(t!("El chip está colocado", "The chip is in place")).strong());
                        ui.add_space(4.0);
                        hint(
                            ui,
                            t!(
                                "Un chip al revés se puede dañar al encender los voltajes.",
                                "A reversed chip can be damaged when voltages are applied."
                            ),
                        );
                    });
                });
                wz.placed
            }
            _ => {
                heading(ui, t!("4. Grabar", "4. Program"));
                let chip = self.chip().clone();
                let file = self.file.as_ref().map(|f| f.display().to_string()).unwrap_or_default();
                ui.label(format!("{} › {}", file, chip.name));
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut self.s.erase_first, t!("Borrar antes", "Erase first")).changed()
                        | ui.checkbox(&mut self.s.verify_after, t!("Verificar después", "Verify afterwards")).changed()
                    {
                        self.s.save();
                    }
                });
                if chip.is_16f88x() {
                    hint(
                        ui,
                        t!(
                            "Nota: con este firmware la segunda palabra de configuración (0x2008) no se graba.",
                            "Note: with this firmware the second configuration word (0x2008) is not written."
                        ),
                    );
                }
                ui.add_space(6.0);
                let busy = self.busy.is_some();
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(RichText::new(t!("▶ Grabar ahora", "▶ Program now")).size(16.0).strong())
                            .min_size(Vec2::new(180.0, 34.0)),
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
                            if ui.button(t!("Grabar otro chip igual", "Program another identical chip")).clicked() {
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

fn driver_recovery(ui: &mut egui::Ui) {
    if cfg!(windows) {
        ui.hyperlink_to(
            t!("Buscar un controlador compatible en Windows Update", "Find a compatible driver through Windows Update"),
            "https://support.microsoft.com/en-gb/windows/hardware/drivers/automatically-get-recommended-and-updated-hardware-drivers",
        );
    }
}

/// Abre el Administrador de dispositivos sin que parpadee una ventana de comandos.
fn open_device_manager() {
    #[cfg(not(windows))]
    {
        // Linux/macOS no tienen el Administrador de dispositivos de Windows.
        return;
    }
    #[cfg(windows)]
    {
        let mut command = std::process::Command::new("cmd");
        command.args(["/C", "start", "", "devmgmt.msc"]);
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
        let _ = command.spawn();
    }
}

/// Ancho de las listas del paso del chip.
const WIDTH: f32 = 300.0;

/// Gamas de Microchip, en el orden en que se muestran (ver `range_of`).
fn ranges() -> [&'static str; 4] {
    [
        t!("Gama base (12 bits)", "Baseline (12-bit)"),
        t!("Gama media (14 bits)", "Mid-range (14-bit)"),
        t!("Gama media mejorada (16F1xxx)", "Enhanced mid-range (16F1xxx)"),
        t!("Gama alta (PIC18)", "High-end (PIC18)"),
    ]
}

fn range_of(chip: &Chip) -> usize {
    match chip.family() {
        crate::chipdb::CoreFamily::Bit12 => 0,
        _ if chip.enhanced() => 2,
        crate::chipdb::CoreFamily::Bit14 => 1,
        crate::chipdb::CoreFamily::Bit16 => 3,
    }
}
