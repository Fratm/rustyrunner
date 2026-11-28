//! The level editor.

use crate::draw::{self, rgb, View, PLAY_H, T, VH, VW};
use crate::level::{self, Level, Tile, H, W};
use macroquad::prelude::*;
use std::path::PathBuf;

pub enum EditorAction {
    None,
    Exit,
    Test(Level),
}

pub const PALETTE: [Tile; 10] = [
    Tile::Brick,
    Tile::Solid,
    Tile::Ladder,
    Tile::Rope,
    Tile::Gold,
    Tile::Hidden,
    Tile::Trap,
    Tile::Player,
    Tile::Guard,
    Tile::Empty,
];

const SLOT: f32 = 42.0;

pub struct Editor {
    pub levels: Vec<Level>,
    pub index: usize,
    pub path: PathBuf,
    tool: Tile,
    dirty: bool,
    msg: String,
    msg_t: f32,
    renaming: bool,
    classic: Vec<Level>,
    import_idx: usize,
    undo: Vec<(usize, Level)>,
    stroke: bool,
    problems: Vec<String>,
    confirm_delete: f32,
}

impl Editor {
    pub fn new(path: PathBuf, classic: Vec<Level>) -> Self {
        let (levels, msg) = match std::fs::read_to_string(&path) {
            Ok(text) => {
                let l = level::parse_levels(&text);
                if l.is_empty() {
                    (vec![Level::blank("Untitled 1")], format!("{} had no levels; started a new one", path.display()))
                } else {
                    let n = l.len();
                    (l, format!("Loaded {} level(s) from {}", n, path.display()))
                }
            }
            Err(_) => (vec![Level::blank("Untitled 1")], format!("Levels will be saved to {}", path.display())),
        };
        Editor {
            levels,
            index: 0,
            path,
            tool: Tile::Brick,
            dirty: false,
            msg,
            msg_t: 5.0,
            renaming: false,
            classic,
            import_idx: 0,
            undo: Vec::new(),
            stroke: false,
            problems: Vec::new(),
            confirm_delete: 0.0,
        }
    }

    /// True while the user is typing a level name (so hotkeys are off).
    pub fn is_typing(&self) -> bool {
        self.renaming
    }

    pub fn set_msg(&mut self, m: impl Into<String>) {
        self.msg = m.into();
        self.msg_t = 4.0;
    }

    pub fn save(&mut self) {
        match std::fs::write(&self.path, level::serialize_levels(&self.levels)) {
            Ok(_) => {
                self.dirty = false;
                let m = format!("Saved {} level(s) to {}", self.levels.len(), self.path.display());
                self.set_msg(m);
            }
            Err(e) => self.set_msg(format!("Save failed: {e}")),
        }
    }

    fn push_undo(&mut self) {
        self.undo.push((self.index, self.levels[self.index].clone()));
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
    }

    fn insert_level(&mut self, l: Level) {
        self.push_undo();
        self.levels.insert(self.index + 1, l);
        self.index += 1;
        self.dirty = true;
        self.problems.clear();
    }

    pub fn update(&mut self, v: &View, dt: f32) -> EditorAction {
        self.msg_t -= dt;
        self.confirm_delete = (self.confirm_delete - dt).max(0.0);

        if self.renaming {
            while let Some(c) = get_char_pressed() {
                if !c.is_control() && self.levels[self.index].name.chars().count() < 40 {
                    self.levels[self.index].name.push(c);
                    self.dirty = true;
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                self.levels[self.index].name.pop();
                self.dirty = true;
            }
            if is_key_pressed(KeyCode::Enter)
                || is_key_pressed(KeyCode::KpEnter)
                || is_key_pressed(KeyCode::Escape)
                || is_key_pressed(KeyCode::Tab)
            {
                self.renaming = false;
            }
            return EditorAction::None;
        }
        while get_char_pressed().is_some() {}

        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        let digits = [
            KeyCode::Key1,
            KeyCode::Key2,
            KeyCode::Key3,
            KeyCode::Key4,
            KeyCode::Key5,
            KeyCode::Key6,
            KeyCode::Key7,
            KeyCode::Key8,
            KeyCode::Key9,
            KeyCode::Key0,
        ];
        for (i, k) in digits.iter().enumerate() {
            if is_key_pressed(*k) {
                self.tool = PALETTE[i];
            }
        }
        if (is_key_pressed(KeyCode::LeftBracket) || is_key_pressed(KeyCode::PageUp)) && self.index > 0 {
            self.index -= 1;
            self.problems.clear();
        }
        if (is_key_pressed(KeyCode::RightBracket) || is_key_pressed(KeyCode::PageDown)) && self.index + 1 < self.levels.len() {
            self.index += 1;
            self.problems.clear();
        }
        if is_key_pressed(KeyCode::N) && !ctrl {
            let name = format!("Untitled {}", self.levels.len() + 1);
            self.insert_level(Level::blank(&name));
            self.set_msg("New level added");
        }
        if is_key_pressed(KeyCode::I) && !self.classic.is_empty() {
            let mut l = self.classic[self.import_idx % self.classic.len()].clone();
            self.import_idx += 1;
            l.name = format!("{} (copy)", l.name);
            let m = format!("Imported classic level: {}", l.name);
            self.insert_level(l);
            self.set_msg(m);
        }
        if is_key_pressed(KeyCode::Delete) {
            if self.confirm_delete > 0.0 {
                self.push_undo();
                if self.levels.len() > 1 {
                    self.levels.remove(self.index);
                    self.index = self.index.min(self.levels.len() - 1);
                } else {
                    self.levels[0] = Level::blank("Untitled 1");
                }
                self.undo.clear(); // indices shifted; keep undo simple and safe
                self.dirty = true;
                self.confirm_delete = 0.0;
                self.set_msg("Level deleted");
            } else {
                self.confirm_delete = 2.5;
                self.set_msg("Press Delete again to delete this level");
            }
        }
        if is_key_pressed(KeyCode::Tab) {
            self.renaming = true;
        }
        if is_key_pressed(KeyCode::Z) || (ctrl && is_key_pressed(KeyCode::Z)) {
            if let Some((idx, l)) = self.undo.pop() {
                if idx < self.levels.len() {
                    self.index = idx;
                    self.levels[idx] = l;
                    self.dirty = true;
                    self.set_msg("Undo");
                }
            } else {
                self.set_msg("Nothing to undo");
            }
        }
        if is_key_pressed(KeyCode::F2) || (ctrl && is_key_pressed(KeyCode::S)) {
            self.save();
        }
        if is_key_pressed(KeyCode::V) {
            self.problems = level::validate(&self.levels[self.index]);
            if self.problems.is_empty() {
                self.set_msg("Level check passed: all gold reachable, exit reachable.");
            }
        }
        if is_key_pressed(KeyCode::F5) || is_key_pressed(KeyCode::T) {
            let l = &self.levels[self.index];
            if l.count(Tile::Player) != 1 {
                self.set_msg("Place exactly one player start (tile 8) before testing.");
            } else {
                return EditorAction::Test(l.clone());
            }
        }
        if is_key_pressed(KeyCode::Escape) {
            if self.dirty {
                self.save();
            }
            return EditorAction::Exit;
        }

        // Mouse painting
        let (mx, my) = mouse_position();
        let (vx, vy) = v.to_virtual(mx, my);
        let lmb = is_mouse_button_down(MouseButton::Left);
        let rmb = is_mouse_button_down(MouseButton::Right);
        if !lmb && !rmb {
            self.stroke = false;
        }
        if (0.0..PLAY_H).contains(&vy) && (0.0..VW).contains(&vx) {
            let (cx, cy) = ((vx / T) as usize, (vy / T) as usize);
            if lmb || rmb {
                let t = if lmb { self.tool } else { Tile::Empty };
                if self.levels[self.index].tiles[cy][cx] != t {
                    if !self.stroke {
                        self.push_undo();
                        self.stroke = true;
                    }
                    let l = &mut self.levels[self.index];
                    if t == Tile::Player {
                        for row in l.tiles.iter_mut() {
                            for c in row.iter_mut() {
                                if *c == Tile::Player {
                                    *c = Tile::Empty;
                                }
                            }
                        }
                    }
                    l.tiles[cy][cx] = t;
                    self.dirty = true;
                    self.problems.clear();
                }
            }
        } else if is_mouse_button_pressed(MouseButton::Left) {
            for (i, &t) in PALETTE.iter().enumerate() {
                let x = 8.0 + i as f32 * SLOT;
                if (x..x + 36.0).contains(&vx) && (PLAY_H + 6.0..PLAY_H + 42.0).contains(&vy) {
                    self.tool = t;
                }
            }
        }
        EditorAction::None
    }

    pub fn draw(&self, v: &View, time: f32) {
        let l = &self.levels[self.index];
        draw::draw_level(v, l, time, true);

        let grid = Color::new(1.0, 1.0, 1.0, 0.06);
        for x in 0..=W {
            v.line(x as f32 * T, 0.0, x as f32 * T, PLAY_H, 1.0, grid);
        }
        for y in 0..=H {
            v.line(0.0, y as f32 * T, VW, y as f32 * T, 1.0, grid);
        }

        let (mx, my) = mouse_position();
        let (vx, vy) = v.to_virtual(mx, my);
        if (0.0..PLAY_H).contains(&vy) && (0.0..VW).contains(&vx) {
            let (cx, cy) = ((vx / T).floor() * T, (vy / T).floor() * T);
            v.rect_lines(cx, cy, T, T, 2.0, Color::new(1.0, 1.0, 0.3, 0.8));
        }

        // Bottom panel
        v.rect(0.0, PLAY_H, VW, VH - PLAY_H, rgb(20, 20, 40));
        v.rect(0.0, PLAY_H, VW, 2.0, rgb(90, 90, 140));
        let labels = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
        for (i, &t) in PALETTE.iter().enumerate() {
            let x = 8.0 + i as f32 * SLOT;
            let y = PLAY_H + 6.0;
            let sel = t == self.tool;
            v.rect(x, y, 36.0, 36.0, if sel { rgb(80, 80, 30) } else { rgb(34, 34, 60) });
            draw::tile_icon(v, t, x + 2.0, y + 2.0, time, true);
            if sel {
                v.rect_lines(x, y, 36.0, 36.0, 2.0, YELLOW);
            }
            v.text(labels[i], x + 27.0, y + 35.0, 13.0, rgb(200, 200, 220));
        }

        let tx = 8.0 + 10.0 * SLOT + 8.0;
        let star = if self.dirty { " *" } else { "" };
        let name = if self.renaming {
            let cursor = if (time * 3.0) as i32 % 2 == 0 { "_" } else { " " };
            format!("{}{}", l.name, cursor)
        } else {
            l.name.clone()
        };
        v.text(
            &format!("Level {}/{}: {}{}", self.index + 1, self.levels.len(), name, star),
            tx,
            PLAY_H + 22.0,
            20.0,
            if self.renaming { YELLOW } else { WHITE },
        );
        let info = if self.renaming {
            "Type a name, Enter when done".to_string()
        } else if self.msg_t > 0.0 {
            self.msg.clone()
        } else {
            format!("Tool: {}", self.tool.name())
        };
        v.text(&info, tx, PLAY_H + 42.0, 15.0, rgb(150, 220, 255));
        v.text(
            "LMB paint  RMB erase  1-0 tile  [ ] prev/next  N new  Del delete  I import classic  Tab rename  Z undo  V check  F5 test  F2 save  Esc menu",
            8.0,
            VH - 6.0,
            12.5,
            rgb(170, 170, 190),
        );

        if !self.problems.is_empty() {
            let h = 30.0 + self.problems.len() as f32 * 20.0;
            v.rect(10.0, 10.0, 620.0, h, Color::new(0.1, 0.0, 0.0, 0.85));
            v.rect_lines(10.0, 10.0, 620.0, h, 2.0, rgb(255, 90, 90));
            v.text("Level check found problems:", 20.0, 30.0, 18.0, rgb(255, 140, 140));
            for (i, p) in self.problems.iter().enumerate() {
                v.text(p, 20.0, 50.0 + i as f32 * 20.0, 16.0, WHITE);
            }
        }
    }
}
