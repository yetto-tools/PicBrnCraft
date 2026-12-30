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

/// Colores del conector del PICkit 3, como en sus diagramas.
pub(super) fn pk3_color(s: Signal) -> Color32 {
    match s {
        Signal::Vpp | Signal::Vdd => Color32::from_rgb(0xD3, 0x1F, 0x26),
        Signal::Gnd => Color32::from_rgb(0x1A, 0x1A, 0x1A),
        Signal::Pgd => Color32::from_rgb(0x00, 0x8A, 0x3C),
        Signal::Pgc => Color32::from_rgb(0xD8, 0x6A, 0x00),
        Signal::Nc => Color32::from_rgb(0x8A, 0x80, 0x55),
    }
}

fn color_of(s: Signal, pk3: bool) -> Color32 {
    if pk3 {
        pk3_color(s)
    } else {
        wire_color(s)
    }
}

fn name_of(s: Signal, pk3: bool) -> &'static str {
    match s {
        Signal::Vpp if pk3 => "MCLR",
        Signal::Gnd if pk3 => "VSS",
        // La pata 6 del PICkit 3 es PGM: solo se usa al programar en bajo voltaje (LVP).
        Signal::Nc if pk3 => "PGM",
        _ => s.name(),
    }
}

/// Conector del PICkit 3: seis patas juntas en el borde `x`, la 1 arriba, y cada cable abriéndose desde la suya hasta
/// la altura `rows[i]`, donde termina en `end`. Las patas de arriba doblan en orden y las de abajo al revés para que
/// ningún cable cruce a otro.
pub(super) fn pk3_header(p: &egui::Painter, x: f32, center: f32, rows: &[f32; 6], end: f32, pin6: bool) {
    const PITCH: f32 = 11.0;
    let dark = Color32::from_gray(30);
    p.rect_filled(Rect::from_min_max(pos2(x, center - PITCH * 3.0 - 1.0), pos2(x + 7.0, center + PITCH * 3.0 + 1.0)), 1.0, dark);
    // Los cables se abren junto al conector y siguen rectos, para no cruzar los rótulos.
    let lane = 34.0 / 3.0;
    for (i, s) in CONNECTOR.iter().enumerate() {
        let from = center + PITCH * (i as f32 - 2.5);
        let turn = x + 12.0 + lane * if i < 3 { i as f32 } else { (5 - i) as f32 };
        let pin = Rect::from_center_size(pos2(x + 8.0, from), Vec2::new(9.0, 4.0));
        p.rect_filled(pin, 0.5, Color32::from_gray(90));
        if *s == Signal::Nc && !pin6 {
            continue;
        }
        let points = vec![pos2(x + 12.0, from), pos2(turn, from), pos2(turn, rows[i]), pos2(end, rows[i])];
        p.add(egui::Shape::line(points, Stroke::new(2.0_f32, pk3_color(*s))));
    }
}

fn join(v: &[u32]) -> String {
    let t: Vec<String> = v.iter().map(u32::to_string).collect();
    match t.split_last() {
        Some((last, rest)) if !rest.is_empty() => tf!("{} y {last}", "{} and {last}", rest.join(", "), last = last),
        _ => t.join(""),
    }
}

/// Resumen para el panel del chip: "sí", "sin pines", "no".
pub(super) fn summary(chip: &Chip) -> &'static str {
    match icsp::support(chip) {
        Support::Yes(p) if p.known => t!("sí", "yes"),
        Support::Yes(_) => t!("sí (pines por confirmar)", "yes (pins unconfirmed)"),
        Support::NoPins(_) => t!("sí (sin pines)", "yes (no pins)"),
        Support::No(_) => "no",
    }
}

/// Conector de la K150 en el panel lateral: el trozo de placa con sus seis contactos (el 1 abajo, como en la placa) y
/// un cable desde cada uno hasta la pata del PIC.
pub(super) fn draw_connector(p: &egui::Painter, rect: Rect, chip: &Chip) {
    let pins = match icsp::support(chip) {
        Support::Yes(p) => Some(p),
        _ => None,
    };
    p.rect_filled(rect, 6.0, Color32::WHITE);
    let text = |pos: Pos2, align: Align2, s: String, size: f32, color: Color32| {
        p.text(pos, align, s, FontId::proportional(size), color);
    };
    text(rect.center_top() + Vec2::new(0.0, 15.0), Align2::CENTER_CENTER, tf!("K150 › {}", "K150 › {}", chip.name), 13.0, DARK);

    // El mismo trozo de placa del dibujo grande, recortado a la zona del conector (alturas de la foto).
    const FROM: f32 = 20.0;
    const TALL: f32 = 195.0;
    const PILL: f32 = 40.0;
    let scale = ((rect.width() - PILL - 118.0) / icsp_board::corner_size(1.0).x).min((rect.height() - 120.0) / TALL).clamp(0.6, 1.2);
    let view = Rect::from_min_size(rect.min + Vec2::new(8.0, 30.0), Vec2::new(icsp_board::corner_size(scale).x, TALL * scale));
    let origin = view.min - Vec2::new(0.0, (FROM - 12.0) * scale);
    icsp_board::draw_corner(&p.with_clip_rect(view.intersect(p.clip_rect())), origin, scale, Color32::WHITE);

    let pill_x = view.right() + 4.0;
    for (s, c) in CONNECTOR.iter().zip(icsp_board::contacts(origin, scale)) {
        let color = wire_color(*s);
        let to = match (&pins, s) {
            (_, Signal::Nc) => t!("no se conecta", "not connected").to_string(),
            (Some(pins), _) => {
                let v = pins.of(*s);
                if v.len() > 1 {
                    tf!("patas {}", "pins {}", join(&v))
                } else {
                    tf!("pata {}", "pin {}", join(&v))
                }
            }
            (None, _) => "—".to_string(),
        };
        p.line_segment([c, pos2(pill_x, c.y)], Stroke::new(2.5_f32, color));
        let pill = Rect::from_min_size(pos2(pill_x, c.y - 8.0), Vec2::new(PILL, 16.0));
        p.rect_filled(pill, 3.0, color);
        text(pill.center(), Align2::CENTER_CENTER, s.name().to_string(), 10.0, Color32::WHITE);
        text(pos2(pill.right() + 5.0, c.y), Align2::LEFT_CENTER, to, 12.0, DARK);
    }
    icsp_board::draw_contacts(p, origin, scale);
    if let Some(n) = pins.as_ref().and_then(|p| p.pgm) {
        let note = p.layout(pgm_text(n), FontId::proportional(11.0), DARK, rect.width() - 24.0);
        p.galley(pos2(rect.left() + 12.0, view.bottom() + 10.0), note, DARK);
    }
}

/// Dibujo grande: trozo de placa, cables y PIC visto desde arriba.
fn draw_wiring(ui: &mut egui::Ui, chip: &Chip, pins: &Pins, size: Vec2, pk3: bool, lvp: bool) {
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
    // Con el PICkit 3 se dibuja él en lugar de la placa; sus patas 1 a 6 van en el mismo orden que `CONNECTOR`.
    let (points, pill_x) = if pk3 {
        draw_pickit(&p, board, scale, lvp && pins.pgm.is_some())
    } else {
        (icsp_board::contacts(board.min, scale).to_vec(), board.right() + 8.0)
    };
    if !pk3 {
        p.text(
            rect.min + Vec2::new(9.0, 6.0),
            Align2::LEFT_TOP,
            t!("Placa vista desde arriba", "Board seen from above"),
            FontId::proportional(12.5),
            DARK,
        );
        p.text(
            rect.min + Vec2::new(9.0, 21.0),
            Align2::LEFT_TOP,
            t!("zócalo arriba, USB a la izquierda", "socket on top, USB to the left"),
            FontId::proportional(11.0),
            GRAY,
        );
        icsp_board::draw_corner(&p, board.min, scale, background);
    }
    let contact = |s: Signal| -> Pos2 { points[CONNECTOR.iter().position(|c| *c == s).unwrap_or(0)] };
    // Rótulo de cada contacto, fuera de la placa, y un tramo de cable hasta él.
    let pill = Vec2::new(46.0, (18.0 * scale - 3.0).clamp(10.0, 19.0));
    let wires_x = pill_x + pill.x;
    for s in CONNECTOR {
        let c = contact(s);
        if !(pk3 && s == Signal::Nc) || (lvp && pins.pgm.is_some()) {
            p.line_segment([c, pos2(pill_x, c.y)], Stroke::new(2.5_f32, color_of(s, pk3)));
        }
        let r = Rect::from_min_size(pos2(pill_x, c.y - pill.y / 2.0), pill);
        p.rect_filled(r, 3.0, color_of(s, pk3));
        p.text(r.center(), Align2::CENTER_CENTER, name_of(s, pk3), FontId::monospace((pill.y - 4.0).clamp(9.0, 13.0)), Color32::WHITE);
    }
    if !pk3 {
        icsp_board::draw_contacts(&p, board.min, scale);
    }

    // Miniatura de la placa entera en el hueco de abajo, si cabe.
    let free_right = if pins.is_dip() { cx - 52.0 - 84.0 - if pgm_left { 66.0 } else { 0.0 } } else { rect.right() };
    let mini_x = if narrow { rect.left() + 10.0 } else { board.right() + 12.0 };
    let mut mini_w = (free_right - mini_x - 8.0).min(210.0);
    if narrow {
        mini_w = mini_w.min((rect.bottom() - board.bottom() - 34.0) / icsp_board::OVERVIEW_RATIO);
    }
    let mini_h = mini_w * icsp_board::OVERVIEW_RATIO;
    if !pk3 && mini_w >= 110.0 {
        let mini = Rect::from_min_size(pos2(mini_x, rect.bottom() - mini_h - 10.0), Vec2::new(mini_w, mini_h));
        icsp_board::draw_overview(&p, mini);
        p.text(
            mini.left_top() - Vec2::new(0.0, 5.0),
            Align2::LEFT_BOTTOM,
            t!("En rojo: la parte que se ve", "In red: the part shown"),
            FontId::proportional(11.5),
            BAD,
        );
    }
    if !pins.is_dip() {
        p.text(
            pos2(wires_x + (rect.right() - wires_x) / 2.0, cy),
            Align2::CENTER_CENTER,
            tf!(
                "{} en {}:\nuse la tabla de la derecha\n(no se dibuja este encapsulado)",
                "{} in {}:\nuse the table on the right\n(this package is not drawn)",
                chip.name,
                pins.package
            ),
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
    // Los de 600 milésimas (28 patas o más) van más anchos, como son.
    let half = if rows >= 14 { 52.0 } else { 42.0 };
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
    // Patas metálicas: hombro ancho pegado al cuerpo y punta fina hacia el cable.
    for n in 1..=pins.count {
        let (c, left) = pin_pos(n);
        let d = if left { -1.0 } else { 1.0 };
        for (from, to, tall) in [(0.0, 4.0, pitch * 0.6), (4.0, 10.0, pitch * 0.3)] {
            let leg = Rect::from_two_pos(pos2(c.x + d * from, c.y - tall / 2.0), pos2(c.x + d * to, c.y + tall / 2.0));
            p.rect_filled(leg, 1.0, Color32::from_rgb(0xB4, 0xBA, 0xC2));
        }
    }
    draw_dip_body(&p, body, 1.0, rows >= 14, background);
    p.circle_filled(pos2(body.left() + 9.0, top + pitch * 0.5), 3.5, Color32::from_rgb(0xFF, 0xD8, 0x30));
    // El nombre a lo largo, como viene impreso; en los cortos, donde no cabe girado, va derecho.
    let name = p.layout_no_wrap(chip.name.clone(), FontId::monospace(15.0), Color32::WHITE);
    let size = name.size();
    if size.x + 16.0 <= body.height() && rows >= 10 {
        let pos = body.center() + Vec2::new(-size.y / 2.0, size.x / 2.0);
        p.add(egui::epaint::TextShape::new(pos, name, Color32::WHITE).with_angle(-std::f32::consts::FRAC_PI_2));
    } else {
        p.galley(body.center() - size / 2.0, name, Color32::WHITE);
    }
    p.text(
        pos2(cx, rect.bottom() - 13.0),
        Align2::CENTER_CENTER,
        tf!("{} visto desde arriba", "{} seen from above", pins.package),
        FontId::proportional(12.0),
        GRAY,
    );

    let mut tags: Vec<(Signal, u32)> = Vec::new();
    for s in CONNECTOR {
        tags.extend(pins.of(s).into_iter().map(|n| (s, n)));
    }
    // Con el PICkit 3 y LVP activado, su pata 6 va a PGM; si no, queda sin conectar.
    let wired_pgm = pins.pgm.filter(|_| pk3 && lvp);
    tags.extend(wired_pgm.map(|n| (Signal::Nc, n)));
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
        p.add(egui::Shape::line(pts, Stroke::new(2.5_f32, color_of(*s, pk3))));
    }
    let label = |n: u32, text: String, color: Color32| {
        let (c, left) = pin_pos(n);
        let x = if left { c.x - 10.0 - tag.x / 2.0 } else { c.x + 10.0 + tag.x / 2.0 };
        let r = Rect::from_center_size(pos2(x, c.y), tag);
        p.rect_filled(r, 3.0, color);
        p.text(r.center(), Align2::CENTER_CENTER, text, FontId::monospace((tag.y - 4.0).clamp(9.0, 13.0)), Color32::WHITE);
    };
    for (s, n) in &tags {
        label(*n, format!("{n} {}", name_of(*s, pk3)), color_of(*s, pk3));
    }
    if let Some(n) = pins.pgm.filter(|_| wired_pgm.is_none()) {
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
        let text = if pk3 {
            tf!("PGM (pata {n}): a GND con 10\u{a0}k si LVP está activo.", "PGM (pin {n}): to GND with 10\u{a0}k if LVP is on.", n = n)
        } else {
            pgm_text(n)
        };
        let note = p.layout(text, FontId::proportional(10.5), EDITED, 144.0);
        // Si taparía la etiqueta de otra pata, baja hasta debajo de la última de ese lado.
        let below: Vec<f32> =
            tags.iter().map(|(_, n)| pin_pos(*n)).filter(|(q, l)| *l == left && q.y > c.y).map(|(q, _)| q.y - tag.y / 2.0).collect();
        let first = below.iter().copied().fold(f32::MAX, f32::min);
        let last = below.iter().copied().fold(0.0, f32::max);
        let note_y = if c.y + 18.0 + note.size().y > first { last + tag.y + 4.0 } else { c.y + 18.0 };
        p.galley(pos2(note_x, note_y), note, EDITED);
    }
}

/// El PICkit 3 tumbado, con el conector a la derecha y la pata 1 arriba, junto a la flecha. Devuelve dónde termina
/// cada cable y dónde empiezan los rótulos.
fn draw_pickit(p: &egui::Painter, area: Rect, scale: f32, lvp: bool) -> (Vec<Pos2>, f32) {
    let height = 270.0 * scale.min(1.0);
    let center = area.top() + 6.0 + height / 2.0;
    let body = Rect::from_min_size(pos2(area.left() + 8.0, center - 46.0), Vec2::new(area.width() - 28.0, 100.0));
    let red = Color32::from_rgb(0xD3, 0x1F, 0x26);
    // Argolla del llavero y cuerpo.
    p.circle_stroke(pos2(body.left() - 1.0, body.center().y), 9.0, Stroke::new(4.0_f32, red));
    p.rect_filled(body, 14.0, red);
    let text = |pos: Pos2, align: Align2, s: &str, size: f32| {
        p.text(pos, align, s, FontId::proportional(size), Color32::WHITE);
    };
    text(pos2(body.left() + 14.0, body.top() + 22.0), Align2::LEFT_CENTER, "PICkit 3", 18.0);
    p.circle_stroke(pos2(body.left() + 24.0, body.bottom() - 28.0), 10.0, Stroke::new(3.0_f32, Color32::from_gray(30)));
    for (k, (name, led)) in
        [("POWER", (0x40, 0xE0, 0x60)), ("ACTIVE", (0x30, 0xA0, 0xFF)), ("STATUS", (0xFF, 0xD8, 0x30))].into_iter().enumerate()
    {
        let y = body.bottom() - 42.0 + 14.0 * k as f32;
        p.circle_filled(pos2(body.left() + 46.0, y), 3.0, Color32::from_rgb(led.0, led.1, led.2));
        text(pos2(body.left() + 53.0, y), Align2::LEFT_CENTER, name, 9.0);
    }
    let tip = pos2(body.right() - 5.0, center - 27.0);
    p.add(egui::Shape::convex_polygon(vec![tip, tip + Vec2::new(-11.0, -7.0), tip + Vec2::new(-11.0, 7.0)], Color32::WHITE, Stroke::NONE));
    let step = (height - 30.0) / 6.0;
    let rows: [f32; 6] = std::array::from_fn(|i| center - step * (2.5 - i as f32));
    let end = body.right() + 52.0;
    pk3_header(p, body.right(), center, &rows, end, lvp);
    (rows.iter().map(|&y| pos2(end, y)).collect(), end)
}

/// Aviso de PGM que acompaña al dibujo.
fn pgm_text(n: u32) -> String {
    tf!(
        "PGM (pata {n}) no está en el conector. Si LVP está activo, llévela a GND con 10\u{a0}k.",
        "PGM (pin {n}) is not on the header. If LVP is on, tie it to GND with 10\u{a0}k.",
        n = n
    )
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
        let pk3 = self.s.pk3() && !self.s.simulate;
        let lvp = chip.lvp_enabled(&self.image.fuses);
        let width = (screen.width() - 30.0).clamp(760.0, 1100.0);
        let body_h = (screen.height() - 190.0).clamp(320.0, 520.0);
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("icsp_modal")).show(ctx, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tf!("Conexión ICSP — {}", "ICSP wiring — {}", chip.name)).size(19.0).strong().color(NAVY));
                let (text, color) = match &support {
                    Support::Yes(p) if p.known => (t!("✔ Admite ICSP", "✔ Supports ICSP"), OKGREEN),
                    Support::Yes(_) => {
                        (t!("⚠ Chip propio: pines supuestos por su encapsulado", "⚠ Custom chip: pins assumed from its package"), EDITED)
                    }
                    Support::NoPins(_) => (t!("⚠ Admite ICSP, sin pines en la app", "⚠ Supports ICSP, no pins in the app"), EDITED),
                    Support::No(_) => (t!("✖ No admite ICSP", "✖ No ICSP support"), BAD),
                };
                ui.label(RichText::new(text).strong().color(color));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new(egui_phosphor::regular::X).size(16.0)).frame(false)).clicked() {
                        close = true;
                    }
                });
            });
            ui.label(
                RichText::new(t!(
                    "ICSP (programación serie en circuito): graba el PIC sin sacarlo de su placa, con 5 cables.",
                    "ICSP (in-circuit serial programming): programs the PIC on its own board, with 5 wires."
                ))
                .size(12.5)
                .color(GRAY),
            );
            ui.separator();
            match &support {
                Support::Yes(pins) => {
                    ui.horizontal_top(|ui| {
                        let text_w = if width < 1000.0 { 290.0 } else { 370.0 };
                        super::theme::keep(&ui.painter().clone(), || {
                            draw_wiring(ui, &chip, pins, Vec2::new(width - text_w - 16.0, body_h), pk3, lvp)
                        });
                        ui.vertical(|ui| {
                            ui.set_width(text_w);
                            egui::ScrollArea::vertical().id_salt("icsp_text").max_height(body_h).show(ui, |ui| {
                                connection_table(ui, pins, pk3, lvp);
                                if pk3 {
                                    notes_pk3(ui, pins, lvp);
                                } else {
                                    notes(ui, pins, line);
                                }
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
                // El modo ICSP y la medida de VPP son de la placa K150.
                if pk3 {
                    if ui.button(t!("Cerrar", "Close")).clicked() {
                        close = true;
                    }
                    return;
                }
                ui.checkbox(
                    &mut self.icsp_mode,
                    t!("Modo ICSP (muestra el conector en vez del zócalo)", "ICSP mode (shows the header instead of the socket)"),
                )
                .on_hover_text(t!(
                    "Solo cambia el dibujo y los avisos: la app envía a la placa las mismas órdenes en ambos modos",
                    "Only the drawing and warnings change: the app sends the board the same commands in both modes"
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t!("Cerrar", "Close")).clicked() {
                        close = true;
                    }
                    if ui
                        .button(t!("Voltajes y tiempos...", "Voltages and timing..."))
                        .on_hover_text(t!("Para medir VPP antes de conectar el PIC", "To measure VPP before connecting the PIC"))
                        .clicked()
                    {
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

fn connection_table(ui: &mut egui::Ui, pins: &Pins, pk3: bool, lvp: bool) {
    egui::Grid::new("icsp_table").striped(true).num_columns(3).spacing([10.0, 4.0]).show(ui, |ui| {
        for t in [if pk3 { "PICkit 3" } else { "K150" }, t!("Pata del PIC", "PIC pin"), t!("Qué es", "What it is")] {
            ui.label(RichText::new(t).color(GRAY));
        }
        ui.end_row();
        for (i, s) in CONNECTOR.iter().enumerate() {
            ui.label(RichText::new(format!("{} {}", i + 1, name_of(*s, pk3))).monospace().strong().color(color_of(*s, pk3)));
            let mut v = pins.of(*s);
            if pk3 && lvp && *s == Signal::Nc {
                v.extend(pins.pgm);
            }
            ui.label(RichText::new(if v.is_empty() { "—".to_string() } else { join(&v) }).monospace().strong());
            let meaning = match s {
                Signal::Vpp if pk3 => t!("MCLR y voltaje de programación", "MCLR and programming voltage"),
                Signal::Vdd if pk3 => t!("alimentación", "power"),
                Signal::Nc if pk3 && lvp && pins.pgm.is_some() => t!("PGM: LVP activado", "PGM: LVP is on"),
                Signal::Nc if pk3 => s.meaning(),
                _ => s.meaning(),
            };
            ui.label(RichText::new(meaning).size(12.5));
            ui.end_row();
        }
    });
    ui.add_space(4.0);
}

fn notes_pk3(ui: &mut egui::Ui, pins: &Pins, lvp: bool) {
    let para = |ui: &mut egui::Ui, text: &str, color: Color32| {
        ui.label(RichText::new(text).size(12.5).color(color));
        ui.add_space(3.0);
    };
    if !pins.known {
        para(
            ui,
            t!("⚠ Confirme cada pata en la hoja de datos antes de conectar.", "⚠ Confirm every pin in the datasheet before connecting."),
            BAD,
        );
    }
    ui.label(RichText::new(t!("Antes de conectar", "Before connecting")).strong());
    for text in [
        t!("1. La flecha del PICkit 3 marca la pata 1.", "1. The arrow on the PICkit 3 marks pin 1."),
        t!("2. Si el PIC tiene varias patas VDD o GND, conéctelas todas.", "2. If the PIC has several VDD or GND pins, connect them all."),
        t!(
            "3. El VDD y el VPP salen de los datos del chip. Si el circuito tiene su propia fuente, desmarque en el menú Programador que el PICkit 3 lo alimente.",
            "3. VDD and VPP come from the chip data. If the circuit has its own supply, untick in the Programmer menu that the PICkit 3 powers it."
        ),
        t!(
            "4. En MCLR, 10 k a VDD y nada de condensadores: el VPP no debe llegar al resto del circuito.",
            "4. On MCLR use 10 k to VDD and no capacitors: VPP must not reach the rest of the circuit."
        ),
        t!(
            "5. Nada que cargue PGD y PGC (LED, condensadores, otros chips). Cables cortos.",
            "5. Nothing loading PGD and PGC (LEDs, capacitors, other chips). Short wires."
        ),
    ] {
        para(ui, text, DARK);
    }
    para(
        ui,
        &match pins.pgm {
            Some(n) if lvp => tf!(
                "6. La configuración cargada tiene LVP activado: la pata 6 del PICkit 3 va a PGM (pata {n}). PicBrnCraft programa en alto voltaje y no usa ese cable.",
                "6. The loaded configuration has LVP on: PICkit 3 pin 6 goes to PGM (pin {n}). PicBrnCraft programs with high voltage and does not use that wire.",
                n = n
            ),
            _ if lvp => t!(
                "6. La configuración cargada tiene LVP activado; este chip no tiene pata PGM, así que la pata 6 no se conecta.",
                "6. The loaded configuration has LVP on; this chip has no PGM pin, so pin 6 is not connected."
            )
            .to_string(),
            _ => t!(
                "6. La configuración cargada tiene LVP desactivado: la pata 6 no se conecta.",
                "6. The loaded configuration has LVP off: pin 6 is not connected."
            )
            .to_string(),
        },
        DARK,
    );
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
        para(
            ui,
            t!(
                "⚠ Este chip no está en la tabla de la app. Confirme cada pata en su hoja de datos antes de conectar.",
                "⚠ This chip is not in the app's table. Confirm every pin in its datasheet before connecting."
            ),
            BAD,
        );
    }
    if let Some(l) = line {
        para(
            ui,
            &tf!(
                "⚠ Sin confirmar en su placa: para este chip el programa enciende {l}, y el conector tiene un solo VPP. \
                 Antes de la primera vez, sin PIC ni circuito conectado, use «Voltajes y tiempos» y mida entre VPP y GND \
                 del conector: deben salir unos 13 V. Si no salen, no grabe por ICSP.",
                "⚠ Not confirmed on your board: for this chip the program turns on {l}, and the header has a single VPP. \
                 Before the first time, with no PIC or circuit connected, use “Voltages and timing” and measure between VPP and GND \
                 on the header: you should read about 13 V. If you do not, do not program over ICSP.",
                l = l
            ),
            BAD,
        );
    }
    ui.label(RichText::new(t!("Antes de conectar", "Before connecting")).strong());
    para(
        ui,
        t!("1. Deje vacío el zócalo: comparte señales con el conector.", "1. Leave the socket empty: it shares signals with the header."),
        DARK,
    );
    para(
        ui,
        t!(
            "2. Conecte primero GND. Si el PIC tiene varias patas VDD o GND, conéctelas todas.",
            "2. Connect GND first. If the PIC has several VDD or GND pins, connect them all."
        ),
        DARK,
    );
    para(
        ui,
        t!(
            "3. Alimente el circuito solo desde el K150 (5 V), sin otra fuente a la vez. No lo use con circuitos de 3,3 V.",
            "3. Power the circuit only from the K150 (5 V), with no other supply at the same time. Do not use it with 3.3 V circuits."
        ),
        DARK,
    );
    para(
        ui,
        t!(
            "4. En MCLR, 10 k a VDD con un diodo: los 13 V no deben llegar al resto del circuito. Quite condensadores de esa pata.",
            "4. On MCLR use 10 k to VDD with a diode: the 13 V must not reach the rest of the circuit. Remove capacitors from that pin."
        ),
        DARK,
    );
    para(
        ui,
        t!(
            "5. Nada que cargue PGD y PGC (LED, condensadores, otros chips). Cables cortos, menos de 20 cm.",
            "5. Nothing loading PGD and PGC (LEDs, capacitors, other chips). Short wires, under 20 cm."
        ),
        DARK,
    );
    if let Some(n) = pins.pgm {
        para(ui, &format!("6. {}", pgm_text(n)), DARK);
    }
    para(
        ui,
        t!("El orden del conector se leyó en la foto de su placa. Las patas del PIC son las de su hoja de datos y no se han probado en la placa: compárelas antes de aplicar voltaje.", "The header order was read from a photo of the board. The PIC pins come from its datasheet and have not been tested on the board: check them before applying voltage."),
        GRAY,
    );
}
