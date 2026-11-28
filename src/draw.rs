//! All rendering. Everything is drawn with simple shapes (no image assets)
//! into a fixed virtual canvas that is scaled to fit the window.

use crate::game::{Game, Pose};
use crate::level::{Level, Tile, H, W};
use macroquad::prelude::*;

pub const T: f32 = 32.0;
pub const VW: f32 = W as f32 * T;
pub const PLAY_H: f32 = H as f32 * T;
pub const VH: f32 = PLAY_H + 64.0;

pub fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba(r, g, b, 255)
}

pub fn player_color() -> Color {
    rgb(240, 240, 255)
}
pub fn guard_color() -> Color {
    rgb(235, 70, 70)
}

/// Maps the virtual canvas (VW x VH) onto the window, letterboxed.
pub struct View {
    pub s: f32,
    pub ox: f32,
    pub oy: f32,
}

impl View {
    pub fn compute() -> Self {
        let (sw, sh) = (screen_width(), screen_height());
        let s = (sw / VW).min(sh / VH);
        View { s, ox: ((sw - VW * s) / 2.0).floor(), oy: ((sh - VH * s) / 2.0).floor() }
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        draw_rectangle(self.ox + x * self.s, self.oy + y * self.s, w * self.s, h * self.s, c);
    }
    pub fn rect_lines(&self, x: f32, y: f32, w: f32, h: f32, th: f32, c: Color) {
        draw_rectangle_lines(self.ox + x * self.s, self.oy + y * self.s, w * self.s, h * self.s, th * self.s, c);
    }
    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, th: f32, c: Color) {
        draw_line(
            self.ox + x1 * self.s,
            self.oy + y1 * self.s,
            self.ox + x2 * self.s,
            self.oy + y2 * self.s,
            th * self.s,
            c,
        );
    }
    pub fn circle(&self, x: f32, y: f32, r: f32, c: Color) {
        draw_circle(self.ox + x * self.s, self.oy + y * self.s, r * self.s, c);
    }
    pub fn text(&self, t: &str, x: f32, y: f32, size: f32, c: Color) {
        draw_text(t, self.ox + x * self.s, self.oy + y * self.s, size * self.s, c);
    }
    pub fn text_width(&self, t: &str, size: f32) -> f32 {
        measure_text(t, None, (size * self.s).max(1.0) as u16, 1.0).width / self.s
    }
    pub fn text_center(&self, t: &str, cx: f32, y: f32, size: f32, c: Color) {
        let w = self.text_width(t, size);
        self.text(t, cx - w / 2.0, y, size, c);
    }
    pub fn to_virtual(&self, sx: f32, sy: f32) -> (f32, f32) {
        ((sx - self.ox) / self.s, (sy - self.oy) / self.s)
    }
    /// Black bars outside the canvas, so nothing bleeds past the edges.
    pub fn letterbox(&self) {
        let (sw, sh) = (screen_width(), screen_height());
        let c = BLACK;
        draw_rectangle(0.0, 0.0, self.ox, sh, c);
        draw_rectangle(self.ox + VW * self.s, 0.0, sw, sh, c);
        draw_rectangle(0.0, 0.0, sw, self.oy, c);
        draw_rectangle(0.0, self.oy + VH * self.s, sw, sh, c);
    }
}

// ------------------------------------------------------------------ tiles

/// Brick, with only the bottom `frac` of it present (for dig/fill animation).
pub fn brick(v: &View, px: f32, py: f32, frac: f32) {
    if frac <= 0.0 {
        return;
    }
    let top = py + T * (1.0 - frac);
    v.rect(px, top, T, py + T - top, rgb(92, 38, 20));
    let bricks = [(1.0, 0.0, 14.0), (17.0, 0.0, 14.0), (1.0, 16.0, 6.0), (9.0, 16.0, 14.0), (25.0, 16.0, 6.0)];
    for (bx, by, bw) in bricks {
        let y0 = (py + by + 1.0).max(top);
        let y1 = py + by + 15.0;
        if y1 > y0 {
            v.rect(px + bx, y0, bw, y1 - y0, rgb(186, 80, 40));
            if py + by + 1.0 >= top {
                v.rect(px + bx, py + by + 1.0, bw, 2.0, rgb(222, 122, 72));
            }
        }
    }
}

fn solid(v: &View, px: f32, py: f32) {
    v.rect(px, py, T, T, rgb(60, 60, 72));
    v.rect(px + 2.0, py + 2.0, T - 4.0, T - 4.0, rgb(140, 140, 156));
    v.rect(px + 5.0, py + 5.0, T - 8.0, T - 8.0, rgb(96, 96, 110));
    v.rect(px + 5.0, py + 5.0, T - 10.0, T - 10.0, rgb(116, 116, 132));
}

fn ladder(v: &View, px: f32, py: f32, c: Color) {
    v.rect(px + 5.0, py, 3.0, T, c);
    v.rect(px + T - 8.0, py, 3.0, T, c);
    for i in 0..4 {
        v.rect(px + 5.0, py + 3.0 + i as f32 * 8.0, T - 10.0, 2.5, c);
    }
}

fn rope(v: &View, px: f32, py: f32) {
    v.rect(px, py + 4.0, T, 2.5, rgb(214, 180, 120));
    v.rect(px + 15.0, py + 3.5, 2.0, 3.5, rgb(170, 140, 90));
}

fn gold(v: &View, px: f32, py: f32, time: f32) {
    v.rect(px + 7.0, py + 22.0, 18.0, 9.0, rgb(160, 110, 0));
    v.rect(px + 8.0, py + 23.0, 16.0, 7.0, rgb(255, 200, 40));
    v.rect(px + 11.0, py + 16.0, 10.0, 7.0, rgb(160, 110, 0));
    v.rect(px + 12.0, py + 17.0, 8.0, 6.0, rgb(255, 222, 90));
    // a little glint that travels across
    let g = ((time * 1.3 + px * 0.01).fract() * 40.0) - 10.0;
    if (0.0..14.0).contains(&g) {
        v.rect(px + 9.0 + g, py + 24.0, 2.0, 2.0, rgb(255, 255, 220));
    }
}

fn trap_marks(v: &View, px: f32, py: f32) {
    let c = Color::new(0.0, 0.0, 0.0, 0.6);
    v.line(px + 7.0, py + 7.0, px + 25.0, py + 25.0, 2.5, c);
    v.line(px + 25.0, py + 7.0, px + 7.0, py + 25.0, 2.5, c);
}

/// A stick figure runner.
#[allow(clippy::too_many_arguments)]
pub fn actor(v: &View, px: f32, py: f32, body: Color, pose: Pose, phase: f32, facing: i32, carrying: bool) {
    let cx = px + 16.0;
    let s = (phase * std::f32::consts::PI).sin();
    let f = facing as f32;
    let th = 3.0;
    let (neck, hip, foot) = (py + 12.0, py + 21.0, py + 31.0);
    let shoulder = py + 14.0;
    v.line(cx, neck, cx, hip, th, body);
    v.circle(cx, py + 7.0, 5.0, body);
    v.circle(cx + f * 2.2, py + 6.0, 1.3, rgb(20, 20, 30));
    let (l1, l2, a1, a2) = match pose {
        Pose::Run => ((cx + s * 7.0, foot), (cx - s * 7.0, foot), (cx - s * 7.0, py + 20.0), (cx + s * 7.0, py + 20.0)),
        Pose::Stand => ((cx - 4.0, foot), (cx + 4.0, foot), (cx - 6.0, py + 21.0), (cx + 6.0, py + 21.0)),
        Pose::Climb => (
            (cx - 5.0, foot - s.max(0.0) * 5.0),
            (cx + 5.0, foot - (-s).max(0.0) * 5.0),
            (cx - 7.0, py + 4.0 + s * 3.0),
            (cx + 7.0, py + 4.0 - s * 3.0),
        ),
        Pose::Rope => ((cx - 3.0 + s * 3.0, foot), (cx + 3.0 + s * 3.0, foot), (cx - 5.0, py + 5.0), (cx + 5.0, py + 5.0)),
        Pose::Fall => ((cx - 7.0, foot - 1.0), (cx + 7.0, foot - 1.0), (cx - 9.0, py + 2.0), (cx + 9.0, py + 2.0)),
        Pose::Dig => ((cx - 4.0, foot), (cx + 4.0, foot), (cx + f * 11.0, py + 25.0), (cx + f * 12.0, py + 21.0)),
    };
    v.line(cx, hip, l1.0, l1.1, th, body);
    v.line(cx, hip, l2.0, l2.1, th, body);
    v.line(cx, shoulder, a1.0, a1.1, th, body);
    v.line(cx, shoulder, a2.0, a2.1, th, body);
    if pose == Pose::Dig {
        // shovel blade
        v.rect(cx + f * 12.0 - 2.5, py + 24.0, 5.0, 6.0, rgb(200, 200, 210));
    }
    if carrying {
        v.rect(cx - 4.0, py - 2.0, 8.0, 4.0, rgb(255, 205, 40));
    }
}

/// Draw one tile as it appears in the editor / previews.
pub fn tile_icon(v: &View, t: Tile, px: f32, py: f32, time: f32, editor: bool) {
    match t {
        Tile::Brick => brick(v, px, py, 1.0),
        Tile::Trap => {
            brick(v, px, py, 1.0);
            if editor {
                trap_marks(v, px, py);
            }
        }
        Tile::Solid => solid(v, px, py),
        Tile::Ladder => ladder(v, px, py, rgb(225, 205, 150)),
        Tile::Rope => rope(v, px, py),
        Tile::Gold => gold(v, px, py, time),
        Tile::Hidden => {
            if editor {
                ladder(v, px, py, Color::new(0.35, 1.0, 0.5, 0.55));
            }
        }
        Tile::Player => actor(v, px, py, player_color(), Pose::Stand, 0.0, 1, false),
        Tile::Guard => actor(v, px, py, guard_color(), Pose::Stand, 0.0, -1, false),
        Tile::Empty => {
            if editor {
                v.rect_lines(px + 5.0, py + 5.0, T - 10.0, T - 10.0, 2.0, rgb(120, 120, 140));
                v.line(px + 7.0, py + 25.0, px + 25.0, py + 7.0, 2.0, rgb(200, 60, 60));
            }
        }
    }
}

pub fn background(v: &View) {
    v.rect(0.0, 0.0, VW, PLAY_H, rgb(10, 10, 24));
}

/// Static level view (editor, menu preview).
pub fn draw_level(v: &View, l: &Level, time: f32, editor: bool) {
    background(v);
    for y in 0..H {
        for x in 0..W {
            let t = l.tiles[y][x];
            if t != Tile::Empty {
                tile_icon(v, t, x as f32 * T, y as f32 * T, time, editor);
            }
        }
    }
}

/// Live game view.
pub fn draw_game(v: &View, g: &Game, time: f32) {
    background(v);
    for y in 0..H {
        for x in 0..W {
            let (px, py) = (x as f32 * T, y as f32 * T);
            match g.tiles[y][x] {
                Tile::Brick => {
                    let frac = g.hole(x as i32, y as i32).map(|h| h.fill()).unwrap_or(1.0);
                    brick(v, px, py, frac);
                }
                Tile::Trap => brick(v, px, py, 1.0),
                Tile::Hidden => {
                    if g.revealed {
                        let p = (time * 6.0).sin() * 0.5 + 0.5;
                        ladder(v, px, py, Color::new(0.45 + 0.4 * p, 1.0, 0.5 + 0.3 * p, 1.0));
                    }
                }
                Tile::Empty | Tile::Player | Tile::Guard => {}
                t => tile_icon(v, t, px, py, time, false),
            }
        }
    }
    for gd in &g.guards {
        if gd.dead > 0.0 {
            continue;
        }
        let (x, y) = gd.m.pos();
        let pose = if gd.trapped > 0.0 { Pose::Stand } else { g.pose(&gd.m) };
        let shake = if gd.trapped > 0.0 && gd.trapped < 0.7 { (time * 45.0).sin() * 1.5 } else { 0.0 };
        actor(v, x * T + shake, y * T, guard_color(), pose, gd.m.anim, gd.m.facing, gd.gold);
    }
    let visible = g.dying.is_none_or(|t| (t * 12.0) as i32 % 2 == 0);
    if visible {
        let (x, y) = g.player.pos();
        let pose = if g.digging > 0.0 { Pose::Dig } else { g.pose(&g.player) };
        actor(v, x * T, y * T, player_color(), pose, g.player.anim, g.player.facing, false);
    }
}

/// A centered banner with a translucent backing box.
pub fn banner(v: &View, text: &str, y: f32, size: f32, c: Color) {
    let w = v.text_width(text, size) + 40.0;
    v.rect(VW / 2.0 - w / 2.0, y - size, w, size * 1.4, Color::new(0.0, 0.0, 0.0, 0.75));
    v.text_center(text, VW / 2.0, y, size, c);
}
