//! Turns a cursor bitmap into the cells growth works on, and places it on the screen.

use crate::growth::Mask;
use crate::render::{Layout, cell_size};

/// A cursor as it appears on the screen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shape {
    pub mask: Mask,
    /// Screen pixels per cell.
    pub cell: i32,
    /// The hotspot in screen pixels from the top-left of the image.
    hotspot: (i32, i32),
}

/// The width in pixels at which Windows shows its own cursors. `GetIconInfo` returns a
/// smaller bitmap when the user has enlarged the cursor, so this is computed instead.
/// `base` is the user's cursor size (32 by default) and `standard` is what Windows calls a
/// standard cursor at the monitor's scale. That grows in steps, not with the scale itself:
/// at 125% it is still 32.
pub fn shown_size(base: i32, standard: i32) -> i32 {
    (base * standard + 16) / 32
}

impl Shape {
    /// `solid(x, y)` tells whether a pixel of the `width` x `height` bitmap is opaque; the
    /// bitmap is shown `shown` pixels wide.
    pub fn new(
        (width, height): (i32, i32),
        hotspot: (i32, i32),
        shown: i32,
        solid: impl Fn(i32, i32) -> bool,
    ) -> Option<Self> {
        if width <= 0 || height <= 0 || shown <= 0 {
            return None;
        }
        let cell = cell_size(shown);
        let shown_height = (height * shown + width / 2) / width;
        let columns = (shown + cell - 1) / cell;
        let rows = (shown_height + cell - 1) / cell;
        // A cell is solid if any of a few points in it is: thin cursors must not vanish.
        let mask = Mask::from_fn(columns, rows, |cx, cy| {
            (0..4).any(|i| {
                let at = |c: i32, part: i32| (c * cell * 4 + cell * (1 + 2 * part)) * width;
                let x = at(cx, i % 2) / (4 * shown);
                let y = at(cy, i / 2) / (4 * shown);
                x < width && y < height && solid(x, y)
            })
        });
        mask.bounds()?;
        Some(Self {
            mask,
            cell,
            hotspot: (hotspot.0 * shown / width, hotspot.1 * shown / width),
        })
    }

    /// Top-left screen pixel of the canvas for a cursor pointing at `position`.
    pub fn canvas_position(&self, position: (i32, i32), layout: Layout) -> (i32, i32) {
        (
            position.0 - self.hotspot.0 + layout.left * self.cell,
            position.1 - self.hotspot.1 + layout.top * self.cell,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_size_matches_what_was_seen_on_a_screen() {
        // An enlarged cursor (base 64) captured at 125, 150 and 200 percent.
        assert_eq!([32, 48, 64].map(|s| shown_size(64, s)), [64, 96, 128]);
        assert_eq!([32, 48, 64].map(|s| shown_size(32, s)), [32, 48, 64]);
    }

    #[test]
    fn the_mask_covers_the_shown_cursor_at_every_scale() {
        // A 20 x 30 block in a 32 x 32 bitmap; the shown size varies.
        for shown in [32, 40, 48, 64, 96, 128] {
            let shape = Shape::new((32, 32), (0, 0), shown, |x, y| x < 20 && y < 30).unwrap();
            let b = shape.mask.bounds().unwrap();
            let covered = ((b.right + 1) * shape.cell, (b.bottom + 1) * shape.cell);
            let wanted = (20 * shown / 32, 30 * shown / 32);
            assert!(
                (covered.0 - wanted.0).abs() <= shape.cell,
                "{shown}: {covered:?}"
            );
            assert!(
                (covered.1 - wanted.1).abs() <= shape.cell,
                "{shown}: {covered:?}"
            );
        }
    }

    #[test]
    fn a_one_pixel_line_stays_connected() {
        for shown in [32, 40, 48, 64, 128] {
            let shape = Shape::new((32, 32), (16, 16), shown, |x, _| x == 16).unwrap();
            let b = shape.mask.bounds().unwrap();
            assert_eq!(b.top, 0);
            assert!(
                (b.top..=b.bottom).all(|y| (b.left..=b.right).any(|x| shape.mask.is_solid(x, y)))
            );
        }
    }

    #[test]
    fn invisible_and_empty_cursors_have_no_shape() {
        assert!(Shape::new((32, 32), (0, 0), 32, |_, _| false).is_none());
        assert!(Shape::new((0, 0), (0, 0), 32, |_, _| true).is_none());
    }

    #[test]
    fn placement_works_on_monitors_left_of_and_above_the_main_one() {
        let shape = Shape::new((32, 32), (4, 2), 64, |_, _| true).unwrap();
        let layout = Layout::new(shape.mask.bounds().unwrap(), shape.cell);
        let main = shape.canvas_position((500, 300), layout);
        let other = shape.canvas_position((500 - 2560, 300 - 1440), layout);
        assert_eq!((main.0 - other.0, main.1 - other.1), (2560, 1440));
        // The cursor image starts at the hotspot offset inside the canvas.
        assert_eq!(main.0 - layout.left * shape.cell, 500 - 8);
        assert_eq!(main.1 - layout.top * shape.cell, 300 - 4);
    }
}
