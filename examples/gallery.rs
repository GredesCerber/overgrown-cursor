//! Draws the README images from the real growth and render code.
//! Usage: cargo run --example gallery -- <output folder>

use overgrown_cursor::growth::{Plan, SHED_SECONDS, Shed};
use overgrown_cursor::render::{ARROW, Canvas, Layout, colors, icon_pixels, sample_arrow};
use std::{env, fs, fs::File, path::Path};

const BACKGROUND: u32 = 0x20262E;

struct Picture {
    width: i32,
    height: i32,
    pixels: Vec<u32>,
}

impl Picture {
    fn new(width: i32, height: i32, color: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![color; (width * height) as usize],
        }
    }

    fn blend(&mut self, canvas: &Canvas, left: i32, top: i32) {
        let (w, h) = canvas.layout.pixels();
        for y in 0..h {
            for x in 0..w {
                let source = canvas.pixels[(y * w + x) as usize];
                let keep = 255 - (source >> 24);
                let (px, py) = (left + x, top + y);
                if keep == 255 || px < 0 || py < 0 || px >= self.width || py >= self.height {
                    continue;
                }
                let target = &mut self.pixels[(py * self.width + px) as usize];
                let mix = |s: u32| {
                    (((source >> s) & 0xFF) + ((*target >> s) & 0xFF) * keep / 255).min(255) << s
                };
                *target = mix(16) | mix(8) | mix(0);
            }
        }
    }

    /// The cursor itself always lies on top, as on a real screen.
    fn arrow(&mut self, left: i32, top: i32, cell: i32) {
        for (row, line) in ARROW.iter().enumerate() {
            for (column, c) in line.bytes().enumerate().filter(|&(_, c)| c != b'.') {
                let color = if c == b'#' { 0x101010 } else { 0xFFFFFF };
                for y in 0..cell {
                    for x in 0..cell {
                        let px = left + column as i32 * cell + x;
                        let py = top + row as i32 * cell + y;
                        if px >= 0 && py >= 0 && px < self.width && py < self.height {
                            self.pixels[(py * self.width + px) as usize] = color;
                        }
                    }
                }
            }
        }
    }

    fn rgb(&self) -> Vec<u8> {
        self.pixels
            .iter()
            .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
            .collect()
    }

    fn save(&self, path: &Path) {
        let mut encoder = png::Encoder::new(
            File::create(path).unwrap(),
            self.width as u32,
            self.height as u32,
        );
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&self.rgb()).unwrap();
    }
}

fn main() {
    let folder = env::args().nth(1).expect("usage: gallery <output folder>");
    let folder = Path::new(&folder);
    fs::create_dir_all(folder).unwrap();
    stages(&folder.join("stages.png"), 4, &[7], &[BACKGROUND]);
    // For choosing and checking the art: many seeds, on dark and light.
    let sheet = folder.join("sheet.png");
    stages(&sheet, 3, &[1, 2, 3, 4], &[BACKGROUND, 0xF5F5F5]);
    animation(&folder.join("overgrown.gif"), 7);
    fs::write(
        folder.join("icon.ico"),
        icon_file(&[16, 24, 32, 48, 64, 256]),
    )
    .unwrap();
}

/// An `.ico` file whose images are PNG.
fn icon_file(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&size| {
            let mut file = Vec::new();
            let mut encoder = png::Encoder::new(&mut file, size, size);
            encoder.set_color(png::ColorType::Rgba);
            let mut writer = encoder.write_header().unwrap();
            let rgba: Vec<u8> = icon_pixels(size as i32)
                .iter()
                .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8])
                .collect();
            writer.write_image_data(&rgba).unwrap();
            writer.finish().unwrap();
            file
        })
        .collect();
    let mut icon = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (&size, image) in sizes.iter().zip(&images) {
        // 256 is written as 0; one plane, 32 bits per pixel.
        icon.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        icon.extend((image.len() as u32).to_le_bytes());
        icon.extend(offset.to_le_bytes());
        offset += image.len() as u32;
    }
    icon.extend(images.concat());
    icon
}

fn stages(path: &Path, cell: i32, seeds: &[u64], backgrounds: &[u32]) {
    let (w, h) = (54 * cell, 62 * cell);
    let rows = (seeds.len() * backgrounds.len()) as i32;
    let mut picture = Picture::new(w * 4, h * rows, 0);
    for (row, (seed, color)) in seeds
        .iter()
        .flat_map(|s| backgrounds.iter().map(move |b| (*s, *b)))
        .enumerate()
    {
        let plan = Plan::new(&sample_arrow(), seed).unwrap();
        for (column, progress) in [0.12, 0.40, 0.65, 1.0].into_iter().enumerate() {
            let mut tile = Picture::new(w, h, color);
            let mut canvas = Canvas::new(Layout::new(plan.bounds, cell));
            canvas.draw_growth(&plan, progress);
            let (x, y) = (20 * cell, 14 * cell);
            let layout = canvas.layout;
            tile.blend(&canvas, x + layout.left * cell, y + layout.top * cell);
            tile.arrow(x, y, cell);
            for ty in 0..h {
                for tx in 0..w {
                    let index = (row as i32 * h + ty) * w * 4 + column as i32 * w + tx;
                    picture.pixels[index as usize] = tile.pixels[(ty * w + tx) as usize];
                }
            }
        }
    }
    picture.save(path);
}

fn animation(path: &Path, seed: u64) {
    let cell = 4;
    let (w, h) = (90 * cell, 84 * cell);
    let (x, y) = (34 * cell, 16 * cell);
    let plan = Plan::new(&sample_arrow(), seed).unwrap();
    let mut canvas = Canvas::new(Layout::new(plan.bounds, cell));
    let (left, top) = (x + canvas.layout.left * cell, y + canvas.layout.top * cell);
    let mut encoder =
        gif::Encoder::new(File::create(path).unwrap(), w as u16, h as u16, &[]).unwrap();
    encoder.set_repeat(gif::Repeat::Infinite).unwrap();
    let mut frame = |canvas: Option<&Canvas>, (cx, cy): (i32, i32), hundredths: u16| {
        let mut picture = Picture::new(w, h, BACKGROUND);
        if let Some(canvas) = canvas {
            picture.blend(canvas, left, top);
        }
        picture.arrow(cx, cy, cell);
        let mut f = gif::Frame::from_rgb_speed(w as u16, h as u16, &picture.rgb(), 10);
        f.delay = hundredths;
        encoder.write_frame(&f).unwrap();
    };

    frame(None, (x, y), 60);
    for step in 0..=32 {
        canvas.draw_growth(&plan, step as f32 / 32.0);
        frame(Some(&canvas), (x, y), 9);
    }
    frame(Some(&canvas), (x, y), 110);
    let colors = colors(&plan.pieces);
    let mut shed = Shed::new(&plan.pieces, plan.bounds, seed);
    let frames = (SHED_SECONDS / 0.04) as i32;
    // The hand jerks the mouse away and then brings it back.
    let away = |i: i32| {
        let t = (i as f32 / 5.0).min(1.0);
        let back = ((i - frames + 8) as f32 / 8.0).clamp(0.0, 1.0);
        let reach = t * (1.0 - back * back * (3.0 - 2.0 * back));
        (x + (150.0 * reach) as i32, y - (30.0 * reach) as i32)
    };
    for i in 1..=frames {
        shed.advance(0.04);
        canvas.draw_shed(&shed, &colors);
        frame(Some(&canvas), away(i), 4);
    }
    frame(None, (x, y), 40);
}
