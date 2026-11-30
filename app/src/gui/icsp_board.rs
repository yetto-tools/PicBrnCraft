//! Dibujos de la placa K150 para la ventana «Conexión ICSP», hechos a partir de las fotos de
//! la persona usuaria (vista desde arriba, zócalo arriba, USB a la izquierda):
//! * `draw_corner`: el extremo derecho, con el conector (`attachments/picture-10.jpeg`).
//! * `draw_overview`: la placa entera en pequeño, con esa zona marcada (`picture-7.jpeg`).
//!
//! Las coordenadas son las de cada foto, para poder compararlas.

use super::icsp_view::wire_color;
use crate::icsp::CONNECTOR;
use egui::epaint::TextShape;
use egui::{pos2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

const PCB: Color32 = Color32::from_rgb(0x1E, 0x7A, 0x3A);
const ZIF: Color32 = Color32::from_rgb(0x00, 0x80, 0x80);
const SLOT: Color32 = Color32::from_rgb(0x00, 0x34, 0x34);
const SLOT_EDGE: Color32 = Color32::from_rgb(0x70, 0xC8, 0xC8);
const METAL: Color32 = Color32::from_rgb(0xD8, 0xDC, 0xE0);
const WHITE: Color32 = Color32::from_rgb(0xF4, 0xF2, 0xEC);
const CHIP: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x20);

/// Medidas del recorte de la placa en la foto.
const CORNER_W: f32 = 135.0;
const CORNER_TOP: f32 = 12.0;
pub(super) const CORNER_H: f32 = 343.0;
/// Contactos del conector: columna, primero de arriba (-NC) y último (VPP).
const PIN_X: f32 = 107.0;
const PIN_FIRST: f32 = 83.0;
const PIN_STEP: f32 = 18.0;

pub(super) fn corner_size(scale: f32) -> Vec2 {
    Vec2::new(CORNER_W, CORNER_H) * scale
}

/// Centro de cada contacto, en el orden de `CONNECTOR` (1 = VPP, el de abajo).
pub(super) fn contacts(origin: Pos2, s: f32) -> [Pos2; 6] {
    std::array::from_fn(|i| origin + Vec2::new(PIN_X, PIN_FIRST - CORNER_TOP + PIN_STEP * (5 - i) as f32) * s)
}

/// Texto girado que se lee de abajo arriba, como «PIC K150» en la placa.
fn vertical_text(p: &Painter, center: Pos2, text: &str, font: FontId, color: Color32) {
    let g = p.layout_no_wrap(text.to_string(), font, color);
    let size = g.size();
    let pos = center + Vec2::new(-size.y / 2.0, size.x / 2.0);
    p.add(TextShape::new(pos, g, color).with_angle(-std::f32::consts::FRAC_PI_2));
}

fn standoff(p: &Painter, c: Pos2, r: f32) {
    p.circle_filled(c, r, Color32::from_rgb(0xC8, 0xE0, 0xD0));
    p.circle_filled(c, r * 0.72, Color32::from_rgb(0x9A, 0xA4, 0xA0));
    p.circle_filled(c - Vec2::splat(r * 0.1), r * 0.5, WHITE);
}

/// Extremo derecho de la placa, con el corte de la izquierda en zigzag.
pub(super) fn draw_corner(p: &Painter, origin: Pos2, s: f32, background: Color32) {
    let at = |x: f32, y: f32| origin + Vec2::new(x, y - CORNER_TOP) * s;
    let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    let board = Rect::from_min_size(origin, corner_size(s));
    p.rect_filled(board, 7.0 * s, PCB);
    // Lo que sigue hacia la izquierda de la placa queda cortado en el borde.
    let p = &p.with_clip_rect(board.intersect(p.clip_rect()));

    // Zócalo: cuerpo, dos filas de ranuras y el tornillo.
    p.rect_filled(r(-10.0, 14.0, 80.0, 184.0), 5.0 * s, ZIF);
    p.rect_filled(r(-10.0, 27.0, 41.0, 92.0), 1.0, Color32::from_rgb(0x00, 0x5C, 0x5C));
    p.rect_filled(r(-10.0, 112.0, 41.0, 177.0), 1.0, Color32::from_rgb(0x00, 0x5C, 0x5C));
    for x in [-5.0, 8.0, 21.0, 33.0] {
        for (y0, y1) in [(31.0, 88.0), (116.0, 173.0)] {
            let slot = r(x - 4.0, y0, x + 4.0, y1);
            p.rect_filled(slot, 1.0, SLOT);
            p.rect_stroke(slot, 1.0, Stroke::new(1.0_f32, SLOT_EDGE), StrokeKind::Inside);
        }
    }
    let screw = at(65.0, 102.0);
    p.circle_filled(screw, 9.0 * s, METAL);
    p.circle_stroke(screw, 9.0 * s, Stroke::new(1.0_f32, Color32::from_gray(90)));
    for d in [Vec2::new(5.0, 0.0), Vec2::new(0.0, 5.0)] {
        p.line_segment([screw - d * s, screw + d * s], Stroke::new(1.5_f32 * s, Color32::from_gray(90)));
    }

    // Separadores de las esquinas.
    standoff(p, at(103.0, 39.0), 19.0 * s);
    standoff(p, at(98.0, 336.0), 19.0 * s);

    // Dos integrados que siguen hacia la izquierda.
    for (y0, y1) in [(202.0, 264.0), (291.0, 350.0)] {
        for x in [4.0, 19.0] {
            p.rect_filled(r(x - 3.0, y0 - 6.0, x + 3.0, y1 + 6.0), 0.0, METAL);
        }
        p.rect_filled(r(-10.0, y0, 28.0, y1), 2.0 * s, CHIP);
    }

    // Dos columnas de resistencias y los tres transistores.
    for x in [50.0, 70.0] {
        for i in 0..9 {
            let y = 203.0 + 17.0 * i as f32;
            p.rect_stroke(
                r(x - 9.5, y - 6.5, x + 9.5, y + 6.5),
                0.0,
                Stroke::new(1.0_f32, Color32::from_rgb(0xC8, 0xE8, 0xD0)),
                StrokeKind::Inside,
            );
            p.rect_filled(r(x - 7.5, y - 4.5, x + 7.5, y + 4.5), 0.0, METAL);
            p.rect_filled(r(x - 4.5, y - 4.5, x + 4.5, y + 4.5), 0.0, CHIP);
        }
    }
    for y in [212.0, 250.0, 288.0] {
        p.rect_filled(r(84.0, y - 8.0, 90.0, y - 4.0), 0.0, METAL);
        p.rect_filled(r(84.0, y + 4.0, 90.0, y + 8.0), 0.0, METAL);
        p.rect_filled(r(98.0, y - 2.0, 104.0, y + 2.0), 0.0, METAL);
        p.rect_filled(r(89.0, y - 10.0, 99.0, y + 10.0), 0.0, CHIP);
    }
    vertical_text(p, at(118.0, 252.0), "PIC K150", FontId::proportional(19.0 * s), Color32::WHITE);

    // Conector blanco: pared del lado del zócalo, cuerpo y borde de fuera.
    let body = r(84.0, 66.0, 131.0, 190.0);
    p.rect_filled(body, 2.0 * s, WHITE);
    p.rect_stroke(body, 2.0 * s, Stroke::new(1.0_f32, Color32::from_gray(120)), StrokeKind::Inside);
    p.rect_filled(r(90.0, 71.0, 124.0, 185.0), 1.0, Color32::from_rgb(0xDC, 0xDA, 0xD2));
    p.line_segment([at(124.0, 67.0), at(124.0, 189.0)], Stroke::new(1.0_f32, Color32::from_gray(150)));

    // Corte de la izquierda: la placa sigue hacia ese lado.
    let teeth = 16;
    let step = board.height() / teeth as f32;
    for i in 0..teeth {
        let y = board.top() + step * i as f32;
        p.add(Shape::convex_polygon(
            vec![pos2(board.left() - 1.0, y), pos2(board.left() + 6.0 * s, y + step / 2.0), pos2(board.left() - 1.0, y + step)],
            background,
            Stroke::NONE,
        ));
    }
}

/// Contactos numerados, encima de los cables.
pub(super) fn draw_contacts(p: &Painter, origin: Pos2, s: f32) {
    for (i, c) in contacts(origin, s).into_iter().enumerate() {
        let d = (15.0 * s).min(18.0);
        let rect = Rect::from_center_size(c, Vec2::splat(d));
        p.rect_filled(rect, if i == 0 { 1.0 } else { d / 2.0 }, wire_color(CONNECTOR[i]));
        p.text(c, Align2::CENTER_CENTER, (i + 1).to_string(), FontId::monospace((d * 0.65).max(8.0)), Color32::WHITE);
    }
}

/// Proporción alto/ancho de la miniatura.
pub(super) const OVERVIEW_RATIO: f32 = 730.0 / 1200.0;

/// Placa entera en pequeño, con la zona del dibujo grande en un recuadro rojo.
pub(super) fn draw_overview(p: &Painter, rect: Rect) {
    let k = rect.width() / 1200.0;
    let at = |x: f32, y: f32| pos2(rect.left() + (x - 55.0) * k, rect.top() + (y - 205.0) * k);
    let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    p.rect_filled(r(95.0, 205.0, 1215.0, 935.0), 40.0 * k, PCB);
    for (x, y) in [(140.0, 265.0), (1165.0, 250.0), (155.0, 885.0), (1185.0, 880.0)] {
        standoff(p, at(x, y), 42.0 * k);
    }
    // Zócalo, ranuras y palanca.
    p.rect_filled(r(180.0, 225.0, 1140.0, 565.0), 12.0 * k, ZIF);
    for i in 0..20 {
        let x = 325.0 + 38.5 * i as f32;
        for (y0, y1) in [(265.0, 365.0), (430.0, 530.0)] {
            p.rect_filled(r(x - 10.0, y0, x + 10.0, y1), 0.0, SLOT);
        }
    }
    p.line_segment([at(205.0, 555.0), at(265.0, 555.0)], Stroke::new(26.0 * k, METAL));
    p.circle_filled(at(205.0, 555.0), 42.0 * k, METAL);
    // LED, USB, condensadores, cristales e integrados.
    p.circle_filled(at(145.0, 370.0), 28.0 * k, Color32::from_rgb(0xE8, 0xB0, 0x20));
    p.circle_filled(at(145.0, 600.0), 28.0 * k, Color32::from_rgb(0xE0, 0x30, 0x20));
    p.rect_filled(r(58.0, 645.0, 335.0, 828.0), 8.0 * k, METAL);
    p.rect_stroke(r(58.0, 645.0, 335.0, 828.0), 8.0 * k, Stroke::new(1.0_f32, Color32::from_gray(110)), StrokeKind::Inside);
    p.text(at(196.0, 736.0), Align2::CENTER_CENTER, "USB", FontId::proportional((95.0 * k).max(8.0)), CHIP);
    for x in [258.0, 360.0] {
        p.circle_filled(at(x, 875.0), 46.0 * k, CHIP);
        p.circle_filled(at(x, 875.0), 34.0 * k, METAL);
    }
    for (x0, y0, x1, y1) in
        [(428.0, 590.0, 558.0, 705.0), (790.0, 585.0, 1048.0, 715.0), (570.0, 785.0, 708.0, 905.0), (722.0, 785.0, 1050.0, 905.0)]
    {
        p.rect_filled(r(x0, y0, x1, y1), 6.0 * k, CHIP);
    }
    for x in [600.0, 742.0] {
        p.rect_filled(r(x - 28.0, 572.0, x + 28.0, 722.0), 26.0 * k, METAL);
    }
    // Conector ICSP y rótulo de la placa.
    p.rect_filled(r(1148.0, 290.0, 1248.0, 550.0), 0.0, WHITE);
    vertical_text(p, at(1205.0, 675.0), "PIC K150", FontId::proportional((48.0 * k).max(5.0)), Color32::WHITE);
    // Zona que se ve en grande.
    p.rect_stroke(r(1000.0, 198.0, 1262.0, 942.0), 2.0, Stroke::new(2.0_f32, Color32::from_rgb(0xE0, 0x10, 0x10)), StrokeKind::Middle);
}
