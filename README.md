# Overgrown Cursor

**Leave your mouse alone and the cursor grows moss and cobwebs. Move it and everything
crumbles off.**

![A cursor slowly overgrows with moss, cobwebs and a small spider, then sheds it all when it moves](docs/images/overgrown.gif)

A tiny, useless toy for Windows 10 and 11. It grows on your own cursor and
follows its shape, enlarged and coloured ones included.

![The four stages of growth](docs/images/stages.png)

## Use

Download `overgrown-cursor.exe` from the
[latest release](https://github.com/GredesCerber/overgrown-cursor/releases/latest), run it and
stop touching the mouse. There is nothing to install. The first moss appears after a
minute, and four minutes later there is a spider.

Click the icon in the notification area to:

- pause;
- choose when growth starts: 15 or 30 seconds, 1, 2 or 5 minutes;
- exit.

It stays out of the way: clicks pass straight through the moss, and it hides while
Windows reports a fullscreen video, game or presentation. While you are away it uses almost no processor
time and about 3 MB of memory. It does not touch the network and never moves your cursor.

## Build

You need [Rust](https://rustup.rs) with the MSVC toolchain; the exact version is picked up
from `rust-toolchain.toml`.

```powershell
cargo build --release --locked
```

The program is `target\release\overgrown-cursor.exe`, a single file of about 200 KB. The
only thing it saves is the start delay, in `%APPDATA%\OvergrownCursor\settings.txt`.

## Develop

| Command | What it does |
|---|---|
| `scripts/check.ps1` | formatting, lints and tests |
| `scripts/ci.sh` | the full run, also works on Linux without the Windows part |
| `cargo run --example gallery -- <folder>` | draws the images above with the program's own code |
| `cargo run --release --example live_check -- target\release\overgrown-cursor.exe` | tests the real program on your screen for about a minute; do not touch the mouse |
| `cargo run --example probe` | prints what Windows reports about your cursor |

How it works: `src/growth.rs` decides what grows and how it falls, `src/render.rs` draws
it, `src/shape.rs` turns your cursor into cells, and `src/win/` puts the result on the
screen. Windows always draws the cursor above every window, so the moss grows outward from
behind it.

## Not tested yet

Several monitors, and games in exclusive fullscreen: the first is covered by unit tests, the
second relies on what Windows reports. Display scales of 125%, 150% and 200% were checked on a
real screen.

## Licence

[MIT](LICENSE). All the art is made for this project.
