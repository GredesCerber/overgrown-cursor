# Overgrown Cursor («Заросший курсор»)

A useless but fun Windows 10/11 desktop toy: leave the mouse alone and the cursor slowly
grows moss and cobwebs; move it and everything crumbles off.

State, plan and decisions: [docs/STATUS.md](docs/STATUS.md). Read it first.

## Run and test

- Run: `cargo run --release -j 2` (`-- --delay-ms 1000` to see it quickly).
- Fast check: `scripts/check.ps1`. Full run: `scripts/ci.sh`, also works on Linux.
- After changing `src/win/`: build in release mode and run `examples/live_check.rs` on an
  untouched desktop, about a minute.
- README images come from `examples/gallery.rs`, never from screenshots.
- Rust is pinned in `rust-toolchain.toml`.

## Layout

- `src/growth.rs`, `src/render.rs`, `src/shape.rs`: pure logic with unit tests, no Win32.
- `src/win/`: windows, cursor capture, tray, settings.

## Conventions

- Docs in the repository, code and commits: English. App UI: Russian and English.
  `README.ru.md` is the Russian version of `README.md`: change both together.
- All art is original pixel art made for this project.
- No code copied from claude-mascot or any other project. The original
  kerimovernes/claude-mascot has no licence, so nothing may be taken from it.
- The app never moves the real cursor, clicks, or sends input to other programs.
- No personal paths or machine details in committed files.
- One heavy build at a time (`cargo build -j 2`): the development laptop is shared by
  several agent sessions.

## Approval in this project

The repository is private. Commits that passed `scripts/check.ps1` may be pushed to its
`main` without asking (owner, 2026-12-22), while it stays private; never force-push.

Only with the owner's explicit "да": making the repository public, a release or other
publication, and adding CI (it spends the account's shared Actions minutes).
