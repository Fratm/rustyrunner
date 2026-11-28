//! Game simulation: movement, digging, holes, guards and their AI.

use crate::level::{Level, Tile, H, W};
use crate::sfx::Sfx;
use macroquad::rand::gen_range;
use std::collections::VecDeque;

pub const PLAYER_SPEED: f32 = 4.5; // cells per second
pub const GUARD_SPEED: f32 = 2.4;
pub const FALL_SPEED: f32 = 7.5;
pub const DIG_TIME: f32 = 0.3;
pub const HOLE_OPEN_TIME: f32 = 5.0;
pub const HOLE_FILL_TIME: f32 = 0.6;
pub const TRAP_TIME: f32 = 2.6;
pub const RESPAWN_TIME: f32 = 1.5;
const DIG_BUFFER: f32 = 0.25;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

impl Dir {
    pub fn delta(self) -> (i32, i32) {
        match self {
            Dir::Left => (-1, 0),
            Dir::Right => (1, 0),
            Dir::Up => (0, -1),
            Dir::Down => (0, 1),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pose {
    Stand,
    Run,
    Climb,
    Rope,
    Fall,
    Dig,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HolePhase {
    Digging,
    Open,
    Filling,
}

#[derive(Clone, Copy, Debug)]
pub struct Hole {
    pub x: i32,
    pub y: i32,
    pub phase: HolePhase,
    pub t: f32,
}

impl Hole {
    /// How much of the brick is present, 0..1 (used for drawing).
    pub fn fill(&self) -> f32 {
        match self.phase {
            HolePhase::Digging => 1.0 - (self.t / DIG_TIME).min(1.0),
            HolePhase::Open => 0.0,
            HolePhase::Filling => (self.t / HOLE_FILL_TIME).min(1.0),
        }
    }
}

/// Something that moves cell to cell: the player or a guard.
#[derive(Clone, Copy, Default, Debug)]
pub struct Mover {
    pub x: i32,
    pub y: i32,
    pub dx: i32,
    pub dy: i32,
    pub prog: f32,
    pub falling: bool,
    pub facing: i32,
    pub anim: f32,
}

impl Mover {
    fn new(x: i32, y: i32) -> Self {
        Mover { x, y, facing: 1, ..Default::default() }
    }
    pub fn moving(&self) -> bool {
        self.dx != 0 || self.dy != 0
    }
    pub fn pos(&self) -> (f32, f32) {
        (self.x as f32 + self.dx as f32 * self.prog, self.y as f32 + self.dy as f32 * self.prog)
    }
    /// The cell this mover mostly occupies.
    pub fn cell(&self) -> (i32, i32) {
        if self.prog > 0.5 {
            (self.x + self.dx, self.y + self.dy)
        } else {
            (self.x, self.y)
        }
    }
    fn start(&mut self, d: Dir, falling: bool) {
        let (dx, dy) = d.delta();
        self.dx = dx;
        self.dy = dy;
        self.prog = 0.0;
        self.falling = falling;
        if dx != 0 {
            self.facing = dx;
        }
    }
    /// Advance; returns leftover time if the destination cell was reached.
    fn advance(&mut self, speed: f32, dt: f32) -> Option<f32> {
        self.prog += speed * dt;
        self.anim += speed * dt;
        if self.prog >= 1.0 {
            let left = (self.prog - 1.0) / speed;
            self.x += self.dx;
            self.y += self.dy;
            self.dx = 0;
            self.dy = 0;
            self.prog = 0.0;
            Some(left)
        } else {
            None
        }
    }
}

pub struct Guard {
    pub m: Mover,
    pub gold: bool,
    gold_timer: f32,
    /// Seconds left stuck in a hole (0 = free).
    pub trapped: f32,
    /// The hole this guard just climbed out of; treated as solid for it.
    escape_hole: Option<(i32, i32)>,
    /// Respawn countdown (0 = alive).
    pub dead: f32,
}

impl Guard {
    fn new(x: i32, y: i32) -> Self {
        Guard { m: Mover::new(x, y), gold: false, gold_timer: 0.0, trapped: 0.0, escape_hole: None, dead: 0.0 }
    }
    fn alive(&self) -> bool {
        self.dead <= 0.0
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub dig_left: bool,
    pub dig_right: bool,
}

impl Input {
    pub fn any(&self) -> bool {
        self.left || self.right || self.up || self.down || self.dig_left || self.dig_right
    }
}

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum Outcome {
    Running,
    Died,
    Completed,
}

pub struct Game {
    pub tiles: [[Tile; W]; H],
    pub holes: Vec<Hole>,
    pub player: Mover,
    /// Remaining time the player is busy digging.
    pub digging: f32,
    dig_request: Option<(i32, f32)>,
    pub guards: Vec<Guard>,
    pub revealed: bool,
    /// Guards wait until the player makes the first move.
    pub started: bool,
    pub dying: Option<f32>,
    pub winning: Option<f32>,
    points: u32,
    pub time: f32,
    /// Sound effects triggered since the last frame; drained by the caller.
    pub events: Vec<Sfx>,
}

fn inb(x: i32, y: i32) -> bool {
    x >= 0 && y >= 0 && x < W as i32 && y < H as i32
}

impl Game {
    pub fn new(level: &Level) -> Self {
        let mut tiles = level.tiles;
        let mut player = Mover::new(1, H as i32 - 2);
        let mut guards = Vec::new();
        for y in 0..H {
            for x in 0..W {
                match tiles[y][x] {
                    Tile::Player => {
                        player = Mover::new(x as i32, y as i32);
                        tiles[y][x] = Tile::Empty;
                    }
                    Tile::Guard => {
                        guards.push(Guard::new(x as i32, y as i32));
                        tiles[y][x] = Tile::Empty;
                    }
                    _ => {}
                }
            }
        }
        let mut g = Game {
            tiles,
            holes: Vec::new(),
            player,
            digging: 0.0,
            dig_request: None,
            guards,
            revealed: false,
            started: false,
            dying: None,
            winning: None,
            points: 0,
            time: 0.0,
            events: Vec::new(),
        };
        g.refresh_gold();
        g.events.clear(); // a level with no gold starts revealed; no fanfare
        g
    }

    // ---------------------------------------------------------------- queries

    pub fn tile(&self, x: i32, y: i32) -> Tile {
        if inb(x, y) {
            self.tiles[y as usize][x as usize]
        } else {
            Tile::Solid
        }
    }

    pub fn hole(&self, x: i32, y: i32) -> Option<&Hole> {
        self.holes.iter().find(|h| h.x == x && h.y == y)
    }

    /// A brick that has been dug out far enough to pass through.
    fn hole_passable(&self, x: i32, y: i32) -> bool {
        self.hole(x, y).is_some_and(|h| h.phase != HolePhase::Digging)
    }

    /// Can't move into this cell.
    fn blocks(&self, x: i32, y: i32) -> bool {
        if !inb(x, y) {
            return true;
        }
        match self.tile(x, y) {
            Tile::Brick => !self.hole_passable(x, y),
            Tile::Solid => true,
            _ => false,
        }
    }

    pub fn is_ladder(&self, x: i32, y: i32) -> bool {
        match self.tile(x, y) {
            Tile::Ladder => true,
            Tile::Hidden => self.revealed,
            _ => false,
        }
    }

    fn is_rope(&self, x: i32, y: i32) -> bool {
        self.tile(x, y) == Tile::Rope
    }

    fn guard_at(&self, x: i32, y: i32) -> bool {
        self.guards.iter().any(|g| g.alive() && g.m.x == x && g.m.y == y)
    }

    fn guard_heading_into(&self, x: i32, y: i32, except: Option<usize>) -> bool {
        self.guards.iter().enumerate().any(|(j, g)| {
            Some(j) != except
                && g.alive()
                && ((g.m.x, g.m.y) == (x, y) || (g.m.moving() && (g.m.x + g.m.dx, g.m.y + g.m.dy) == (x, y)))
        })
    }

    /// Can something stand on top of cell (x, y)?
    fn standable(&self, x: i32, y: i32, ignore_hole: Option<(i32, i32)>) -> bool {
        if y >= H as i32 || !inb(x, y) {
            return true;
        }
        let base = match self.tile(x, y) {
            Tile::Solid | Tile::Ladder => true,
            Tile::Brick => !self.hole_passable(x, y) || ignore_hole == Some((x, y)),
            Tile::Hidden => self.revealed,
            _ => false,
        };
        base || self.guard_at(x, y)
    }

    fn supported(&self, x: i32, y: i32, ignore_hole: Option<(i32, i32)>) -> bool {
        self.is_ladder(x, y) || self.is_rope(x, y) || self.standable(x, y + 1, ignore_hole)
    }

    /// Whether a move is legal; returns Some(falling) if so.
    fn can_move(&self, x: i32, y: i32, d: Dir, me: Option<usize>, ignore: Option<(i32, i32)>) -> Option<bool> {
        let (dx, dy) = d.delta();
        let (nx, ny) = (x + dx, y + dy);
        if self.blocks(nx, ny) {
            return None;
        }
        if me.is_some() && self.guard_heading_into(nx, ny, me) {
            return None;
        }
        match d {
            Dir::Up if !self.is_ladder(x, y) => return None,
            Dir::Down if !self.is_ladder(nx, ny) && self.standable(nx, ny, ignore) => return None,
            _ => {}
        }
        Some(d == Dir::Down && !self.is_ladder(nx, ny))
    }

    pub fn gold_left(&self) -> usize {
        let on_map = self.tiles.iter().flatten().filter(|&&t| t == Tile::Gold).count();
        on_map + self.guards.iter().filter(|g| g.gold).count()
    }

    pub fn take_points(&mut self) -> u32 {
        std::mem::take(&mut self.points)
    }

    pub fn kill_player(&mut self) {
        if self.dying.is_none() && self.winning.is_none() {
            self.dying = Some(1.6);
            self.events.push(Sfx::Death);
        }
    }

    pub fn pose(&self, m: &Mover) -> Pose {
        if m.falling {
            return Pose::Fall;
        }
        if m.dy != 0 {
            return Pose::Climb;
        }
        let (cx, cy) = m.cell();
        if self.is_rope(cx, cy) {
            return Pose::Rope;
        }
        if m.dx != 0 {
            return Pose::Run;
        }
        if self.is_ladder(m.x, m.y) && !self.standable(m.x, m.y + 1, None) {
            return Pose::Climb;
        }
        Pose::Stand
    }

    // ---------------------------------------------------------------- update

    pub fn update(&mut self, dt: f32, input: &Input) -> Outcome {
        self.time += dt;
        if let Some(t) = &mut self.dying {
            *t -= dt;
            return if *t <= 0.0 { Outcome::Died } else { Outcome::Running };
        }
        if let Some(t) = &mut self.winning {
            *t -= dt;
            return if *t <= 0.0 { Outcome::Completed } else { Outcome::Running };
        }
        if !self.started {
            if input.any() {
                self.started = true;
            } else {
                return Outcome::Running;
            }
        }
        if input.dig_left {
            self.dig_request = Some((-1, DIG_BUFFER));
        }
        if input.dig_right {
            self.dig_request = Some((1, DIG_BUFFER));
        }

        self.update_holes(dt);
        if self.dying.is_none() {
            self.update_player(dt, input);
        }
        if let Some((d, t)) = self.dig_request {
            let t = t - dt;
            self.dig_request = if t > 0.0 { Some((d, t)) } else { None };
        }
        if self.dying.is_none() {
            self.update_guards(dt);
        }
        self.collect_gold();
        self.check_collisions();

        if self.dying.is_none()
            && self.winning.is_none()
            && self.revealed
            && self.player.y == 0
            && !self.player.moving()
        {
            self.winning = Some(1.2);
            self.points += 1500;
            self.events.push(Sfx::Win);
        }
        Outcome::Running
    }

    fn refresh_gold(&mut self) {
        if !self.revealed && self.gold_left() == 0 {
            self.revealed = true;
            self.events.push(Sfx::Reveal);
        }
    }

    fn collect_gold(&mut self) {
        let (x, y) = self.player.cell();
        if self.tile(x, y) == Tile::Gold {
            self.tiles[y as usize][x as usize] = Tile::Empty;
            self.points += 250;
            self.events.push(Sfx::Gold);
        }
        self.refresh_gold();
    }

    fn try_dig(&mut self, dir: i32) -> bool {
        let (x, y) = (self.player.x, self.player.y);
        let (tx, ty) = (x + dir, y + 1);
        if !inb(tx, ty) || self.tile(tx, ty) != Tile::Brick || self.hole(tx, ty).is_some() {
            return false;
        }
        let above = self.tile(tx, y);
        let clear = above == Tile::Empty || (above == Tile::Hidden && !self.revealed);
        if !clear || self.guard_heading_into(tx, y, None) {
            return false;
        }
        self.holes.push(Hole { x: tx, y: ty, phase: HolePhase::Digging, t: 0.0 });
        self.digging = DIG_TIME;
        self.player.facing = dir;
        self.events.push(Sfx::Dig);
        true
    }

    fn update_player(&mut self, dt: f32, input: &Input) {
        if self.digging > 0.0 {
            self.digging -= dt;
            return;
        }
        let mut t = dt;
        for _ in 0..4 {
            if !self.player.moving() {
                let (x, y) = (self.player.x, self.player.y);
                if !self.supported(x, y, None) {
                    if self.blocks(x, y + 1) {
                        break;
                    }
                    self.player.start(Dir::Down, true);
                } else {
                    self.player.falling = false;
                    if let Some((d, _)) = self.dig_request {
                        if self.try_dig(d) {
                            self.dig_request = None;
                            return;
                        }
                    }
                    let wants = [
                        (input.up, Dir::Up),
                        (input.down, Dir::Down),
                        (input.left, Dir::Left),
                        (input.right, Dir::Right),
                    ];
                    let mut moved = false;
                    for (pressed, d) in wants {
                        if pressed {
                            if let Some(f) = self.can_move(x, y, d, None, None) {
                                self.player.start(d, f);
                                moved = true;
                                break;
                            }
                        }
                    }
                    if !moved {
                        if input.left {
                            self.player.facing = -1;
                        } else if input.right {
                            self.player.facing = 1;
                        }
                        break;
                    }
                }
            }
            let speed = if self.player.falling { FALL_SPEED } else { PLAYER_SPEED };
            match self.player.advance(speed, t) {
                Some(left) => t = left,
                None => break,
            }
        }
    }

    fn update_holes(&mut self, dt: f32) {
        let mut i = 0;
        while i < self.holes.len() {
            let mut h = self.holes[i];
            h.t += dt;
            let mut remove = false;
            let mut crush = false;
            match h.phase {
                HolePhase::Digging => {
                    if self.guard_heading_into(h.x, h.y - 1, None) {
                        // A guard stepped onto the spot: digging is interrupted.
                        remove = true;
                        self.digging = 0.0;
                    } else if h.t >= DIG_TIME {
                        h.phase = HolePhase::Open;
                        h.t = 0.0;
                    }
                }
                HolePhase::Open => {
                    if h.t >= HOLE_OPEN_TIME {
                        h.phase = HolePhase::Filling;
                        h.t = 0.0;
                    }
                }
                HolePhase::Filling => {
                    if h.t >= HOLE_FILL_TIME {
                        remove = true;
                        crush = true;
                    }
                }
            }
            if remove {
                self.holes.remove(i);
                if crush {
                    self.crush(h.x, h.y);
                }
            } else {
                self.holes[i] = h;
                i += 1;
            }
        }
    }

    /// A hole closed up at (x, y): anyone inside is done for.
    fn crush(&mut self, x: i32, y: i32) {
        if self.player.cell() == (x, y) {
            self.kill_player();
        }
        for g in &mut self.guards {
            if g.alive() && g.m.cell() == (x, y) {
                g.dead = RESPAWN_TIME;
                g.trapped = 0.0;
                g.escape_hole = None;
                self.points += 75;
                self.events.push(Sfx::Crushed);
            }
        }
    }

    fn respawn_guard(&mut self, i: usize) {
        let pc = self.player.cell();
        for y in 0..H as i32 {
            let cands: Vec<i32> = (0..W as i32)
                .filter(|&x| {
                    self.tile(x, y) == Tile::Empty
                        && self.hole(x, y).is_none()
                        && !self.guard_heading_into(x, y, Some(i))
                        && pc != (x, y)
                        && (pc.0 - x).abs() + (pc.1 - y).abs() > 3
                })
                .collect();
            if !cands.is_empty() {
                let k = (gen_range(0.0f32, cands.len() as f32) as usize).min(cands.len() - 1);
                let g = &mut self.guards[i];
                g.m = Mover::new(cands[k], y);
                g.trapped = 0.0;
                g.escape_hole = None;
                g.dead = 0.0;
                return;
            }
        }
        self.guards[i].dead = 0.5; // nowhere free right now; try again shortly
    }

    fn update_guards(&mut self, dt: f32) {
        for i in 0..self.guards.len() {
            if self.dying.is_some() {
                return;
            }
            if !self.guards[i].alive() {
                self.guards[i].dead -= dt;
                if self.guards[i].dead <= 0.0 {
                    self.respawn_guard(i);
                }
                continue;
            }
            if self.guards[i].gold {
                self.guards[i].gold_timer -= dt;
            }
            if self.guards[i].trapped > 0.0 {
                self.guards[i].trapped -= dt;
                if self.guards[i].trapped > 0.0 {
                    continue;
                }
                let (x, y) = (self.guards[i].m.x, self.guards[i].m.y);
                if !self.blocks(x, y - 1) && !self.guard_heading_into(x, y - 1, Some(i)) {
                    self.guards[i].escape_hole = Some((x, y));
                    self.guards[i].m.start(Dir::Up, false);
                } else {
                    self.guards[i].trapped = 0.25;
                    continue;
                }
            }
            let mut t = dt;
            for _ in 0..4 {
                if !self.guards[i].m.moving() {
                    let (x, y) = (self.guards[i].m.x, self.guards[i].m.y);
                    if let Some((hx, hy)) = self.guards[i].escape_hole {
                        if hx != x || !self.hole_passable(hx, hy) {
                            self.guards[i].escape_hole = None;
                        }
                    }
                    let ignore = self.guards[i].escape_hole;
                    if !self.supported(x, y, ignore) {
                        if self.blocks(x, y + 1) || self.guard_heading_into(x, y + 1, Some(i)) {
                            break;
                        }
                        self.guards[i].m.start(Dir::Down, true);
                    } else {
                        self.guards[i].m.falling = false;
                        let Some(d) = self.guard_decide(i) else { break };
                        match self.can_move(x, y, d, Some(i), ignore) {
                            Some(f) => self.guards[i].m.start(d, f),
                            None => break,
                        }
                    }
                }
                let speed = if self.guards[i].m.falling { FALL_SPEED * 0.85 } else { GUARD_SPEED };
                match self.guards[i].m.advance(speed, t) {
                    Some(left) => {
                        t = left;
                        self.guard_arrived(i);
                        if self.guards[i].trapped > 0.0 {
                            break;
                        }
                    }
                    None => break,
                }
            }
        }
    }

    fn guard_arrived(&mut self, i: usize) {
        let (x, y) = (self.guards[i].m.x, self.guards[i].m.y);
        let t = self.tile(x, y);
        if t == Tile::Brick && self.hole_passable(x, y) && self.guards[i].escape_hole != Some((x, y)) {
            // Fell into a hole.
            self.guards[i].trapped = TRAP_TIME;
            self.guards[i].m.falling = false;
            self.points += 75;
            self.events.push(Sfx::Trapped);
            if self.guards[i].gold && y > 0 && self.tile(x, y - 1) == Tile::Empty {
                self.tiles[(y - 1) as usize][x as usize] = Tile::Gold;
                self.guards[i].gold = false;
            }
            return;
        }
        if t == Tile::Gold && !self.guards[i].gold {
            if gen_range(0.0f32, 1.0) < 0.5 {
                self.tiles[y as usize][x as usize] = Tile::Empty;
                self.guards[i].gold = true;
                self.guards[i].gold_timer = gen_range(3.0f32, 9.0);
            }
        } else if self.guards[i].gold
            && self.guards[i].gold_timer <= 0.0
            && t == Tile::Empty
            && matches!(self.tile(x, y + 1), Tile::Brick | Tile::Solid)
            && !self.hole_passable(x, y + 1)
        {
            self.tiles[y as usize][x as usize] = Tile::Gold;
            self.guards[i].gold = false;
        }
    }

    /// Movement graph used for guard pathfinding. Dug holes are ignored
    /// (treated as brick), so guards happily walk into them.
    fn nav_neighbors(&self, x: i32, y: i32, out: &mut Vec<(i32, i32, Dir)>) {
        out.clear();
        let solid = |x: i32, y: i32| !inb(x, y) || matches!(self.tile(x, y), Tile::Brick | Tile::Solid);
        let stand = |x: i32, y: i32| {
            y >= H as i32
                || matches!(self.tile(x, y), Tile::Brick | Tile::Solid | Tile::Ladder)
                || (self.revealed && self.tile(x, y) == Tile::Hidden)
        };
        if !(self.is_ladder(x, y) || self.is_rope(x, y) || stand(x, y + 1)) {
            if !solid(x, y + 1) {
                out.push((x, y + 1, Dir::Down));
            }
            return;
        }
        if !solid(x - 1, y) {
            out.push((x - 1, y, Dir::Left));
        }
        if !solid(x + 1, y) {
            out.push((x + 1, y, Dir::Right));
        }
        if self.is_ladder(x, y) && !solid(x, y - 1) {
            out.push((x, y - 1, Dir::Up));
        }
        if !solid(x, y + 1) && (self.is_ladder(x, y + 1) || !stand(x, y + 1)) {
            out.push((x, y + 1, Dir::Down));
        }
    }

    /// Breadth-first search toward the player; if the player can't be
    /// reached, head for the reachable cell closest to them.
    fn guard_decide(&self, i: usize) -> Option<Dir> {
        let start = (self.guards[i].m.x, self.guards[i].m.y);
        let target = self.player.cell();
        if start == target {
            return None;
        }
        let metric = |x: i32, y: i32| (x - target.0).abs() + 3 * (y - target.1).abs();
        let mut first: [[Option<Dir>; W]; H] = [[None; W]; H];
        let mut seen = [[false; W]; H];
        let mut q = VecDeque::new();
        seen[start.1 as usize][start.0 as usize] = true;
        q.push_back(start);
        let mut best = (metric(start.0, start.1), start);
        let mut nb = Vec::with_capacity(4);
        while let Some((x, y)) = q.pop_front() {
            let m = metric(x, y);
            if m < best.0 {
                best = (m, (x, y));
                if m == 0 {
                    break;
                }
            }
            self.nav_neighbors(x, y, &mut nb);
            for &(nx, ny, d) in &nb {
                let (ux, uy) = (nx as usize, ny as usize);
                if !seen[uy][ux] {
                    seen[uy][ux] = true;
                    first[uy][ux] = if (x, y) == start { Some(d) } else { first[y as usize][x as usize] };
                    q.push_back((nx, ny));
                }
            }
        }
        if best.1 == start {
            None
        } else {
            first[best.1 .1 as usize][best.1 .0 as usize]
        }
    }

    fn check_collisions(&mut self) {
        if self.dying.is_some() || self.winning.is_some() {
            return;
        }
        let (px, py) = self.player.pos();
        for i in 0..self.guards.len() {
            let g = &self.guards[i];
            if !g.alive() {
                continue;
            }
            let (gx, gy) = g.m.pos();
            if (px - gx).abs() < 0.7 && (py - gy).abs() < 0.7 {
                self.kill_player();
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::builtin_levels;

    /// Run every level with random inputs for a while; nothing should panic.
    #[test]
    fn smoke_test_all_levels() {
        macroquad::rand::srand(42);
        for level in builtin_levels() {
            let mut g = Game::new(&level);
            let dt = 1.0 / 60.0;
            let mut input = Input::default();
            for frame in 0..60 * 40 {
                if frame % 20 == 0 {
                    let r = gen_range(0, 7);
                    input = Input {
                        left: r == 0,
                        right: r == 1,
                        up: r == 2,
                        down: r == 3,
                        dig_left: r == 4,
                        dig_right: r == 5,
                    };
                }
                match g.update(dt, &input) {
                    Outcome::Died | Outcome::Completed => g = Game::new(&level),
                    Outcome::Running => {}
                }
            }
        }
    }

    #[test]
    fn digging_traps_and_fills() {
        let mut l = Level::blank("t");
        // Player at (2,14) on solid floor; put a brick row at y=10 and stand on it.
        for x in 0..W {
            l.tiles[11][x] = Tile::Brick;
            l.tiles[12][x] = Tile::Brick;
        }
        l.tiles[14][2] = Tile::Empty;
        l.tiles[10][5] = Tile::Player;
        let mut g = Game::new(&l);
        let dig = Input { dig_right: true, ..Default::default() };
        g.update(0.016, &dig);
        assert_eq!(g.holes.len(), 1);
        assert_eq!(g.events, vec![Sfx::Dig]);
        assert_eq!((g.holes[0].x, g.holes[0].y), (6, 11));
        // Walk right into the hole and fall in.
        let right = Input { right: true, ..Default::default() };
        for _ in 0..40 {
            g.update(0.016, &right);
        }
        let idle = Input::default();
        for _ in 0..30 {
            g.update(0.016, &idle);
        }
        assert_eq!((g.player.x, g.player.y), (6, 11));
        // Stay put until the hole fills: the player gets crushed.
        let mut died = false;
        for _ in 0..600 {
            if g.events.contains(&Sfx::Death) {
                assert!(g.dying.is_some());
            }
            if g.update(0.016, &idle) == Outcome::Died {
                died = true;
                break;
            }
        }
        assert!(died);
    }
}
