**English** | [Русский](README.ru.md)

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
stop touching the mouse. The first moss appears after a minute, and four minutes later there
is a spider.

There is no installer, but the exe of 0.2.0 needs the Visual C++ runtime, which many computers
already have. If Windows says that `VCRUNTIME140.dll` was not found, install the X64 package from
[Microsoft's page](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist).
The current source has the runtime built in: see [Build](#build).

Click the icon in the notification area to:

- pause;
- choose when growth starts: 15 or 30 seconds, 1, 2 or 5 minutes;
- start the program together with Windows (off until you switch it on);
- exit.

The menu is in Russian or English, following Windows.

It stays out of the way: clicks pass straight through the moss, and it hides while
Windows reports a fullscreen video, game or presentation. While you are away it uses almost
no processor time and about 3 MB of memory. It does not touch the network and never moves your cursor.

## What is interesting inside

- **It grows on your cursor, not on a picture of one.** [`src/shape.rs`](src/shape.rs) turns
  the real cursor into cells, and the moss follows its outline.
- **Every growth is different.** [`src/growth.rs`](src/growth.rs) builds it from a random seed;
  the same seed gives the same moss, which makes it testable.
- **It cannot get in the way.** The moss lives in a transparent window that clicks pass through
  ([`src/win/surface.rs`](src/win/surface.rs)). Windows always draws the cursor above every
  window, so the moss grows outward from behind it.
- **One library.** The program itself uses only Microsoft's `windows-sys` bindings.

## Build

You need [Rust](https://rustup.rs) with the MSVC toolchain; the exact version is picked up
from `rust-toolchain.toml`.

```powershell
cargo build --release --locked
```

The program is `target\release\overgrown-cursor.exe`, a single file with the Visual C++ runtime
inside, so it needs nothing else. It saves the start delay in
`%APPDATA%\OvergrownCursor\settings.txt` and, if you ask it to start with Windows, one entry in
your own startup list. That entry points at the file where it is now, so put the program in its
permanent place first.

## Develop

| Command | What it does |
|---|---|
| `scripts/check.ps1` | formatting, lints and tests |
| `scripts/ci.sh` | the full run, also works on Linux without the Windows part |
| `cargo run --example gallery -- <folder>` | draws the images above with the program's own code |
| `cargo run --release --example live_check -- target\release\overgrown-cursor.exe` | tests the real program on your screen for about a minute; do not touch the mouse |
| `cargo run --example probe` | prints what Windows reports about your cursor |

## Not tested yet

Several monitors (unit tests only) and games in exclusive fullscreen (this relies on what
Windows reports). Display scales of 125%, 150% and 200% were checked on a real screen.

The program is not signed, so Windows may warn about an unknown publisher.

## Licence

[MIT](LICENSE). All the art is made for this project.
