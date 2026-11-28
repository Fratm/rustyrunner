//! Rusty Runner: a Lode Runner-style platform puzzle game.
#![allow(clippy::needless_range_loop, clippy::large_enum_variant)]

mod draw;
mod editor;
mod game;
mod level;
mod sfx;

use draw::{banner, rgb, View, PLAY_H, VH, VW};
use editor::{Editor, EditorAction};
use game::{Game, Input, Outcome};
use level::{Level, Tile};
use macroquad::prelude::*;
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
    paused: bool,
    banner: f32,
    was_revealed: bool,
}

impl Session {
    fn new(levels: Vec<Level>, index: usize, test: bool) -> Self {
        let game = Game::new(&levels[index]);
        let was_revealed = game.revealed;
        Session { levels, index, game, score: 0, lives: START_LIVES, test, paused: false, banner: 0.0, was_revealed }
    }
    fn restart(&mut self) {
        self.game = Game::new(&self.levels[self.index]);
        self.was_revealed = self.game.revealed;
        self.banner = 0.0;
    }
}

enum Screen {
    Menu,
    Play(Session),
    Editor,
    Over { score: u32, won: bool },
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

    if s.paused {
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
fn draw_menu(v: &View, sel: usize, start: usize, classic: &[Level], custom: usize, time: f32, msg: &str, muted: bool) {
    draw::draw_level(v, &classic[start], time, false);
    v.rect(0.0, 0.0, VW, VH, Color::new(0.0, 0.0, 0.0, 0.78));

    v.text_center("RUSTY RUNNER", VW / 2.0 + 4.0, 124.0, 80.0, rgb(120, 60, 10));
    v.text_center("RUSTY RUNNER", VW / 2.0, 120.0, 80.0, rgb(255, 205, 50));
    v.text_center("dig, dodge and grab the gold", VW / 2.0, 158.0, 24.0, rgb(200, 200, 220));

    let items = [
        format!("Play Classic Levels    <  {:02}: {}  >", start + 1, classic[start].name),
        format!("Play My Levels ({custom})"),
        "Level Editor".to_string(),
        "Quit".to_string(),
    ];
    for (i, it) in items.iter().enumerate() {
        let y = 240.0 + i as f32 * 50.0;
        if i == sel {
            let w = v.text_width(it, 32.0) + 50.0;
            v.rect(VW / 2.0 - w / 2.0, y - 32.0, w, 44.0, Color::new(1.0, 0.8, 0.2, 0.15));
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
        v.text_center(h, VW / 2.0, 470.0 + i as f32 * 24.0, 18.0, rgb(170, 170, 200));
    }
    if !msg.is_empty() {
        banner(v, msg, 205.0, 20.0, rgb(255, 140, 140));
    }
    if muted {
        v.text("SOUND OFF", VW - 110.0, 24.0, 18.0, rgb(255, 140, 140));
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let path = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("my_levels.txt"));
    let classic = level::builtin_levels();
    let mut editor = Editor::new(path, classic.clone());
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
        let typing = matches!(screen, Screen::Editor) && editor.is_typing();
        if is_key_pressed(KeyCode::M) && !typing {
            sounds.muted = !sounds.muted;
        }

        match &mut screen {
            Screen::Menu => {
                if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
                    sel = (sel + 3) % 4;
                    menu_msg.clear();
                    sounds.play(Sfx::Menu);
                }
                if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
                    sel = (sel + 1) % 4;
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
                        0 => next = Some(Screen::Play(Session::new(classic.clone(), start, false))),
                        1 => {
                            let mine: Vec<Level> =
                                editor.levels.iter().filter(|l| l.count(Tile::Player) == 1).cloned().collect();
                            if mine.is_empty() {
                                menu_msg = "No playable levels yet - build some in the Level Editor!".into();
                            } else {
                                next = Some(Screen::Play(Session::new(mine, 0, false)));
                            }
                        }
                        2 => next = Some(Screen::Editor),
                        _ => break 'main,
                    }
                }
                if is_key_pressed(KeyCode::Escape) {
                    break 'main;
                }
                let custom = editor.levels.iter().filter(|l| l.count(Tile::Player) == 1).count();
                draw_menu(&v, sel, start, &classic, custom, time, &menu_msg, sounds.muted);
            }

            Screen::Play(s) => {
                if is_key_pressed(KeyCode::Escape) {
                    next = Some(if s.test { Screen::Editor } else { Screen::Menu });
                }
                if is_key_pressed(KeyCode::P) {
                    s.paused = !s.paused;
                }
                if is_key_pressed(KeyCode::R) && !s.paused {
                    s.game.started = true;
                    s.game.kill_player();
                }
                let input = read_input();
                if !s.paused && next.is_none() {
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
                                    next = Some(Screen::Over { score: s.score, won: false });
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
                                    next = Some(Screen::Over { score: s.score, won: true });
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
                    EditorAction::Test(l) => next = Some(Screen::Play(Session::new(vec![l], 0, true))),
                    EditorAction::None => {}
                }
                editor.draw(&v, time);
            }

            Screen::Over { score, won } => {
                draw::background(&v);
                v.rect(0.0, 0.0, VW, VH, rgb(10, 10, 24));
                if *won {
                    v.text_center("YOU CLEARED EVERY LEVEL!", VW / 2.0, 220.0, 54.0, rgb(255, 205, 50));
                } else {
                    v.text_center("GAME OVER", VW / 2.0, 220.0, 72.0, rgb(255, 90, 90));
                }
                v.text_center(&format!("Final score: {score}"), VW / 2.0, 300.0, 36.0, WHITE);
                v.text_center("Press Enter to return to the menu", VW / 2.0, 380.0, 24.0, rgb(170, 170, 200));
                if confirm_pressed() || is_key_pressed(KeyCode::Escape) {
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
