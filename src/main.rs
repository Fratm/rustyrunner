//! Rusty Runner: a Lode Runner-style platform puzzle game.
#![allow(clippy::needless_range_loop, clippy::large_enum_variant)]

mod draw;
mod editor;
mod game;
mod level;
mod scores;
mod sfx;

use draw::{banner, rgb, View, PLAY_H, VH, VW};
use editor::{Editor, EditorAction};
use game::{Game, Input, Outcome};
use level::{Level, Tile};
use macroquad::prelude::*;
use scores::{Entry, Leaderboard};
use sfx::{Sfx, Sounds};
use std::path::PathBuf;

const START_LIVES: u32 = 5;

struct Session {
    levels: Vec<Level>,
    index: usize,
    game: Game,
    score: u32,
    lives: u32,
    test: bool,
    /// "Classic" or "My Levels", recorded on the leaderboard.
    set: &'static str,
    paused: bool,
    confirm_quit: bool,
    banner: f32,
    was_revealed: bool,
}

impl Session {
    fn new(levels: Vec<Level>, index: usize, test: bool, set: &'static str) -> Self {
        let game = Game::new(&levels[index]);
        let was_revealed = game.revealed;
        Session {
            levels,
            index,
            game,
            score: 0,
            lives: START_LIVES,
            test,
            set,
            paused: false,
            confirm_quit: false,
            banner: 0.0,
            was_revealed,
        }
    }
    fn restart(&mut self) {
        self.game = Game::new(&self.levels[self.index]);
        self.was_revealed = self.game.revealed;
        self.banner = 0.0;
    }
    fn level_reached(&self) -> usize {
        self.index.min(self.levels.len() - 1) + 1
    }
}

/// Arcade-style three-letter initials entry.
struct Initials {
    letters: [u8; 3],
    pos: usize,
}

const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

impl Initials {
    fn new(prev: &str) -> Self {
        let p = scores::clean_initials(prev);
        let b = p.as_bytes();
        Initials { letters: [b[0], b[1], b[2]], pos: 0 }
    }

    fn text(&self) -> String {
        self.letters.iter().map(|&b| b as char).collect()
    }

    fn cycle(&mut self, d: i32) {
        let i = CHARSET.iter().position(|&x| x == self.letters[self.pos]).unwrap_or(0) as i32;
        self.letters[self.pos] = CHARSET[(i + d).rem_euclid(CHARSET.len() as i32) as usize];
    }

    /// Returns the finished initials when Enter is pressed.
    fn update(&mut self) -> Option<String> {
        while let Some(c) = get_char_pressed() {
            if c.is_ascii_alphanumeric() {
                self.letters[self.pos] = c.to_ascii_uppercase() as u8;
                if self.pos < 2 {
                    self.pos += 1;
                }
            }
        }
        if is_key_pressed(KeyCode::Up) {
            self.cycle(1);
        }
        if is_key_pressed(KeyCode::Down) {
            self.cycle(-1);
        }
        if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::Backspace) {
            self.pos = self.pos.saturating_sub(1);
        }
        if is_key_pressed(KeyCode::Right) && self.pos < 2 {
            self.pos += 1;
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            return Some(self.text());
        }
        None
    }

    fn draw(&self, v: &View, y: f32, time: f32) {
        let size = 64.0;
        let w = 70.0;
        let x0 = VW / 2.0 - w * 1.5;
        for i in 0..3 {
            let x = x0 + i as f32 * w;
            let cur = i == self.pos;
            v.rect(x + 4.0, y - 58.0, w - 8.0, 74.0, if cur { rgb(70, 60, 20) } else { rgb(30, 30, 55) });
            let ch = (self.letters[i] as char).to_string();
            v.text_center(&ch, x + w / 2.0, y, size, if cur { YELLOW } else { WHITE });
            if cur {
                if (time * 3.0) as i32 % 2 == 0 {
                    v.rect(x + 12.0, y + 8.0, w - 24.0, 4.0, YELLOW);
                }
                v.text_center("^", x + w / 2.0, y - 64.0, 22.0, rgb(200, 200, 120));
                v.text_center("v", x + w / 2.0, y + 34.0, 22.0, rgb(200, 200, 120));
            }
        }
    }
}

enum Screen {
    Menu,
    Play(Session),
    Editor,
    Over { score: u32, won: bool, level: usize, set: &'static str, entry: Option<Initials> },
    Scores { highlight: Option<usize> },
}

const MENU_ITEMS: usize = 5;

fn game_over(s: &Session, won: bool, board: &Leaderboard, last: &str) -> Screen {
    let entry = if board.qualifies(s.score) { Some(Initials::new(last)) } else { None };
    Screen::Over { score: s.score, won, level: s.level_reached(), set: s.set, entry }
}

fn window_conf() -> Conf {
    Conf {
        window_title: "Rusty Runner".to_owned(),
        window_width: 1120,
        window_height: 720,
        window_resizable: true,
        ..Default::default()
    }
}

fn read_input() -> Input {
    let down = |keys: &[KeyCode]| keys.iter().any(|&k| is_key_down(k));
    let pressed = |keys: &[KeyCode]| keys.iter().any(|&k| is_key_pressed(k));
    Input {
        left: down(&[KeyCode::Left, KeyCode::A]),
        right: down(&[KeyCode::Right, KeyCode::D]),
        up: down(&[KeyCode::Up, KeyCode::W]),
        down: down(&[KeyCode::Down, KeyCode::S]),
        dig_left: pressed(&[KeyCode::Z, KeyCode::Q]),
        dig_right: pressed(&[KeyCode::X, KeyCode::E]),
    }
}

fn confirm_pressed() -> bool {
    is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) || is_key_pressed(KeyCode::Space)
}

fn draw_play(v: &View, s: &Session, time: f32, muted: bool) {
    draw::draw_game(v, &s.game, time);
    let g = &s.game;
    let idx = s.index.min(s.levels.len() - 1);

    v.rect(0.0, PLAY_H, VW, VH - PLAY_H, rgb(16, 16, 36));
    v.rect(0.0, PLAY_H, VW, 2.0, rgb(90, 90, 140));
    v.text(&format!("SCORE {:07}", s.score), 12.0, PLAY_H + 27.0, 24.0, rgb(255, 210, 60));
    if s.test {
        v.text("TEST PLAY", 220.0, PLAY_H + 27.0, 24.0, rgb(120, 255, 140));
    } else {
        v.text(&format!("MEN {}", s.lives), 220.0, PLAY_H + 27.0, 24.0, WHITE);
    }
    let gold = g.gold_left();
    v.text(
        &format!("GOLD {gold}"),
        330.0,
        PLAY_H + 27.0,
        24.0,
        if gold == 0 { rgb(120, 255, 140) } else { rgb(255, 210, 60) },
    );
    v.text(&format!("LEVEL {:02}  {}", idx + 1, s.levels[idx].name), 450.0, PLAY_H + 27.0, 24.0, rgb(130, 200, 255));
    v.text(
        "Arrows/WASD move   Z or Q dig left   X or E dig right   P pause   R restart (costs a man)   M sound   Esc menu",
        12.0,
        PLAY_H + 52.0,
        14.0,
        rgb(160, 160, 185),
    );
    if muted {
        v.text("SOUND OFF", VW - 90.0, PLAY_H + 52.0, 14.0, rgb(255, 140, 140));
    }

    if s.confirm_quit {
        banner(v, "End this game and record your score?   Y = yes   N = no", PLAY_H / 2.0, 26.0, WHITE);
    } else if s.paused {
        banner(v, "PAUSED  -  press P to continue", PLAY_H / 2.0, 34.0, WHITE);
    } else if !g.started {
        if (time * 2.0) as i32 % 2 == 0 {
            banner(v, "Press a direction key to start", PLAY_H / 2.0, 30.0, WHITE);
        }
    } else if g.winning.is_some() {
        banner(v, "LEVEL COMPLETE!", PLAY_H / 2.0, 44.0, rgb(255, 210, 60));
    } else if g.dying.is_some() {
        banner(v, "OUCH!", PLAY_H / 2.0, 44.0, rgb(255, 90, 90));
    } else if s.banner > 0.0 {
        banner(v, "All gold collected! Climb to the top!", 60.0, 26.0, rgb(120, 255, 140));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_menu(
    v: &View,
    sel: usize,
    start: usize,
    classic: &[Level],
    custom: usize,
    time: f32,
    msg: &str,
    muted: bool,
    best: Option<&Entry>,
) {
    draw::draw_level(v, &classic[start], time, false);
    v.rect(0.0, 0.0, VW, VH, Color::new(0.0, 0.0, 0.0, 0.8));

    v.text_center("RUSTY RUNNER", VW / 2.0 + 4.0, 114.0, 80.0, rgb(120, 60, 10));
    v.text_center("RUSTY RUNNER", VW / 2.0, 110.0, 80.0, rgb(255, 205, 50));
    v.text_center("dig, dodge and grab the gold", VW / 2.0, 146.0, 24.0, rgb(200, 200, 220));
    if let Some(b) = best {
        v.text_center(&format!("HIGH SCORE  {:07}  {}", b.score, b.initials), VW / 2.0, 182.0, 22.0, rgb(255, 150, 60));
    }

    let items = [
        format!("Play Classic Levels    <  {:02}: {}  >", start + 1, classic[start].name),
        format!("Play My Levels ({custom})"),
        "High Scores".to_string(),
        "Level Editor".to_string(),
        "Quit".to_string(),
    ];
    for (i, it) in items.iter().enumerate() {
        let y = 236.0 + i as f32 * 46.0;
        if i == sel {
            let w = v.text_width(it, 32.0) + 50.0;
            v.rect(VW / 2.0 - w / 2.0, y - 31.0, w, 42.0, Color::new(1.0, 0.8, 0.2, 0.15));
            v.text_center(it, VW / 2.0, y, 32.0, YELLOW);
        } else {
            v.text_center(it, VW / 2.0, y, 32.0, rgb(210, 210, 230));
        }
    }

    let help = [
        "Collect every piece of gold, then climb the escape ladder to the top of the screen.",
        "Arrows / WASD: move and climb      Z or Q: dig left      X or E: dig right",
        "Dig holes to trap guards. Holes refill after a few seconds - don't be inside!",
        "Up/Down: choose    Left/Right: pick starting level    Enter: go    M: sound on/off    Esc: quit",
    ];
    for (i, h) in help.iter().enumerate() {
        v.text_center(h, VW / 2.0, 476.0 + i as f32 * 24.0, 18.0, rgb(170, 170, 200));
    }
    if !msg.is_empty() {
        banner(v, msg, 182.0, 20.0, rgb(255, 140, 140));
    }
    if muted {
        v.text("SOUND OFF", VW - 110.0, 24.0, 18.0, rgb(255, 140, 140));
    }
}

fn draw_scores(v: &View, board: &Leaderboard, highlight: Option<usize>, time: f32, msg: &str) {
    v.rect(0.0, 0.0, VW, VH, rgb(10, 10, 24));
    v.text_center("HIGH SCORES", VW / 2.0 + 3.0, 83.0, 60.0, rgb(120, 60, 10));
    v.text_center("HIGH SCORES", VW / 2.0, 80.0, 60.0, rgb(255, 205, 50));

    let cols = [150.0, 240.0, 340.0, 520.0, 620.0];
    let head = ["RANK", "NAME", "SCORE", "LEVEL", "SET"];
    for (x, h) in cols.iter().zip(head) {
        v.text(h, *x, 135.0, 20.0, rgb(130, 200, 255));
    }
    v.text("DATE", 760.0 - 30.0, 135.0, 20.0, rgb(130, 200, 255));
    v.rect(140.0, 145.0, VW - 280.0, 2.0, rgb(90, 90, 140));

    for i in 0..scores::MAX_ENTRIES {
        let y = 180.0 + i as f32 * 32.0;
        let hl = highlight == Some(i);
        let c = if hl {
            if (time * 4.0) as i32 % 2 == 0 {
                YELLOW
            } else {
                rgb(255, 150, 60)
            }
        } else if i == 0 {
            rgb(255, 215, 90)
        } else {
            rgb(220, 220, 235)
        };
        if hl {
            v.rect(140.0, y - 24.0, VW - 280.0, 32.0, Color::new(1.0, 0.8, 0.2, 0.15));
        }
        v.text(&format!("{:>2}.", i + 1), cols[0], y, 24.0, c);
        match board.entries.get(i) {
            Some(e) => {
                v.text(&e.initials, cols[1], y, 24.0, c);
                v.text(&format!("{:07}", e.score), cols[2], y, 24.0, c);
                v.text(&format!("{:>2}", e.level), cols[3] + 10.0, y, 24.0, c);
                v.text(&e.set, cols[4], y, 24.0, c);
                v.text(&e.date, 730.0, y, 20.0, c);
            }
            None => v.text("---", cols[1], y, 24.0, rgb(90, 90, 110)),
        }
    }

    v.text_center(&format!("Saved in {}", board.path.display()), VW / 2.0, VH - 62.0, 14.0, rgb(120, 120, 150));
    if !msg.is_empty() {
        v.text_center(msg, VW / 2.0, VH - 40.0, 16.0, rgb(255, 120, 120));
    }
    v.text_center("Press Enter to return to the menu", VW / 2.0, VH - 16.0, 20.0, rgb(170, 170, 200));
}

#[macroquad::main(window_conf)]
async fn main() {
    let path = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("my_levels.txt"));
    let classic = level::builtin_levels();
    let mut editor = Editor::new(path, classic.clone());
    let mut board = Leaderboard::load();
    let mut last_initials = board.best().map(|e| e.initials.clone()).unwrap_or_else(|| "AAA".into());
    let mut scores_msg = String::new();
    let mut screen = Screen::Menu;
    let mut sel = 0usize;
    let mut start = 0usize;
    let mut menu_msg = String::new();
    let mut time = 0.0f32;
    rand::srand(macroquad::miniquad::date::now() as u64);
    let mut sounds = Sounds::load().await;

    'main: loop {
        let dt = get_frame_time().min(1.0 / 20.0);
        time += dt;
        let v = View::compute();
        clear_background(BLACK);
        let mut next: Option<Screen> = None;

        // Typed characters only matter in text entry; drop them elsewhere so
        // keys pressed during play don't leak into the initials prompt.
        let typing = match &screen {
            Screen::Editor => editor.is_typing(),
            Screen::Over { entry: Some(_), .. } => true,
            _ => false,
        };
        if !matches!(screen, Screen::Editor | Screen::Over { entry: Some(_), .. }) {
            while get_char_pressed().is_some() {}
        }
        if is_key_pressed(KeyCode::M) && !typing {
            sounds.muted = !sounds.muted;
        }

        match &mut screen {
            Screen::Menu => {
                if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
                    sel = (sel + MENU_ITEMS - 1) % MENU_ITEMS;
                    menu_msg.clear();
                    sounds.play(Sfx::Menu);
                }
                if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
                    sel = (sel + 1) % MENU_ITEMS;
                    menu_msg.clear();
                    sounds.play(Sfx::Menu);
                }
                if sel == 0 {
                    let n = classic.len();
                    if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A) {
                        start = (start + n - 1) % n;
                        sounds.play(Sfx::Menu);
                    }
                    if is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D) {
                        start = (start + 1) % n;
                        sounds.play(Sfx::Menu);
                    }
                }
                if confirm_pressed() {
                    sounds.play(Sfx::Menu);
                    match sel {
                        0 => next = Some(Screen::Play(Session::new(classic.clone(), start, false, "Classic"))),
                        1 => {
                            let mine: Vec<Level> =
                                editor.levels.iter().filter(|l| l.count(Tile::Player) == 1).cloned().collect();
                            if mine.is_empty() {
                                menu_msg = "No playable levels yet - build some in the Level Editor!".into();
                            } else {
                                next = Some(Screen::Play(Session::new(mine, 0, false, "My Levels")));
                            }
                        }
                        2 => {
                            scores_msg.clear();
                            next = Some(Screen::Scores { highlight: None });
                        }
                        3 => next = Some(Screen::Editor),
                        _ => break 'main,
                    }
                }
                if is_key_pressed(KeyCode::Escape) {
                    break 'main;
                }
                let custom = editor.levels.iter().filter(|l| l.count(Tile::Player) == 1).count();
                draw_menu(&v, sel, start, &classic, custom, time, &menu_msg, sounds.muted, board.best());
            }

            Screen::Play(s) => {
                if s.confirm_quit {
                    if is_key_pressed(KeyCode::Y) || is_key_pressed(KeyCode::Enter) {
                        next = Some(game_over(s, false, &board, &last_initials));
                    } else if is_key_pressed(KeyCode::N) || is_key_pressed(KeyCode::Escape) {
                        s.confirm_quit = false;
                    }
                } else {
                    if is_key_pressed(KeyCode::Escape) {
                        if s.test {
                            next = Some(Screen::Editor);
                        } else if s.score == 0 {
                            next = Some(Screen::Menu);
                        } else {
                            s.confirm_quit = true;
                        }
                    }
                    if is_key_pressed(KeyCode::P) {
                        s.paused = !s.paused;
                    }
                    if is_key_pressed(KeyCode::R) && !s.paused {
                        s.game.started = true;
                        s.game.kill_player();
                    }
                }
                let input = read_input();
                if !s.paused && !s.confirm_quit && next.is_none() {
                    let out = s.game.update(dt, &input);
                    s.score += s.game.take_points();
                    for e in s.game.events.drain(..) {
                        sounds.play(e);
                    }
                    if s.game.revealed && !s.was_revealed {
                        s.was_revealed = true;
                        s.banner = 3.0;
                    }
                    s.banner = (s.banner - dt).max(0.0);
                    match out {
                        Outcome::Died => {
                            if s.test {
                                s.restart();
                            } else {
                                s.lives -= 1;
                                if s.lives == 0 {
                                    next = Some(game_over(s, false, &board, &last_initials));
                                } else {
                                    s.restart();
                                }
                            }
                        }
                        Outcome::Completed => {
                            if s.test {
                                editor.set_msg("Test run: level completed!");
                                next = Some(Screen::Editor);
                            } else {
                                s.index += 1;
                                s.lives += 1;
                                if s.index >= s.levels.len() {
                                    next = Some(game_over(s, true, &board, &last_initials));
                                } else {
                                    s.restart();
                                }
                            }
                        }
                        Outcome::Running => {}
                    }
                }
                draw_play(&v, s, time, sounds.muted);
            }

            Screen::Editor => {
                match editor.update(&v, dt) {
                    EditorAction::Exit => next = Some(Screen::Menu),
                    EditorAction::Test(l) => next = Some(Screen::Play(Session::new(vec![l], 0, true, "Test"))),
                    EditorAction::None => {}
                }
                editor.draw(&v, time);
            }

            Screen::Over { score, won, level, set, entry } => {
                v.rect(0.0, 0.0, VW, VH, rgb(10, 10, 24));
                if *won {
                    v.text_center("YOU CLEARED EVERY LEVEL!", VW / 2.0, 130.0, 54.0, rgb(255, 205, 50));
                } else {
                    v.text_center("GAME OVER", VW / 2.0, 130.0, 72.0, rgb(255, 90, 90));
                }
                v.text_center(&format!("Final score: {score}"), VW / 2.0, 190.0, 36.0, WHITE);

                if let Some(ent) = entry {
                    v.text_center("NEW HIGH SCORE!", VW / 2.0, 260.0, 40.0, rgb(255, 205, 50));
                    v.text_center("Enter your initials", VW / 2.0, 296.0, 24.0, rgb(200, 200, 220));
                    ent.draw(&v, 400.0, time);
                    v.text_center(
                        "Type letters, or use Up/Down to change and Left/Right to move.   Enter to save.",
                        VW / 2.0,
                        490.0,
                        18.0,
                        rgb(170, 170, 200),
                    );
                    v.text_center("Esc: skip", VW / 2.0, 516.0, 16.0, rgb(130, 130, 160));
                    if let Some(init) = ent.update() {
                        let rank = board.insert(Entry {
                            score: *score,
                            initials: init.clone(),
                            level: *level,
                            set: set.to_string(),
                            date: scores::today(),
                        });
                        last_initials = init;
                        scores_msg = match board.save() {
                            Ok(()) => String::new(),
                            Err(e) => format!("Couldn't save high scores: {e}"),
                        };
                        sounds.play(Sfx::Reveal);
                        next = Some(Screen::Scores { highlight: rank });
                    } else if is_key_pressed(KeyCode::Escape) {
                        next = Some(Screen::Scores { highlight: None });
                    }
                } else {
                    v.text_center("Press Enter to see the high scores", VW / 2.0, 300.0, 24.0, rgb(170, 170, 200));
                    if confirm_pressed() || is_key_pressed(KeyCode::Escape) {
                        scores_msg.clear();
                        next = Some(Screen::Scores { highlight: None });
                    }
                }
            }

            Screen::Scores { highlight } => {
                draw_scores(&v, &board, *highlight, time, &scores_msg);
                if confirm_pressed() || is_key_pressed(KeyCode::Escape) {
                    sounds.play(Sfx::Menu);
                    next = Some(Screen::Menu);
                }
            }
        }

        v.letterbox();
        if let Some(n) = next {
            screen = n;
        }
        next_frame().await;
    }
}
