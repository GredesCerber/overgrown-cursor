//! Draws growth into a premultiplied BGRA canvas (`0xAARRGGBB` words).

use crate::growth::{Bounds, FALL_CELLS, Kind, Mask, Particle, Piece, Plan, Shed};
use std::collections::HashSet;

/// Room around the cursor, in cells, for webs, strands and falling pieces.
const SIDE: i32 = 26;
const ABOVE: i32 = 23;

/// The art is made for a cursor image about this many cells wide.
const CURSOR_CELLS: f32 = 32.0;

/// Screen pixels per cell for a cursor image drawn `size` pixels wide. Always whole, so
/// the pixel art stays sharp at any display scale.
pub fn cell_size(size: i32) -> i32 {
    ((size as f32 / CURSOR_CELLS).round() as i32).max(1)
}

/// Where the canvas lies relative to the cursor image, in cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    /// Screen pixels per cell.
    pub cell: i32,
}

impl Layout {
    pub fn new(bounds: Bounds, cell: i32) -> Self {
        Self {
            left: bounds.left - SIDE,
            top: bounds.top - ABOVE,
            width: bounds.right - bounds.left + 1 + 2 * SIDE,
            height: bounds.bottom - bounds.top + 1 + ABOVE + FALL_CELLS + 1,
            cell,
        }
    }

    /// Canvas size in pixels.
    pub fn pixels(&self) -> (i32, i32) {
        (self.width * self.cell, self.height * self.cell)
    }
}

pub struct Canvas {
    pub layout: Layout,
    pub pixels: Vec<u32>,
}

impl Canvas {
    pub fn new(layout: Layout) -> Self {
        let (w, h) = layout.pixels();
        Self {
            layout,
            pixels: vec![0; (w * h) as usize],
        }
    }

    /// Paint one cell; `x` and `y` are in cells and may be fractional.
    fn paint(&mut self, x: f32, y: f32, color: u32) {
        let (w, h) = self.layout.pixels();
        let cell = self.layout.cell;
        let left = ((x - self.layout.left as f32) * cell as f32).round() as i32;
        let top = ((y - self.layout.top as f32) * cell as f32).round() as i32;
        for py in top.max(0)..(top + cell).min(h) {
            for px in left.max(0)..(left + cell).min(w) {
                self.pixels[(py * w + px) as usize] = color;
            }
        }
    }

    pub fn draw_growth(&mut self, plan: &Plan, progress: f32) {
        self.pixels.fill(0);
        let pieces = plan.visible(progress);
        let colors = colors(pieces);
        for layer in 0..3 {
            for (piece, &color) in pieces.iter().zip(&colors) {
                if self::layer(piece.kind) == layer {
                    self.paint(piece.x as f32, piece.y as f32, premultiply(color, 1.0));
                }
            }
        }
    }

    /// `colors` are those of the pieces the shedding was made from, see [`colors`].
    pub fn draw_shed(&mut self, shed: &Shed, colors: &[u32]) {
        self.pixels.fill(0);
        let opacity = shed.opacity();
        for &Particle { x, y, piece, .. } in &shed.particles {
            self.paint(x, y, premultiply(colors[piece], opacity));
        }
    }
}

fn layer(kind: Kind) -> u8 {
    match kind {
        Kind::Web => 0,
        Kind::Strand | Kind::Leaf => 1,
        _ => 2,
    }
}

/// Straight-alpha `0xAARRGGBB` colour of every piece: moss is lit from above.
pub fn colors(pieces: &[Piece]) -> Vec<u32> {
    let moss: HashSet<(i32, i32)> = pieces
        .iter()
        .filter(|p| matches!(p.kind, Kind::Moss | Kind::Flower))
        .map(|p| (p.x, p.y))
        .collect();
    pieces
        .iter()
        .map(|p| {
            let noise = (p.x.wrapping_mul(7) ^ p.y.wrapping_mul(13)).rem_euclid(5);
            match p.kind {
                Kind::Moss if !moss.contains(&(p.x, p.y - 1)) => {
                    [0xFFA6CF4F, 0xFF93C043][(noise > 2) as usize]
                }
                Kind::Moss if !moss.contains(&(p.x, p.y + 1)) => 0xFF2F5A2A,
                Kind::Moss => [0xFF6A9E35, 0xFF568A30, 0xFF457829][(noise % 3) as usize],
                Kind::Flower => [0xFFF7D6E6, 0xFFF3E27A][(noise > 2) as usize],
                Kind::Strand => 0xFF3F7030,
                Kind::Leaf => 0xFF7FB03E,
                // Mid-grey, so that it shows on both light and dark windows.
                Kind::Web => 0xC8A9AFB8,
                Kind::Spider => 0xFF5B4668,
                Kind::SpiderEye => 0xFFFFFFFF,
            }
        })
        .collect()
}

fn premultiply(color: u32, opacity: f32) -> u32 {
    let alpha = ((color >> 24) as f32 * opacity).round() as u32;
    let channel = |shift: u32| (((color >> shift) & 0xFF) * alpha + 127) / 255;
    alpha << 24 | channel(16) << 16 | channel(8) << 8 | channel(0)
}

/// Our own drawing of an arrow cursor, for tests, the README and the tray icon.
/// `#` is the outline and `o` the fill.
pub const ARROW: [&str; 19] = [
    "#...........",
    "##..........",
    "#o#.........",
    "#oo#........",
    "#ooo#.......",
    "#oooo#......",
    "#ooooo#.....",
    "#oooooo#....",
    "#ooooooo#...",
    "#oooooooo#..",
    "#ooooooooo#.",
    "#oooooo#####",
    "#ooo#oo#....",
    "#oo##oo#....",
    "#o#..#oo#...",
    "##...#oo#...",
    "#.....#oo#..",
    "......#oo#..",
    ".......##...",
];

/// The program's icon. `#` outline, `o` fill, `l` `g` `d` light, mid and dark moss, `w` web.
const ICON: [&str; 16] = [
    "...ll....w..w..w",
    "..lgg#...w.w..w.",
    "..gg##l..ww.w...",
    "..gg#o#lwwww....",
    "..gd#oo#gw..w...",
    ".lgg#ooo#gwww...",
    ".ggd#oooo#g..w..",
    ".gdg#ooooo#l....",
    ".gg.#oooooo#g...",
    "..g.#ooooooo#l..",
    "..d.#oooo####gg.",
    "....#oo#oo#gddg.",
    "..g.#o#g#oo#g.d.",
    "..d.##gd#oo#g...",
    "....#.d.g##gd.g.",
    "......d..dd.d...",
];

/// The icon at `size` x `size` pixels, straight alpha `0xAARRGGBB`.
pub fn icon_pixels(size: i32) -> Vec<u32> {
    (0..size * size)
        .map(|i| {
            let (x, y) = (i % size * 16 / size, i / size * 16 / size);
            match ICON[y as usize].as_bytes()[x as usize] {
                b'#' => 0xFF101010,
                b'o' => 0xFFFFFFFF,
                b'l' => 0xFFA6CF4F,
                b'g' => 0xFF6A9E35,
                b'd' => 0xFF3F7030,
                b'w' => 0xFFA9AFB8,
                _ => 0,
            }
        })
        .collect()
}

pub fn sample_arrow() -> Mask {
    Mask::from_fn(32, 32, |x, y| {
        ARROW
            .get(y as usize)
            .and_then(|row| row.as_bytes().get(x as usize))
            .is_some_and(|&c| c != b'.')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_whole_pixels_at_every_scale() {
        // Cursor image size at 100, 125, 150, 200 and 300 percent, then an enlarged one.
        let sizes = [32, 40, 48, 64, 96, 128];
        assert_eq!(sizes.map(cell_size), [1, 1, 2, 2, 3, 4]);
        assert_eq!(cell_size(1), 1);
    }

    #[test]
    fn growth_fits_the_canvas_at_every_scale() {
        for seed in 0..200 {
            let plan = Plan::new(&sample_arrow(), seed).unwrap();
            for cell in 1..=4 {
                let layout = Layout::new(plan.bounds, cell);
                for p in &plan.pieces {
                    let (x, y) = (p.x - layout.left, p.y - layout.top);
                    assert!(
                        x >= 0 && y >= 0 && x < layout.width && y < layout.height,
                        "seed {seed}: {p:?} is cut off"
                    );
                }
            }
        }
    }

    #[test]
    fn colours_are_premultiplied_and_scale_exactly() {
        let plan = Plan::new(&sample_arrow(), 5).unwrap();
        let mut small = Canvas::new(Layout::new(plan.bounds, 1));
        let mut large = Canvas::new(Layout::new(plan.bounds, 3));
        small.draw_growth(&plan, 1.0);
        large.draw_growth(&plan, 1.0);
        let (w, h) = small.layout.pixels();
        for y in 0..h {
            for x in 0..w {
                let color = small.pixels[(y * w + x) as usize];
                let alpha = color >> 24;
                assert!([16, 8, 0].iter().all(|s| (color >> s) & 0xFF <= alpha));
                assert_eq!(
                    color,
                    large.pixels[((y * 3 + 1) * w * 3 + x * 3 + 1) as usize]
                );
            }
        }
    }

    #[test]
    fn nothing_is_left_after_shedding() {
        let plan = Plan::new(&sample_arrow(), 5).unwrap();
        let mut canvas = Canvas::new(Layout::new(plan.bounds, 1));
        let mut shed = Shed::new(&plan.pieces, plan.bounds, 1);
        let colors = colors(&plan.pieces);
        canvas.draw_shed(&shed, &colors);
        assert!(canvas.pixels.iter().any(|&p| p != 0));
        shed.advance(100.0);
        canvas.draw_shed(&shed, &colors);
        assert!(canvas.pixels.iter().all(|&p| p >> 24 < 8));
    }
}
