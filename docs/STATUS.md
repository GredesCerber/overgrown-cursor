# Status

Updated: 2026-12-31, Claude

## Goal

First version: done on 2026-12-22 (plan steps 1-6). The owner likes the art.
Published on 2026-12-23:
[0.1.0](https://github.com/GredesCerber/overgrown-cursor/releases/tag/v0.1.0), then
[0.2.0](https://github.com/GredesCerber/overgrown-cursor/releases/tag/v0.2.0) with starting
with Windows and a Russian README.

Repository: [GredesCerber/overgrown-cursor](https://github.com/GredesCerber/overgrown-cursor),
public since 2026-12-23.

On `main`, not released yet: the Visual C++ runtime is linked into the exe (#1). The published
0.1.0 and 0.2.0 still need `VCRUNTIME140.dll`; the README says so for 0.2.0.

In a draft PR (2026-12-31, #2): CI on GitHub (`ci.yml`) and releases built from their tag
(`release.yml`), both after the ones of blotfolk. `scripts/check-exe.ps1` reads the import table
of the exe and stops if it needs the Visual C++ runtime. Run on Linux: `scripts/ci.sh` with
cargo-deny, 15 tests, and clippy for the Windows target. **Not run before the PR:** the workflows
themselves, the Windows tests and build, `check-exe.ps1`.

## Results of the checks (2026-12-22, Windows 11, one 2880x1620 screen)

`examples/live_check.rs` runs the real program on the real screen; all of its checks pass,
four runs out of four on 0.1.0. On 0.2.0 only the startup item was checked (three runs of three
on the last test build, after one failed run while the laptop was in use); the owner chose to
publish before the full run.

| What | Result |
|---|---|
| Clicks pass through | yes: every sampled point belongs to the window below, and a real click reached it |
| Shedding | starts on movement, all gone after about 1.5 s |
| Fullscreen | hides within 2 s for a borderless fullscreen window and for a fullscreen video player; a maximised browser does not hide it |
| CPU, resting | bare about 0.05 s, overgrown 0.21-0.23 s per 10 minutes (extrapolated from windows of 8-12 s) |
| CPU, active | whole growth 0.025 s, one shedding 0.02-0.09 s |
| Memory | 1.7 MB private bare, 2.4 MB overgrown |
| Tray menu | pause, resume, saved delay and exit work; a real mouse click on the icon opens the menu, also from the overflow area and an auto-hidden taskbar |
| Cursor changes under a resting mouse | follows a new shape, hides around a transparent one |
| Size and place on the cursor | right on screen captures at 125%, 150% and 200%, with an enlarged cursor |

**Not checked live:** a second monitor (unit tests only), a game in
exclusive fullscreen, Explorer restart (only the message), lock and unlock, whether the
touchpad produces raw input (if not, shedding starts up to 0.3 s late).

## Plan (approved 2026-12-22)

**Goal:** a tiny tray program that overgrows an idle cursor and sheds it all on movement.

**In the first version**
- Four stages after the start delay (default 60 s): 1) single moss specks, 2) moss
  patches and the first web thread, 3) thick moss and a web in the corner, 4) fully
  overgrown, with hanging strands and a small spider. Full growth takes about 4 more
  delays. Moss and web follow the outline of the real cursor, whatever its shape or size.
- Moving the mouse more than a few pixels sheds everything: pieces fall about 46 art pixels
  (46 px at normal size, 184 px for a 128 px cursor), bounce slightly and fade within 1.5 s. Sensor jitter does not
  count, nor do clicks, the wheel or typing.
- Tray icon: pause, start delay (15 s, 30 s, 1, 2, 5 min), exit. Settings persist.

**Not in it:** installer, autostart, updates, sound, themes, settings window, Linux/macOS.

**Stack:** Rust edition 2024, toolchain pinned; `windows-sys` only (plus `png`/`gif` as
dev-dependencies for the README animation). `new-stack.md` suggests Slint for light tray
apps; not used here, because there is no window with controls: one click-through layered
window and a native tray menu are enough.

**Architecture**
- `growth` (pure, no Win32): state machine Bare -> Growing(stage) -> Shedding -> Bare,
  seeded randomness, explicit time. Unit-tested.
- `render` (pure): takes the cursor's alpha mask and the state, returns a premultiplied
  BGRA canvas. The README GIF is made by this same code.
- `win`: overlay window, cursor capture, tray, monitors, DPI, fullscreen detection.

**Drawing over the screen**
- One small layered topmost window around the cursor, not a full-screen one, updated with
  `UpdateLayeredWindow`. Per-monitor-v2 DPI, physical coordinates, art scaled by whole
  numbers.
- Main technical risk: in practice Windows draws the cursor above every window, so moss in
  an ordinary overlay appears only *behind* it. Therefore:
  - **A, the base version, built fully:** moss grows outward from the outline and hangs
    below, so sitting behind the cursor looks right.
  - **B (dropped, see Decisions), an experiment on top:** while idle, hide the system cursor
    (`MagShowSystemCursor`) and draw its copy with moss over it. It ships only if every
    gate passes: the cursor returns within 1 s after a forced kill and after a panic,
    10 of 10 (tested first); no elevation needed; the copy matches the real cursor within
    1 px; no double or missing cursor on restore; shape changes are tracked. Inverting
    cursors (the text I-beam) use A in any case.

**Not blocking clicks:** `WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE`, no
taskbar button, never takes focus.

**Housekeeping:** single instance; the tray icon returns after an Explorer restart; state
resets on lock and display changes.

**Not loading the CPU**
- Bare: one timer per second compares the cursor position. No hooks, no continuous loop.
- Overgrown: redraw only when something grows (every few seconds). Raw mouse input is
  subscribed only in this phase, so movement is noticed at once; a 250 ms position check
  is the fallback for touchpads and remote control.
- Shedding: 60 fps for 1.5 s, then the window is hidden.
- Targets: under 0.3 s of CPU time per 10 minutes, bare or overgrown; under 15 MB private
  memory. The cost of one shedding is measured and recorded too.

**Hidden when:** the program in front has hidden the cursor, or Windows reports a fullscreen
app, game or presentation (`SHQueryUserNotificationState`). If the checks show a miss, add
a comparison of the front window with the monitor.

**Steps**
1. Prototype on the real screen: does the cursor size Windows reports match the visible one
   (compared by the owner's eye, screenshots omit the cursor), does the touchpad produce
   raw input, and the kill test for B. If sizes differ, anchor the art to the hotspot.
2. `growth` with tests.
3. Pixel art and `render`, with a contact sheet of all stages for the owner to look at.
4. `win`: overlay, shedding, tray, settings.
5. Checks (below) and a fresh-context code review.
6. README with the GIF, licence, `scripts/check.ps1` and `scripts/ci.sh`.

**Checks**

| What | How |
|---|---|
| Clicks pass through | automated: a test window under the overlay is what Windows finds at that point |
| Several monitors | unit tests of geometry (negative coordinates, edges, mixed scale); a real second monitor is needed for the live check |
| 125-150% scale | render tests at 100/125/150/200%; live check needs the screen scale changed for a few minutes |
| Fullscreen | own borderless fullscreen test window, a fullscreen video; an exclusive-mode game is a live check |
| Idle load | CPU time and private memory over 10 minutes in each phase |

**Risks:** the cursor size reported by Windows is unconfirmed for enlarged and coloured
cursors; some exclusive-fullscreen games may not be detected; B could leave the cursor
hidden, hence its gates; an unsigned `.exe` triggers a SmartScreen warning if published.
WSL can test only `growth` and `render`; `win` is checked on Windows.

**Similar things found (2026-12-22):** no program with this idea turned up on GitHub, itch.io,
Steam or the web, which does not prove there is none. Reddit, YouTube and the Microsoft Store
were checked only partly. Nearest:
[MossyCursors](https://github.com/UhRobots/MossyCursors) (a cursor pack, apparently static),
[Snowing Cursor](https://tanija.itch.io/snowing-cursor-de-scp) (snow particles),
[Desktop Moss Habitat](https://amvostudios.itch.io/desktop-moss-habitat) (moss along the
screen edge). "Mossy Cursor" is taken; no cursor tool named "Overgrown Cursor" was seen.

## Decisions

- 2026-12-31 - the C runtime is linked in (`crt-static`), as in blotfolk - a Windows without the
  Visual C++ runtime does not start the exe otherwise.
- 2026-12-23 - starting with Windows is one value in the user's `Run` key, off by default, and
  there is no installer - the owner asked for it; a path over 260 characters is refused,
  because Windows would not start it.
- 2026-12-22 - the art is approved by the owner.
- 2026-12-22 - checked commits go to the private `main` without asking - the owner's choice.
- 2026-12-22 - no CI while the repository was private, to save the account's shared Actions
  minutes; `scripts/ci.sh` runs locally. Now public, so CI is free: see the draft PR above.
- 2026-12-22 - option B is dropped - A looks right on a real cursor, and B's only failure
  mode is a user left without a cursor.
- 2026-12-22 - the shown cursor size is `CursorBaseSize * SM_CXCURSOR / 32` at the monitor's
  dpi - `GetIconInfo` returns a smaller bitmap for enlarged cursors, and Windows scales
  cursors in steps (125% looks like 100%). Seen at 125%, 150% and 200%.
- 2026-12-22 - adding the tray icon is retried every tick until it succeeds - without the
  icon the user could not exit.
- 2026-12-22 - the fallback position check is every 250 ms, not 100 - at 100 ms an
  overgrown cursor cost 0.48 s of CPU per 10 minutes, over the 0.3 s target.
- 2026-12-22 - MIT licence, as in claude-mascot; the owner can change it before publishing.
- 2026-12-22 - plan and the name Overgrown Cursor approved by the owner.
- 2026-12-22 - the plan was reviewed by the advisor; its edits are included.
- 2026-12-22 - no code is copied from claude-mascot, only general techniques - the
  original project has no licence; the owner's Rust part is MIT.

## Next steps

1. A new release with the runtime inside, if the owner wants it; the steps are in AGENTS.md.
   Then drop the sentences about 0.2.0 from both READMEs.
2. Full `live_check` on 0.2.0 when the laptop is free, and a real sign-in with the item on.

## Open questions

- Is a second monitor available for a live check?

## Gotchas

- Screen captures through ffmpeg `ddagrab` include the cursor but draw a white box behind it.
- `live_check` needs an untouched mouse and no running copy of the program.
- A running copy locks `target/release/overgrown-cursor.exe`: build with another
  `CARGO_TARGET_DIR` instead of closing the owner's copy.
- `assets/icon.ico` is made by `examples/gallery.rs` from the art in `src/render.rs`.
