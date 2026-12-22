//! What grows on the cursor, when, and how it falls off. No drawing and no Win32 here:
//! time, cursor shape and randomness all come in as arguments, so it is fully testable.
//!
//! Coordinates are "cells": one cell is one art pixel. (0, 0) is the top-left cell of the
//! cursor image.

use std::collections::{HashMap, HashSet, VecDeque};

/// Full growth takes this many start delays after the first speck appears.
const GROWTH_DELAYS: u64 = 4;
/// Growth is shown in this many small steps, so an overgrown cursor is rarely redrawn.
const GROWTH_STEPS: u64 = 64;
/// How long shedding lasts.
pub const SHED_SECONDS: f32 = 1.5;

/// A small deterministic generator (SplitMix64).
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in `0.0..1.0`.
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

type Cell = (i32, i32);
const SIDES: [Cell; 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// The solid part of a cursor image, one flag per cell.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Mask {
    width: i32,
    height: i32,
    solid: Vec<bool>,
}

/// An inclusive rectangle of cells.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Mask {
    pub fn from_fn(width: i32, height: i32, mut solid: impl FnMut(i32, i32) -> bool) -> Self {
        let mut cells = Vec::with_capacity((width.max(0) * height.max(0)) as usize);
        for y in 0..height {
            for x in 0..width {
                cells.push(solid(x, y));
            }
        }
        Self {
            width,
            height,
            solid: cells,
        }
    }

    pub fn is_solid(&self, x: i32, y: i32) -> bool {
        x >= 0
            && y >= 0
            && x < self.width
            && y < self.height
            && self.solid[(y * self.width + x) as usize]
    }

    fn cells(&self) -> impl Iterator<Item = Cell> + '_ {
        (0..self.height)
            .flat_map(move |y| (0..self.width).map(move |x| (x, y)))
            .filter(|&(x, y)| self.is_solid(x, y))
    }

    /// The box around the solid cells, or `None` for an invisible cursor.
    pub fn bounds(&self) -> Option<Bounds> {
        self.cells().fold(None, |b, (x, y)| {
            let b = b.unwrap_or(Bounds {
                left: x,
                top: y,
                right: x,
                bottom: y,
            });
            Some(Bounds {
                left: b.left.min(x),
                top: b.top.min(y),
                right: b.right.max(x),
                bottom: b.bottom.max(y),
            })
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Web,
    Strand,
    Leaf,
    Moss,
    Flower,
    Spider,
    SpiderEye,
}

/// One cell of growth. It is visible once progress reaches `birth`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Piece {
    pub x: i32,
    pub y: i32,
    pub kind: Kind,
    pub birth: f32,
}

/// Everything that will grow on one cursor, sorted by birth.
#[derive(Clone, Debug)]
pub struct Plan {
    pub pieces: Vec<Piece>,
    pub bounds: Bounds,
}

/// The stage (1 to 4) for a progress between 0 and 1.
pub fn stage(progress: f32) -> u8 {
    1 + (progress.clamp(0.0, 1.0) * 4.0).min(3.0) as u8
}

impl Plan {
    /// Decide what grows on `mask`. `None` when there is no visible cursor to grow on.
    pub fn new(mask: &Mask, seed: u64) -> Option<Self> {
        let bounds = mask.bounds()?;
        let mut rng = Rng::new(seed);
        let mut pieces = moss(mask, &mut rng);
        let mossy: HashSet<Cell> = pieces.iter().map(|p| (p.x, p.y)).collect();
        webs(mask, &mut rng, &mut pieces);
        hanging(mask, &mossy, bounds, &mut rng, &mut pieces);
        pieces.sort_by(|a, b| a.birth.total_cmp(&b.birth));
        Some(Self { pieces, bounds })
    }

    pub fn visible(&self, progress: f32) -> &[Piece] {
        let count = self.pieces.partition_point(|p| p.birth <= progress);
        &self.pieces[..count]
    }
}

/// Moss starts as a few specks on the outline and spreads outward in random patches.
fn moss(mask: &Mask, rng: &mut Rng) -> Vec<Piece> {
    let mut depth: HashMap<Cell, i32> = HashMap::new();
    let mut queue: VecDeque<(Cell, i32)> = mask.cells().map(|c| (c, 0)).collect();
    while let Some(((x, y), d)) = queue.pop_front() {
        for (dx, dy) in SIDES {
            let next = (x + dx, y + dy);
            if d < 6 && !mask.is_solid(next.0, next.1) && !depth.contains_key(&next) {
                depth.insert(next, d + 1);
                queue.push_back((next, d + 1));
            }
        }
    }
    let mut outline: Vec<Cell> = depth
        .iter()
        .filter(|&(_, &d)| d == 1)
        .map(|(&c, _)| c)
        .collect();
    outline.sort_unstable();
    let target = (outline.len() * 5).clamp(40, 700);

    let mut grown: HashSet<Cell> = HashSet::new();
    let mut order: Vec<Cell> = Vec::new();
    let mut frontier: Vec<Cell> = Vec::new();
    for _ in 0..7 {
        // Of a few candidates, prefer the one farthest from the other specks.
        let seed = (0..5)
            .map(|_| outline[rng.below(outline.len())])
            .max_by_key(|&(x, y)| {
                order
                    .iter()
                    .map(|&(ox, oy)| (ox - x).abs() + (oy - y).abs())
                    .min()
                    .unwrap_or(0)
            });
        if let Some(cell) = seed.filter(|c| grown.insert(*c)) {
            order.push(cell);
            frontier.push(cell);
        }
    }
    let specks = order.len();
    while order.len() < target && !frontier.is_empty() {
        let index = rng.below(frontier.len());
        let (x, y) = frontier[index];
        let open: Vec<Cell> = SIDES
            .iter()
            .map(|&(dx, dy)| (x + dx, y + dy))
            .filter(|c| !grown.contains(c) && (depth.contains_key(c) || inner_edge(mask, *c)))
            .collect();
        if open.is_empty() {
            frontier.swap_remove(index);
            continue;
        }
        let next = open[rng.below(open.len())];
        let chance = match depth.get(&next).copied().unwrap_or(0) {
            0 | 1 => 1.0,
            2 => 0.8,
            3 => 0.5,
            4 => 0.25,
            5 => 0.1,
            _ => 0.03,
        };
        // Moss likes to sit on top of things.
        let chance = if next.1 > y { chance * 0.7 } else { chance };
        if rng.unit() < chance {
            grown.insert(next);
            order.push(next);
            frontier.push(next);
        }
    }

    let total = order.len() as f32;
    order
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| {
            let flower = i > order.len() * 2 / 3 && rng.unit() < 0.05 && !mask.is_solid(x, y);
            Piece {
                x,
                y,
                kind: if flower { Kind::Flower } else { Kind::Moss },
                birth: if i < specks {
                    i as f32 * 0.02
                } else {
                    ((i + 1) as f32 / total).powf(0.65)
                },
            }
        })
        .collect()
}

/// A solid cell on the very edge: moss there is hidden by the cursor until it falls off.
fn inner_edge(mask: &Mask, (x, y): Cell) -> bool {
    mask.is_solid(x, y) && SIDES.iter().any(|&(dx, dy)| !mask.is_solid(x + dx, y + dy))
}

/// Cobwebs span the two most sheltered corners of the outline.
fn webs(mask: &Mask, rng: &mut Rng, pieces: &mut Vec<Piece>) {
    const REACH: i32 = 7;
    // Every outside cell touching the cursor, with how much cursor is near and where it is.
    let mut corners: Vec<(i32, Cell, f32)> = Vec::new();
    let solid: Vec<Cell> = mask.cells().collect();
    let mut seen = HashSet::new();
    for &(sx, sy) in &solid {
        for (dx, dy) in SIDES {
            let (x, y) = (sx + dx, sy + dy);
            if mask.is_solid(x, y) || !seen.insert((x, y)) {
                continue;
            }
            let (mut near, mut mx, mut my) = (0, 0, 0);
            for &(ox, oy) in &solid {
                let (vx, vy) = (ox - x, oy - y);
                if vx * vx + vy * vy <= REACH * REACH {
                    near += 1;
                    mx += vx;
                    my += vy;
                }
            }
            corners.push((near, (x, y), (-my as f32).atan2(-mx as f32)));
        }
    }
    corners.sort_by_key(|&(near, cell, _)| (-near, cell));
    let Some(&first) = corners.first() else {
        return;
    };
    let second = corners.iter().copied().find(|&(_, (x, y), angle)| {
        let (dx, dy) = (x - first.1.0, y - first.1.1);
        dx * dx + dy * dy > 64 && (angle - first.2).cos() < 0.3
    });

    let mut taken: HashSet<Cell> = HashSet::new();
    for (index, (_, hub, angle)) in [Some(first), second].into_iter().flatten().enumerate() {
        let start = 0.27 + 0.27 * index as f32;
        let radius = rng.range(15.0, 17.0);
        let spokes: Vec<(f32, f32)> = (0..5)
            .map(|i| {
                let spread = (i as f32 - 2.0) * 0.44 + rng.range(-0.07, 0.07);
                (angle + spread, radius * rng.range(0.85, 1.1))
            })
            .collect();
        let point = |(a, r): (f32, f32), part: f32| {
            (
                hub.0 as f32 + a.cos() * r * part,
                hub.1 as f32 + a.sin() * r * part,
            )
        };
        let mut thread = |from: (f32, f32), to: (f32, f32), birth: f32| {
            let steps = (to.0 - from.0).abs().max((to.1 - from.1).abs()).ceil() as i32;
            for s in 0..=steps {
                let t = s as f32 / steps.max(1) as f32;
                let cell = (
                    (from.0 + (to.0 - from.0) * t).round() as i32,
                    (from.1 + (to.1 - from.1) * t).round() as i32,
                );
                if !mask.is_solid(cell.0, cell.1) && taken.insert(cell) {
                    pieces.push(Piece {
                        x: cell.0,
                        y: cell.1,
                        kind: Kind::Web,
                        birth: birth + t * 0.03,
                    });
                }
            }
        };
        for (i, &spoke) in spokes.iter().enumerate() {
            thread(
                point(spoke, 0.0),
                point(spoke, 1.0),
                start + i as f32 * 0.03,
            );
        }
        for (ring, part) in [0.5f32, 0.85].into_iter().enumerate() {
            for (i, pair) in spokes.windows(2).enumerate() {
                let (a, b) = (point(pair[0], part), point(pair[1], part));
                // Threads between the spokes sag toward the hub.
                let middle = (
                    (a.0 + b.0) / 2.0 * 0.86 + hub.0 as f32 * 0.14,
                    (a.1 + b.1) / 2.0 * 0.86 + hub.1 as f32 * 0.14,
                );
                let birth = start + 0.15 + ring as f32 * 0.04 + i as f32 * 0.01;
                thread(a, middle, birth);
                thread(middle, b, birth + 0.005);
            }
        }
    }
}

/// Strands of moss and one spider hang from the underside.
fn hanging(
    mask: &Mask,
    mossy: &HashSet<Cell>,
    bounds: Bounds,
    rng: &mut Rng,
    pieces: &mut Vec<Piece>,
) {
    let mut undersides: Vec<Cell> = (bounds.left - 5..=bounds.right + 5)
        .filter_map(|x| {
            (bounds.top - 6..=bounds.bottom + 6)
                .rev()
                .find(|&y| mossy.contains(&(x, y)) && !mask.is_solid(x, y))
                .map(|y| (x, y))
        })
        .collect();
    // The spider takes the lowest place that is not at the very side.
    let spider = undersides
        .iter()
        .copied()
        .filter(|&(x, _)| x > bounds.left && x < bounds.right)
        .max_by_key(|&(x, y)| (y, x));

    let mut used: Vec<i32> = spider.iter().map(|s| s.0).collect();
    for i in 0..6 {
        if undersides.is_empty() {
            break;
        }
        let (x, y) = undersides.swap_remove(rng.below(undersides.len()));
        if used.iter().any(|u| (u - x).abs() < 3) {
            continue;
        }
        used.push(x);
        let length = 4 + rng.below(7) as i32;
        let start = 0.55 + i as f32 * 0.04;
        for step in 1..=length {
            let birth = (start + step as f32 * 0.03).min(0.98);
            let mut add = |x, kind| {
                pieces.push(Piece {
                    x,
                    y: y + step,
                    kind,
                    birth,
                })
            };
            add(x, Kind::Strand);
            if step % 2 == 0 && step < length {
                add(x + if step % 4 == 0 { 1 } else { -1 }, Kind::Leaf);
            }
        }
    }

    if let Some((x, y)) = spider {
        let length = 9;
        for step in 1..=length {
            pieces.push(Piece {
                x,
                y: y + step,
                kind: Kind::Web,
                birth: 0.80 + step as f32 * 0.012,
            });
        }
        const SPIDER: [&str; 5] = ["#.###.#", ".#####.", "##o#o##", ".#####.", "#.#.#.#"];
        for (row, line) in SPIDER.iter().enumerate() {
            for (column, c) in line.chars().enumerate().filter(|&(_, c)| c != '.') {
                pieces.push(Piece {
                    x: x - 3 + column as i32,
                    y: y + length + 1 + row as i32,
                    kind: if c == 'o' {
                        Kind::SpiderEye
                    } else {
                        Kind::Spider
                    },
                    birth: 0.93,
                });
            }
        }
    }
}

/// One falling piece. Position and speed are in cells and seconds.
#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub x: f32,
    pub y: f32,
    /// Index of the piece in the slice passed to [`Shed::new`].
    pub piece: usize,
    vx: f32,
    vy: f32,
    gravity: f32,
    wait: f32,
    floor: f32,
}

/// Everything falling off the cursor.
#[derive(Clone, Debug)]
pub struct Shed {
    pub particles: Vec<Particle>,
    age: f32,
}

/// How far below the cursor the pieces land.
pub const FALL_CELLS: i32 = 46;

impl Shed {
    pub fn new(pieces: &[Piece], bounds: Bounds, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let floor = bounds.bottom + FALL_CELLS;
        let is_spider = |p: &Piece| matches!(p.kind, Kind::Spider | Kind::SpiderEye);
        let feet = pieces.iter().filter(|p| is_spider(p)).map(|p| p.y).max();
        let particles = pieces
            .iter()
            .enumerate()
            .map(|(piece, p)| {
                let (vx, vy, gravity, wait) = match p.kind {
                    // The spider falls in one piece.
                    Kind::Spider | Kind::SpiderEye => (5.0, -16.0, 110.0, 0.0),
                    Kind::Web => (
                        rng.range(-7.0, 7.0),
                        rng.range(-3.0, 3.0),
                        rng.range(30.0, 55.0),
                        rng.range(0.0, 0.1),
                    ),
                    _ => (
                        rng.range(-9.0, 9.0),
                        rng.range(-16.0, 2.0),
                        rng.range(95.0, 135.0),
                        rng.range(0.0, 0.18),
                    ),
                };
                Particle {
                    x: p.x as f32,
                    y: p.y as f32,
                    piece,
                    vx,
                    vy,
                    gravity,
                    wait,
                    // The spider lands on its feet instead of being flattened.
                    floor: match feet {
                        Some(feet) if is_spider(p) => floor - (feet - p.y),
                        _ => floor,
                    } as f32,
                }
            })
            .collect();
        Self {
            particles,
            age: 0.0,
        }
    }

    /// Advance by `seconds`; the result does not depend on the frame rate.
    pub fn advance(&mut self, seconds: f32) {
        const STEP: f32 = 1.0 / 240.0;
        let target = (self.age + seconds).min(SHED_SECONDS);
        while self.age + STEP * 0.5 < target {
            self.age += STEP;
            for p in &mut self.particles {
                if self.age < p.wait {
                    continue;
                }
                p.vy += p.gravity * STEP;
                p.x += p.vx * STEP;
                p.y += p.vy * STEP;
                if p.y > p.floor {
                    p.y = p.floor;
                    p.vy *= -0.28;
                    p.vx *= 0.6;
                }
            }
        }
    }

    pub fn done(&self) -> bool {
        self.age + 1.0 / 240.0 >= SHED_SECONDS
    }

    /// 1 while falling, then fading to 0.
    pub fn opacity(&self) -> f32 {
        ((SHED_SECONDS - self.age) / 0.45).clamp(0.0, 1.0)
    }
}

/// Decides from cursor positions and the time when to start growing.
#[derive(Clone, Debug)]
pub struct Idle {
    delay_ms: u64,
    since: u64,
    anchor: Cell,
}

impl Idle {
    pub fn new(delay_ms: u64, now: u64, position: Cell) -> Self {
        Self {
            delay_ms: delay_ms.max(1),
            since: now,
            anchor: position,
        }
    }

    /// Where the cursor has been resting.
    pub fn anchor(&self) -> Cell {
        self.anchor
    }

    pub fn set_delay(&mut self, delay_ms: u64, now: u64) {
        self.delay_ms = delay_ms.max(1);
        self.since = now;
    }

    pub fn restart(&mut self, now: u64, position: Cell) {
        self.since = now;
        self.anchor = position;
    }

    /// True if the cursor really moved: sensor jitter up to `tolerance` pixels is ignored.
    pub fn observe(&mut self, now: u64, position: Cell, tolerance: i32) -> bool {
        let moved = (position.0 - self.anchor.0).abs() > tolerance
            || (position.1 - self.anchor.1).abs() > tolerance;
        if moved {
            self.restart(now, position);
        }
        moved
    }

    /// Growth from 0 to 1 in small steps, or `None` before the start delay has passed.
    pub fn progress(&self, now: u64) -> Option<f32> {
        let growing = now.saturating_sub(self.since).checked_sub(self.delay_ms)?;
        let full = self.delay_ms * GROWTH_DELAYS;
        let step = (growing * GROWTH_STEPS / full).min(GROWTH_STEPS);
        Some(step as f32 / GROWTH_STEPS as f32)
    }

    /// Milliseconds until growth starts (0 if it already has).
    pub fn until_start(&self, now: u64) -> u64 {
        (self.since + self.delay_ms).saturating_sub(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::sample_arrow;

    #[test]
    fn starts_only_after_the_delay_and_finishes() {
        let idle = Idle::new(60_000, 1_000, (5, 5));
        assert_eq!(idle.progress(60_999), None);
        assert_eq!(idle.progress(61_000), Some(0.0));
        assert_eq!(idle.progress(61_000 + 240_000), Some(1.0));
        assert_eq!(idle.progress(u64::MAX / 1_000), Some(1.0));
        assert_eq!(idle.until_start(31_000), 30_000);
    }

    #[test]
    fn jitter_is_ignored_and_movement_restarts() {
        let mut idle = Idle::new(1_000, 0, (-1500, 40));
        for now in 0..50 {
            assert!(!idle.observe(now, (-1500 + (now % 3) as i32, 41), 3));
        }
        assert!(idle.progress(1_000).is_some());
        assert!(idle.observe(1_100, (-1496, 40), 3));
        assert_eq!(idle.progress(1_200), None);
        assert_eq!(idle.anchor(), (-1496, 40));
    }

    #[test]
    fn four_stages_each_add_something() {
        assert_eq!([0.0, 0.3, 0.5, 0.75, 1.0].map(stage), [1, 2, 3, 4, 4]);
        for seed in 0..50 {
            let plan = Plan::new(&sample_arrow(), seed).unwrap();
            let counts = [0.0, 0.25, 0.5, 0.75, 1.0].map(|p| plan.visible(p).len());
            assert!(counts.is_sorted_by(|a, b| a < b), "seed {seed}: {counts:?}");
            assert_eq!(
                counts[4],
                plan.pieces.len(),
                "seed {seed}: something never grows"
            );
            let has = |p: f32, kind| plan.visible(p).iter().any(|x| x.kind == kind);
            assert!(!has(0.24, Kind::Web) && has(0.5, Kind::Web));
            assert!(!has(0.9, Kind::Spider) && has(1.0, Kind::Spider));
        }
    }

    #[test]
    fn odd_cursor_shapes_do_not_break_growth() {
        assert!(Plan::new(&Mask::from_fn(32, 32, |_, _| false), 1).is_none());
        assert!(Plan::new(&Mask::from_fn(0, 0, |_, _| true), 1).is_none());
        for seed in 0..30 {
            for mask in [
                Mask::from_fn(1, 1, |_, _| true),
                Mask::from_fn(32, 32, |x, _| x == 16),
                Mask::from_fn(64, 64, |_, _| true),
                Mask::from_fn(32, 32, |x, y| x == 16 || y == 16),
            ] {
                let plan = Plan::new(&mask, seed).unwrap();
                assert!(plan.visible(1.0).len() >= 40);
            }
        }
    }

    #[test]
    fn the_same_seed_grows_the_same() {
        let grow = |seed| Plan::new(&sample_arrow(), seed).unwrap().pieces;
        assert_eq!(grow(7), grow(7));
        assert_ne!(grow(7), grow(8));
    }

    #[test]
    fn shedding_falls_ends_and_ignores_frame_rate() {
        let plan = Plan::new(&sample_arrow(), 3).unwrap();
        let start = Shed::new(&plan.pieces, plan.bounds, 9);
        let (mut smooth, mut choppy) = (start.clone(), start.clone());
        for _ in 0..120 {
            smooth.advance(1.0 / 120.0);
        }
        for _ in 0..10 {
            choppy.advance(0.1);
        }
        for (a, b) in smooth.particles.iter().zip(&choppy.particles) {
            assert!((a.y - b.y).abs() < 1.5 && (a.x - b.x).abs() < 0.5);
        }
        let average =
            |s: &Shed| s.particles.iter().map(|p| p.y).sum::<f32>() / s.particles.len() as f32;
        assert!(average(&smooth) > average(&start) + 20.0);
        choppy.advance(10.0);
        assert!(choppy.done() && choppy.opacity() < 0.05);
    }
}
