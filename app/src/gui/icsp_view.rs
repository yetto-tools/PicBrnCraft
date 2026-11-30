//! Ventana «Conexión ICSP»: si el chip elegido lo admite, el conector de la placa, los cables
//! por color y las patas del PIC donde va cada uno. Los datos están en `crate::icsp`.

use super::*;
use crate::icsp::{self, Pins, Signal, Support, CONNECTOR};
use egui::{pos2, Align2, FontId, Pos2, Rect};

pub(super) fn wire_color(s: Signal) -> Color32 {
    match s {
        Signal::Vpp => Color32::from_rgb(0xE0, 0x7A, 0x00),
        Signal::Vdd => Color32::from_rgb(0xD0, 0x20, 0x20),
        Signal::Gnd => Color32::from_rgb(0x30, 0x30, 0x30),
        Signal::Pgd => Color32::from_rgb(0x1E, 0x6A, 0xD0),
        Signal::Pgc => Color32::from_rgb(0x8A, 0x2B, 0xB0),
        Signal::Nc => Color32::from_rgb(0x90, 0x90, 0x90),
    }
}

fn join(v: &[u32]) -> String {
    let t: Vec<String> = v.iter().map(u32::to_string).collect();
    match t.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} y {last}", rest.join(", ")),
        _ => t.join(""),
    }
}

/// Resumen para el panel del chip: "sí", "sin pines", "no".
pub(super) fn summary(chip: &Chip) -> &'static str {
    match icsp::support(chip) {
        Support::Yes(p) if p.known => "sí",
        Support::Yes(_) => "sí (pines por confirmar)",
        Support::NoPins(_) => "sí (sin pines)",
        Support::No(_) => "no",
    }
}

/// Conector en el panel lateral: contacto de la placa y pata del PIC.
pub(super) fn draw_connector(p: &egui::Painter, rect: Rect, chip: &Chip) {
    let pins = match icsp::support(chip) {
        Support::Yes(p) => Some(p),
        _ => None,
    };
    p.text(
        rect.center_top() + Vec2::new(0.0, 18.0),
        Align2::CENTER_CENTER,
        "Conector ICSP › pata del PIC",
        FontId::proportional(14.0),
        Color32::WHITE,
    );
    let step = ((rect.height() - 118.0) / 6.0).min(34.0);
    for (i, s) in CONNECTOR.iter().enumerate() {
        let y = rect.top() + 52.0 + i as f32 * step;
        let c = pos2(rect.left() + 28.0, y);
        p.rect_filled(Rect::from_center_size(c, Vec2::splat(20.0)), if i == 0 { 1.0 } else { 10.0 }, wire_color(*s));
        p.rect_stroke(
            Rect::from_center_size(c, Vec2::splat(20.0)),
            if i == 0 { 1.0 } else { 10.0 },
            Stroke::new(1.0_f32, Color32::WHITE),
            egui::StrokeKind::Outside,
        );
        p.text(c, Align2::CENTER_CENTER, (i + 1).to_string(), FontId::monospace(12.0), Color32::WHITE);
        p.text(pos2(c.x + 20.0, y), Align2::LEFT_CENTER, s.name(), FontId::monospace(14.0), Color32::WHITE);
        let target = match (&pins, s) {
            (_, Signal::Nc) => "no se conecta".to_string(),
            (Some(p), _) => {
                let v = p.of(*s);
                format!("pata{} {}", if v.len() == 1 { "" } else { "s" }, join(&v))
            }
            (None, _) => "—".to_string(),
        };
        p.text(pos2(c.x + 66.0, y), Align2::LEFT_CENTER, target, FontId::proportional(13.0), Color32::from_rgb(0xFF, 0xE0, 0x80));
    }
    if let Some(n) = pins.as_ref().and_then(|p| p.pgm) {
        let note = p.layout(pgm_text(n), FontId::proportional(11.5), Color32::WHITE, rect.width() - 28.0);
        p.galley(pos2(rect.left() + 16.0, rect.top() + 70.0 + step * 5.0), note, Color32::WHITE);
    }
}

/// Dibujo grande: trozo de placa, cables y PIC visto desde arriba.
fn draw_wiring(ui: &mut egui::Ui, chip: &Chip, pins: &Pins, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter_at(rect);
    let background = Color32::from_rgb(0xF7, 0xF7, 0xF3);
    p.rect_filled(rect, 6.0, background);
    p.rect_stroke(rect, 6.0, Stroke::new(1.0_f32, GRAY), egui::StrokeKind::Inside);

    // Extremo derecho de la placa, como en la foto: con el zócalo arriba y el USB a la
    // izquierda, los contactos son, de arriba abajo, -NC, PGC, PGD, GND, VDD, VPP.
    let cy = rect.center().y;
    // PGM lleva su resistencia a GND al lado: se le deja sitio.
    let pgm_right = pins.is_dip() && pins.pgm.is_some_and(|n| n > pins.count / 2);
    let pgm_left = pins.is_dip() && pins.pgm.is_some_and(|n| n <= pins.count / 2);
    let cx = rect.right() - if pgm_right { 226.0 } else { 178.0 };
    let scale = ((size.y - 46.0) / icsp_board::CORNER_H)
        .min((size.x - if pgm_right { 468.0 } else { 420.0 }) / icsp_board::corner_size(1.0).x)
        .clamp(0.7, 1.35);
    // En una ventana estrecha la miniatura va debajo de la placa, que se encoge para dejarle sitio.
    let narrow = size.x < 690.0;
    let scale = if narrow { scale.min((size.y - 46.0 - 145.0) / icsp_board::CORNER_H).max(0.6) } else { scale };
    let board = Rect::from_min_size(rect.min + Vec2::new(8.0, 38.0), icsp_board::corner_size(scale));
    p.text(rect.min + Vec2::new(9.0, 6.0), Align2::LEFT_TOP, "Placa vista desde arriba", FontId::proportional(12.5), DARK);
    p.text(rect.min + Vec2::new(9.0, 21.0), Align2::LEFT_TOP, "zócalo arriba, USB a la izquierda", FontId::proportional(11.0), GRAY);
    icsp_board::draw_corner(&p, board.min, scale, background);
    let points = icsp_board::contacts(board.min, scale);
    let contact = |s: Signal| -> Pos2 { points[CONNECTOR.iter().position(|c| *c == s).unwrap_or(0)] };
    // Rótulo de cada contacto, fuera de la placa, y un tramo de cable hasta él.
    let pill = Vec2::new(46.0, (18.0 * scale - 3.0).clamp(10.0, 19.0));
    let pill_x = board.right() + 8.0;
    let wires_x = pill_x + pill.x;
    for s in CONNECTOR {
        let c = contact(s);
        p.line_segment([c, pos2(pill_x, c.y)], Stroke::new(2.5_f32, wire_color(s)));
        let r = Rect::from_min_size(pos2(pill_x, c.y - pill.y / 2.0), pill);
        p.rect_filled(r, 3.0, wire_color(s));
        p.text(r.center(), Align2::CENTER_CENTER, s.name(), FontId::monospace((pill.y - 4.0).clamp(9.0, 13.0)), Color32::WHITE);
    }
    icsp_board::draw_contacts(&p, board.min, scale);

    // Miniatura de la placa entera en el hueco de abajo, si cabe.
    let free_right = if pins.is_dip() { cx - 42.0 - 84.0 - if pgm_left { 66.0 } else { 0.0 } } else { rect.right() };
    let mini_x = if narrow { rect.left() + 10.0 } else { board.right() + 12.0 };
    let mut mini_w = (free_right - mini_x - 8.0).min(210.0);
    if narrow {
        mini_w = mini_w.min((rect.bottom() - board.bottom() - 34.0) / icsp_board::OVERVIEW_RATIO);
    }
    let mini_h = mini_w * icsp_board::OVERVIEW_RATIO;
    if mini_w >= 110.0 {
        let mini = Rect::from_min_size(pos2(mini_x, rect.bottom() - mini_h - 10.0), Vec2::new(mini_w, mini_h));
        icsp_board::draw_overview(&p, mini);
        p.text(mini.left_top() - Vec2::new(0.0, 5.0), Align2::LEFT_BOTTOM, "En rojo: la parte que se ve", FontId::proportional(11.5), BAD);
    }
    if !pins.is_dip() {
        p.text(
            pos2(wires_x + (rect.right() - wires_x) / 2.0, cy),
            Align2::CENTER_CENTER,
            format!("{} en {}:\nuse la tabla de la derecha\n(no se dibuja este encapsulado)", chip.name, pins.package),
            FontId::proportional(14.0),
            DARK,
        );
        if let Some(n) = pins.pgm {
            p.text(
                pos2(wires_x + (rect.right() - wires_x) / 2.0, cy + 44.0),
                Align2::CENTER_TOP,
                pgm_text(n),
                FontId::proportional(12.0),
                EDITED,
            );
        }
        return;
    }

    // PIC en DIP, visto desde arriba, con la muesca arriba.
    let rows = pins.count / 2;
    let pitch = ((size.y - 112.0) / rows as f32).min(30.0);
    let tag = Vec2::new(64.0, (pitch - 2.0).clamp(10.0, 20.0));
    let half = 42.0;
    // El chip se baja un poco si un cable quedaría a la misma altura que el contacto de otro
    // (se verían como un solo cable).
    let base = cy + 14.0 - pitch * rows as f32 / 2.0;
    let clash = |dy: f32| {
        CONNECTOR.iter().any(|s| {
            pins.of(*s).iter().filter(|n| **n <= rows).any(|n| {
                let y = base + dy + pitch * (*n as f32 - 0.5);
                CONNECTOR.iter().any(|o| o != s && (contact(*o).y - y).abs() < 5.0)
            })
        })
    };
    let top = base + (0..22).map(|i| i as f32).find(|dy| !clash(*dy)).unwrap_or(0.0);
    let body = Rect::from_min_max(pos2(cx - half, top), pos2(cx + half, top + pitch * rows as f32));
    let pin_pos = |n: u32| -> (Pos2, bool) {
        if n <= rows {
            (pos2(body.left(), top + pitch * (n as f32 - 0.5)), true)
        } else {
            (pos2(body.right(), top + pitch * ((pins.count - n) as f32 + 0.5)), false)
        }
    };
    for n in 1..=pins.count {
        let (c, left) = pin_pos(n);
        let d = if left { -10.0 } else { 10.0 };
        p.rect_filled(Rect::from_two_pos(pos2(c.x, c.y - 2.5), pos2(c.x + d, c.y + 2.5)), 0.0, Color32::from_gray(160));
    }
    p.rect_filled(body, 4.0, Color32::from_rgb(0x1C, 0x1C, 0x20));
    p.circle_filled(body.center_top(), 8.0, Color32::from_gray(110));
    p.circle_filled(pos2(body.left() + 9.0, top + pitch * 0.5), 3.5, Color32::from_rgb(0xFF, 0xD8, 0x30));
    p.text(body.center(), Align2::CENTER_CENTER, &chip.name, FontId::monospace(14.0), Color32::WHITE);
    p.text(
        pos2(cx, rect.bottom() - 13.0),
        Align2::CENTER_CENTER,
        format!("{} visto desde arriba", pins.package),
        FontId::proportional(12.0),
        GRAY,
    );

    let mut tags: Vec<(Signal, u32)> = Vec::new();
    for s in CONNECTOR {
        tags.extend(pins.of(s).into_iter().map(|n| (s, n)));
    }
    // Cables: cada uno por su propio carril para que no se tapen. Los de las patas de la
    // derecha pasan por encima del chip.
    let mut right_lanes = 0;
    for (k, (s, n)) in tags.iter().enumerate() {
        let (c, left) = pin_pos(*n);
        let a = pos2(wires_x, contact(*s).y);
        let lane = wires_x + 8.0 + k as f32 * 8.0;
        let mut pts = vec![a, pos2(lane, a.y)];
        if left {
            pts.push(pos2(lane, c.y));
            pts.push(pos2(c.x - 10.0 - tag.x, c.y));
        } else {
            let over = rect.top() + 10.0 + k as f32 * 8.0;
            let side = rect.right() - 8.0 - right_lanes as f32 * 8.0;
            right_lanes += 1;
            pts.push(pos2(lane, over));
            pts.push(pos2(side, over));
            pts.push(pos2(side, c.y));
            pts.push(pos2(c.x + 10.0 + tag.x, c.y));
        }
        p.add(egui::Shape::line(pts, Stroke::new(2.5_f32, wire_color(*s))));
    }
    let label = |n: u32, text: String, color: Color32| {
        let (c, left) = pin_pos(n);
        let x = if left { c.x - 10.0 - tag.x / 2.0 } else { c.x + 10.0 + tag.x / 2.0 };
        let r = Rect::from_center_size(pos2(x, c.y), tag);
        p.rect_filled(r, 3.0, color);
        p.text(r.center(), Align2::CENTER_CENTER, text, FontId::monospace((tag.y - 4.0).clamp(9.0, 13.0)), Color32::WHITE);
    };
    for (s, n) in &tags {
        label(*n, format!("{n} {}", s.name()), wire_color(*s));
    }
    if let Some(n) = pins.pgm {
        label(n, format!("{n} PGM"), Color32::from_gray(120));
        // Pata › resistencia de 10 k › GND. Va aparte: no llega ningún cable del conector.
        let (c, left) = pin_pos(n);
        let d = if left { -1.0 } else { 1.0 };
        let x = c.x + d * (10.0 + tag.x);
        let at = |dx: f32, dy: f32| pos2(x + d * dx, c.y + dy);
        let gray = Stroke::new(2.0_f32, Color32::from_gray(90));
        p.line_segment([at(0.0, 0.0), at(52.0, 0.0)], gray);
        p.line_segment([at(52.0, 0.0), at(52.0, 9.0)], gray);
        let body = Rect::from_center_size(at(25.0, 0.0), Vec2::new(34.0, 13.0));
        p.rect_filled(body, 2.0, Color32::from_rgb(0xF0, 0xDC, 0xB4));
        p.rect_stroke(body, 2.0, Stroke::new(1.0_f32, DARK), egui::StrokeKind::Inside);
        p.text(body.center(), Align2::CENTER_CENTER, "10 k", FontId::proportional(11.0), DARK);
        for (i, w) in [7.0, 4.5, 2.0].into_iter().enumerate() {
            let y = 9.0 + 3.0 * i as f32;
            p.line_segment([at(52.0 - w, y), at(52.0 + w, y)], gray);
        }
        let note_x = if left { x - 60.0 } else { c.x + 10.0 };
        let note = p.layout(pgm_text(n), FontId::proportional(10.5), EDITED, 144.0);
        // Si taparía la etiqueta de otra pata, baja hasta debajo de la última de ese lado.
        let below: Vec<f32> =
            tags.iter().map(|(_, n)| pin_pos(*n)).filter(|(q, l)| *l == left && q.y > c.y).map(|(q, _)| q.y - tag.y / 2.0).collect();
        let first = below.iter().copied().fold(f32::MAX, f32::min);
        let last = below.iter().copied().fold(0.0, f32::max);
        let note_y = if c.y + 18.0 + note.size().y > first { last + tag.y + 4.0 } else { c.y + 18.0 };
        p.galley(pos2(note_x, note_y), note, EDITED);
    }
}

/// Aviso de PGM que acompaña al dibujo.
fn pgm_text(n: u32) -> String {
    format!("PGM (pata {n}) no está en el conector. Si LVP está activo, llévela a GND con 10\u{a0}k.")
}

impl App {
    pub(super) fn icsp_window(&mut self, ctx: &egui::Context) {
        // «Voltajes y tiempos» se abre desde aquí: mientras esté abierta, esta se oculta.
        if !self.show_icsp || self.show_power {
            return;
        }
        let chip = self.chip().clone();
        let support = icsp::support(&chip);
        let line = icsp::vpp_line(&self.s.apply(&chip).power_sequence);
        let screen = ctx.screen_rect();
        let width = (screen.width() - 30.0).clamp(760.0, 1100.0);
        let body_h = (screen.height() - 190.0).clamp(320.0, 520.0);
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("icsp_modal")).show(ctx, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Conexión ICSP — {}", chip.name)).size(19.0).strong().color(NAVY));
                let (text, color) = match &support {
                    Support::Yes(p) if p.known => ("✔ Admite ICSP", OKGREEN),
                    Support::Yes(_) => ("⚠ Chip propio: pines supuestos por su encapsulado", EDITED),
                    Support::NoPins(_) => ("⚠ Admite ICSP, sin pines en la app", EDITED),
                    Support::No(_) => ("✖ No admite ICSP", BAD),
                };
                ui.label(RichText::new(text).strong().color(color));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new("✖").size(15.0)).frame(false)).clicked() {
                        close = true;
                    }
                });
            });
            ui.label(
                RichText::new("ICSP (programación serie en circuito): graba el PIC sin sacarlo de su placa, con 5 cables.")
                    .size(12.5)
                    .color(GRAY),
            );
            ui.separator();
            match &support {
                Support::Yes(pins) => {
                    ui.horizontal_top(|ui| {
                        let text_w = if width < 1000.0 { 290.0 } else { 370.0 };
                        draw_wiring(ui, &chip, pins, Vec2::new(width - text_w - 16.0, body_h));
                        ui.vertical(|ui| {
                            ui.set_width(text_w);
                            egui::ScrollArea::vertical().id_salt("icsp_text").max_height(body_h).show(ui, |ui| {
                                connection_table(ui, pins);
                                notes(ui, pins, line);
                            });
                        });
                    });
                }
                Support::NoPins(t) | Support::No(t) => {
                    ui.add_space(10.0);
                    ui.label(RichText::new(*t).size(15.0));
                    ui.add_space(10.0);
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.icsp_mode, "Modo ICSP (muestra el conector en vez del zócalo)")
                    .on_hover_text("Solo cambia el dibujo y los avisos: la app envía a la placa las mismas órdenes en ambos modos");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cerrar").clicked() {
                        close = true;
                    }
                    if ui.button("Voltajes y tiempos...").on_hover_text("Para medir VPP antes de conectar el PIC").clicked() {
                        self.show_power = true;
                    }
                });
            });
        });
        if close || (modal.should_close() && !self.show_power) {
            self.show_icsp = false;
        }
    }
}

fn connection_table(ui: &mut egui::Ui, pins: &Pins) {
    egui::Grid::new("icsp_table").striped(true).num_columns(3).spacing([10.0, 4.0]).show(ui, |ui| {
        for t in ["K150", "Pata del PIC", "Qué es"] {
            ui.label(RichText::new(t).color(GRAY));
        }
        ui.end_row();
        for (i, s) in CONNECTOR.iter().enumerate() {
            ui.label(RichText::new(format!("{} {}", i + 1, s.name())).monospace().strong().color(wire_color(*s)));
            let v = pins.of(*s);
            ui.label(RichText::new(if v.is_empty() { "—".to_string() } else { join(&v) }).monospace().strong());
            ui.label(RichText::new(s.meaning()).size(12.5));
            ui.end_row();
        }
    });
    ui.add_space(4.0);
}

fn notes(ui: &mut egui::Ui, pins: &Pins, line: Option<&str>) {
    let para = |ui: &mut egui::Ui, text: &str, color: Color32| {
        ui.label(RichText::new(text).size(12.5).color(color));
        ui.add_space(3.0);
    };
    if let Some(n) = pins.note {
        para(ui, &format!("⚠ {n}"), EDITED);
    }
    if !pins.known {
        para(ui, "⚠ Este chip no está en la tabla de la app. Confirme cada pata en su hoja de datos antes de conectar.", BAD);
    }
    if let Some(l) = line {
        para(
            ui,
            &format!(
                "⚠ Sin confirmar en su placa: para este chip el programa enciende {l}, y el conector tiene un solo VPP. \
                 Antes de la primera vez, sin PIC ni circuito conectado, use «Voltajes y tiempos» y mida entre VPP y GND \
                 del conector: deben salir unos 13 V. Si no salen, no grabe por ICSP."
            ),
            BAD,
        );
    }
    ui.label(RichText::new("Antes de conectar").strong());
    para(ui, "1. Deje vacío el zócalo: comparte señales con el conector.", DARK);
    para(ui, "2. Conecte primero GND. Si el PIC tiene varias patas VDD o GND, conéctelas todas.", DARK);
    para(ui, "3. Alimente el circuito solo desde el K150 (5 V), sin otra fuente a la vez. No lo use con circuitos de 3,3 V.", DARK);
    para(ui, "4. En MCLR, 10 k a VDD con un diodo: los 13 V no deben llegar al resto del circuito. Quite condensadores de esa pata.", DARK);
    para(ui, "5. Nada que cargue PGD y PGC (LED, condensadores, otros chips). Cables cortos, menos de 20 cm.", DARK);
    if let Some(n) = pins.pgm {
        para(ui, &format!("6. {}", pgm_text(n)), DARK);
    }
    para(
        ui,
        "El orden del conector se leyó en la foto de su placa. Las patas del PIC son las de su hoja de datos y no se han probado en la placa: compárelas antes de aplicar voltaje.",
        GRAY,
    );
}
