//! Level data: tiles, the text file format, and a reachability checker.

use std::collections::VecDeque;

pub const W: usize = 28;
pub const H: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tile {
    Empty,
    Brick,
    Solid,
    Ladder,
    Rope,
    Gold,
    /// Escape ladder: invisible until all gold is collected.
    Hidden,
    /// Looks like brick, but you fall straight through it.
    Trap,
    Player,
    Guard,
}

impl Tile {
    pub fn to_char(self) -> char {
        match self {
            Tile::Empty => '.',
            Tile::Brick => '#',
            Tile::Solid => '@',
            Tile::Ladder => 'H',
            Tile::Rope => '-',
            Tile::Gold => '$',
            Tile::Hidden => 'S',
            Tile::Trap => 'X',
            Tile::Player => 'P',
            Tile::Guard => 'E',
        }
    }

    pub fn from_char(c: char) -> Tile {
        match c {
            '#' => Tile::Brick,
            '@' => Tile::Solid,
            'H' => Tile::Ladder,
            '-' => Tile::Rope,
            '$' => Tile::Gold,
            'S' => Tile::Hidden,
            'X' => Tile::Trap,
            'P' => Tile::Player,
            'E' => Tile::Guard,
            _ => Tile::Empty,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tile::Empty => "Eraser",
            Tile::Brick => "Brick (diggable)",
            Tile::Solid => "Solid stone",
            Tile::Ladder => "Ladder",
            Tile::Rope => "Rope / bar",
            Tile::Gold => "Gold",
            Tile::Hidden => "Escape ladder (appears when gold is gone)",
            Tile::Trap => "Trap brick (fall-through)",
            Tile::Player => "Player start",
            Tile::Guard => "Guard",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Level {
    pub name: String,
    pub tiles: [[Tile; W]; H],
}

impl Level {
    /// An empty level with a stone floor and a player start.
    pub fn blank(name: &str) -> Self {
        let mut tiles = [[Tile::Empty; W]; H];
        tiles[H - 1] = [Tile::Solid; W];
        tiles[H - 2][2] = Tile::Player;
        Level { name: name.to_string(), tiles }
    }

    /// Tile lookup; anything outside the map counts as solid.
    pub fn get(&self, x: i32, y: i32) -> Tile {
        if x < 0 || y < 0 || x >= W as i32 || y >= H as i32 {
            Tile::Solid
        } else {
            self.tiles[y as usize][x as usize]
        }
    }

    pub fn count(&self, t: Tile) -> usize {
        self.tiles.iter().flatten().filter(|&&c| c == t).count()
    }

    pub fn find(&self, t: Tile) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        for y in 0..H {
            for x in 0..W {
                if self.tiles[y][x] == t {
                    out.push((x as i32, y as i32));
                }
            }
        }
        out
    }
}

/// Parse a level file. Each level starts with a line `; Name` followed by
/// 16 rows. Lines before the first `;` are comments.
pub fn parse_levels(text: &str) -> Vec<Level> {
    let mut levels = Vec::new();
    let mut cur: Option<(Level, usize)> = None;
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(name) = line.strip_prefix(';') {
            if let Some((l, _)) = cur.take() {
                levels.push(l);
            }
            let l = Level { name: name.trim().to_string(), tiles: [[Tile::Empty; W]; H] };
            cur = Some((l, 0));
        } else if let Some((l, row)) = cur.as_mut() {
            if *row < H {
                for (x, c) in line.chars().take(W).enumerate() {
                    l.tiles[*row][x] = Tile::from_char(c);
                }
                *row += 1;
            }
        }
    }
    if let Some((l, _)) = cur {
        levels.push(l);
    }
    levels
}

pub fn serialize_levels(levels: &[Level]) -> String {
    let mut s = String::new();
    s.push_str("# Rusty Runner level file.\n");
    s.push_str("# Each level: a line starting with ';' and the level name, then 16 rows of 28 characters.\n");
    s.push_str("# Legend: . empty  # brick  @ solid  H ladder  - rope  $ gold\n");
    s.push_str("#         S hidden escape ladder  X trap brick  P player  E guard\n\n");
    for l in levels {
        s.push_str("; ");
        s.push_str(&l.name);
        s.push('\n');
        for row in &l.tiles {
            s.extend(row.iter().map(|t| t.to_char()));
            s.push('\n');
        }
        s.push('\n');
    }
    s
}

pub const CLASSIC: &str = include_str!("../levels/classic.txt");

pub fn builtin_levels() -> Vec<Level> {
    parse_levels(CLASSIC)
}

/// Cells the player can reach from the start position, using the game's
/// movement rules. With `dig`, digging down-left/right into brick counts.
/// This ignores guards and hole timing, so it's a sanity check, not a solver.
pub fn reachable(level: &Level, revealed: bool, dig: bool) -> [[bool; W]; H] {
    let solid = |x: i32, y: i32| matches!(level.get(x, y), Tile::Brick | Tile::Solid);
    let ladder = |x: i32, y: i32| {
        let t = level.get(x, y);
        t == Tile::Ladder || (revealed && t == Tile::Hidden)
    };
    let rope = |x: i32, y: i32| level.get(x, y) == Tile::Rope;
    let stand = |x: i32, y: i32| {
        let t = level.get(x, y);
        matches!(t, Tile::Brick | Tile::Solid | Tile::Ladder) || (revealed && t == Tile::Hidden)
    };

    let mut seen = [[false; W]; H];
    let mut q = VecDeque::new();
    for (x, y) in level.find(Tile::Player) {
        seen[y as usize][x as usize] = true;
        q.push_back((x, y));
    }
    let mut next = Vec::with_capacity(8);
    while let Some((x, y)) = q.pop_front() {
        next.clear();
        let supported = ladder(x, y) || rope(x, y) || stand(x, y + 1);
        if !supported {
            if !solid(x, y + 1) {
                next.push((x, y + 1));
            }
        } else {
            for dx in [-1, 1] {
                if !solid(x + dx, y) {
                    next.push((x + dx, y));
                }
            }
            if ladder(x, y) && !solid(x, y - 1) {
                next.push((x, y - 1));
            }
            if !solid(x, y + 1) && (ladder(x, y + 1) || !stand(x, y + 1)) {
                next.push((x, y + 1));
            }
            if dig {
                for dx in [-1, 1] {
                    let above = level.get(x + dx, y);
                    let open = matches!(above, Tile::Empty | Tile::Player | Tile::Guard)
                        || (above == Tile::Hidden && !revealed);
                    if open && level.get(x + dx, y + 1) == Tile::Brick {
                        next.push((x + dx, y + 1));
                    }
                }
            }
        }
        for &(nx, ny) in &next {
            if nx >= 0 && ny >= 0 && nx < W as i32 && ny < H as i32 && !seen[ny as usize][nx as usize] {
                seen[ny as usize][nx as usize] = true;
                q.push_back((nx, ny));
            }
        }
    }
    seen
}

/// Returns a list of problems with a level (empty = looks playable).
pub fn validate(level: &Level) -> Vec<String> {
    let mut problems = Vec::new();
    let players = level.count(Tile::Player);
    if players != 1 {
        problems.push(format!("Level needs exactly one player start (P), found {players}."));
        return problems;
    }
    let r = reachable(level, false, true);
    for (x, y) in level.find(Tile::Gold) {
        if !r[y as usize][x as usize] {
            problems.push(format!("Gold at column {}, row {} can't be reached.", x + 1, y + 1));
        }
    }
    let r2 = reachable(level, true, true);
    if !r2[0].iter().any(|&b| b) {
        problems.push("No way to reach the top row, even after the escape ladders appear.".into());
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_levels_are_valid() {
        let levels = builtin_levels();
        assert!(levels.len() >= 10, "expected at least 10 levels");
        for (i, l) in levels.iter().enumerate() {
            let p = validate(l);
            assert!(p.is_empty(), "level {} '{}': {:?}", i + 1, l.name, p);
        }
    }

    #[test]
    fn round_trip() {
        let levels = builtin_levels();
        let text = serialize_levels(&levels);
        let again = parse_levels(&text);
        assert_eq!(levels.len(), again.len());
        for (a, b) in levels.iter().zip(&again) {
            assert_eq!(a.name, b.name);
            assert_eq!(a.tiles, b.tiles);
        }
    }
}
