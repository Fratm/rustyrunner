# Rusty Runner

A Lode Runner-style platform puzzle game written in Rust. It comes with 12 built-in levels and a level editor.

Run along brick floors, climb ladders and hand-over-hand along ropes. Collect every bar of gold while the guards chase you. Burn holes in the brick to trap guards, or to dig your way down to gold you can't otherwise reach. When the last bar is gone, the hidden escape ladders appear. Climb to the top row to finish the level.

All graphics are drawn with plain shapes, and the sound effects are synthesized when the game starts. So there are no asset files to ship, and the levels are compiled into the binary.

<img width="1120" height="720" alt="lb(1)" src="https://github.com/user-attachments/assets/1fada509-8f27-47a3-bbc0-7cddc92823f3" />


## Building

You need a Rust toolchain (https://rustup.rs). Then:

```sh
cargo run --release
```

The only dependency is [macroquad](https://github.com/not-fl3/macroquad), which runs on Linux, Windows and macOS. Its `audio` feature is turned on for sound.

**Linux requirement: ALSA development files.** Sound goes through ALSA (PipeWire and PulseAudio provide an ALSA device too), and the build links against `libasound`. Without the dev package, the build stops with a linker error mentioning `-lasound`:

- Fedora / Rocky / Alma: `sudo dnf install alsa-lib-devel`
- Debian / Ubuntu: `sudo apt install libasound2-dev`

At runtime, macroquad also loads `libX11`, `libXi` and `libGL`, which any desktop already has. It runs under Wayland through XWayland. If a minimal system complains about those at build time:

- Fedora / Rocky / Alma: `sudo dnf install libX11-devel libXi-devel mesa-libGL-devel`
- Debian / Ubuntu: `sudo apt install libx11-dev libxi-dev libgl1-mesa-dev`

If the machine has no sound device (over SSH with X forwarding, say), ALSA prints some errors at startup and the game runs silently.

**Windows / macOS:** `cargo build --release` on that machine. To cross-compile a Windows .exe from Linux:

```sh
rustup target add x86_64-pc-windows-gnu
sudo dnf install mingw64-gcc        # or: apt install gcc-mingw-w64-x86-64
cargo build --release --target x86_64-pc-windows-gnu
```

Windows and macOS use their own audio systems, so nothing extra is needed there.

Run the tests (they check that every built-in level is winnable on paper, do a random-input smoke run on each, and sanity-check the generated sounds):

```sh
cargo test --release
```

## Controls

| Action | Keys |
|---|---|
| Move / climb | Arrow keys or WASD |
| Dig down-left | Z or Q |
| Dig down-right | X or E |
| Pause | P |
| Sound on/off | M |
| Restart level (costs a man) | R |
| End game (asks first, so your score can go on the board) | Esc |

In the menu, use Left/Right on "Play Classic Levels" to start from any level.

## Rules

- You can stand on brick, stone, ladders, or a guard's head. Ropes hold you while you hang from them. Anything else, and you fall.
- You can only dig **brick**, diagonally below you, and only when the space above that brick is empty. Stone can't be dug.
- A hole stays open for about 5 seconds, then refills. If you're in it when it closes, you die. A guard caught inside dies too and respawns at the top of the screen.
- A guard that falls into a hole is stuck for a few seconds before climbing out. While it's stuck you can walk across its head.
- Guards sometimes pick up gold, shown as a yellow bar on the head. They drop it if they fall into a hole, or later on their own.
- Trap bricks look exactly like brick, but anything walking onto them falls straight through.
- Each level you finish gives you an extra man.

Scoring: 250 per gold bar, 75 for trapping a guard, 75 for a guard crushed in a refilled hole, 1500 per level.

## High scores

The top 10 scores are kept locally. When a game ends (out of men, all levels cleared, or you end it with Esc) and the score makes the top 10, you're asked for three initials. Type them, or use Up/Down to change a letter and Left/Right to move between letters, then press Enter. The board is under **High Scores** in the menu, and the best score is shown on the title screen. Games on your own levels count too, and the SET column shows whether a score came from the Classic levels or My Levels. Editor test runs never count.

Scores are saved as a small tab-separated text file:

- Linux: `$XDG_DATA_HOME/rusty-runner/scores.txt`, normally `~/.local/share/rusty-runner/scores.txt`
- macOS: `~/Library/Application Support/RustyRunner/scores.txt`
- Windows: `%APPDATA%\RustyRunner\scores.txt`

Set `RUSTY_RUNNER_SCORES=/some/file` to use a different file, such as one shared by everyone on a machine. To reset the board, delete the file.

## Level editor

Choose **Level Editor** from the menu. Your levels are saved to `my_levels.txt` in the current directory. To use a different file, pass a path: `rusty-runner path/to/pack.txt`. Choosing "Play My Levels" plays that file in order.

| Action | Input |
|---|---|
| Paint / erase | Left mouse / right mouse (click and drag) |
| Pick a tile | 1-0 keys, or click the palette |
| Previous / next level | `[` `]` or PageUp / PageDown |
| New blank level | N |
| Copy a classic level in (press again for the next one) | I |
| Delete level | Delete twice |
| Rename | Tab, type, Enter |
| Undo | Z |
| Check the level | V |
| Test-play | F5 or T (Esc returns to the editor) |
| Save | F2 or Ctrl+S (also saved automatically on Esc) |

The level check (V) traces every place the player can reach, counting digging. It reports gold you can't get to, or no route to the top once the escape ladders appear. It ignores guards and timing, so it's a sanity check, not a full solver.

## Level file format

Plain text, so you can also edit levels in vi. Lines before the first level are comments. Each level is a line starting with `;` and the level name, followed by 16 rows of 28 characters:

```
.  empty          #  brick (diggable)   @  solid stone
H  ladder         -  rope               $  gold
S  escape ladder (appears when all gold is collected)
X  trap brick     P  player start       E  guard
```

The built-in levels are in `levels/classic.txt` and compiled in with `include_str!`. Edit that file, or append to it, and rebuild to change the classic set. `cargo test` checks that every level in it is still playable.

## Code layout

- `src/level.rs`: tiles, file parsing and saving, and the reachability checker
- `src/game.rs`: simulation: movement, digging, holes, gold, and guard AI (a breadth-first search toward the player)
- `src/draw.rs`: all rendering, scaled to fit any window size
- `src/editor.rs`: the level editor
- `src/sfx.rs`: sound effects, synthesized at startup and encoded to WAV in memory
- `src/scores.rs`: the top-10 leaderboard file
- `vendor/miniquad/`: a patched copy of miniquad 0.4.11 (macroquad's windowing/graphics layer), used through `[patch.crates-io]` in `Cargo.toml`. It fixes a start-up crash on Windows/Wine drivers that don't provide `glVertexAttribDivisor` on the OpenGL 3.1 context miniquad requests. If you upgrade macroquad, check whether it still uses miniquad 0.4.11, and drop this copy once upstream fixes the bug.
- `src/main.rs`: menu, game session, lives and score
