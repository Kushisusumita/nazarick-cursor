//! Vector effects drawn with tiny-skia straight into the window surface.
//! The surface is BGRA, so red and blue are swapped once, where colours and sprites enter.
use crate::atlas::Failure;
use std::{f32::consts::{PI, TAU}, path::Path};
use tiny_skia::*;

type Rgb = [u8; 3];
const GOLD: Rgb = [255, 187, 67];
const RED: Rgb = [255, 36, 16];
const WHITE: Rgb = [255, 249, 198];
const WINE: Rgb = [125, 6, 17];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spell { Strike, Double, Reverse, Pulse, Charged, Drop }
impl Spell {
    pub fn duration(self) -> f64 {
        match self { Spell::Double => 0.94, Spell::Charged => 0.86, Spell::Reverse => 0.60, Spell::Drop => 0.41, Spell::Pulse => 0.56, Spell::Strike => 0.68 }
    }
    pub fn bound(self) -> i32 {
        match self { Spell::Double => 177, Spell::Charged => 153, Spell::Drop => 67, Spell::Reverse => 100, Spell::Pulse => 91, Spell::Strike => 127 }
    }
}
#[derive(Clone, Copy)]
pub struct Sample { pub x: i32, pub y: i32, pub time: f64 }

fn sat(v: f32) -> f32 { v.clamp(0.0, 1.0) }
fn ease(u: f32) -> f32 { let u = 1.0 - sat(u); 1.0 - u * u * u }
fn polar(r: f32, a: f32) -> (f32, f32) { (a.cos() * r, a.sin() * r) }

/// Drawing target. Effect units are 96-dpi pixels around the origin (ox, oy).
pub struct Canvas<'a> { map: PixmapMut<'a>, scale: f32, ox: f32, oy: f32 }
impl<'a> Canvas<'a> {
    pub fn new(bytes: &'a mut [u8], w: usize, h: usize, scale: f32, ox: f32, oy: f32) -> Option<Canvas<'a>> {
        Some(Canvas { map: PixmapMut::from_bytes(bytes, w as u32, h as u32)?, scale, ox, oy })
    }
    fn view(&self) -> Transform { Transform::from_row(self.scale, 0.0, 0.0, self.scale, self.ox, self.oy) }
    fn paint(c: Rgb, alpha: f32) -> Paint<'static> {
        let mut p = Paint::default();
        p.set_color_rgba8(c[2], c[1], c[0], (sat(alpha) * 255.0) as u8);
        p
    }
    fn polygon(&mut self, points: &[(f32, f32)], c: Rgb, alpha: f32) {
        let mut b = PathBuilder::with_capacity(points.len() + 1, points.len() + 1);
        for (i, &(x, y)) in points.iter().enumerate() { if i == 0 { b.move_to(x, y) } else { b.line_to(x, y) } }
        b.close();
        if let Some(path) = b.finish() { self.map.fill_path(&path, &Self::paint(c, alpha), FillRule::Winding, self.view(), None); }
    }
    fn arc(&mut self, r: f32, start: f32, sweep: f32, weight: f32, c: Rgb, alpha: f32) {
        if r <= 0.0 || alpha <= 0.001 { return; }
        let n = (sweep.abs() / 45.0).ceil().max(1.0);
        let step = sweep.to_radians() / n;
        let k = 4.0 / 3.0 * (step / 4.0).tan() * r;
        let mut a = start.to_radians();
        let mut b = PathBuilder::new();
        let p = polar(r, a);
        b.move_to(p.0, p.1);
        for _ in 0..n as i32 {
            let (s0, c0, s1, c1) = (a.sin(), a.cos(), (a + step).sin(), (a + step).cos());
            b.cubic_to(r * c0 - k * s0, r * s0 + k * c0, r * c1 + k * s1, r * s1 - k * c1, r * c1, r * s1);
            a += step;
        }
        if sweep.abs() >= 360.0 { b.close(); }
        let stroke = Stroke { width: weight, ..Stroke::default() };
        if let Some(path) = b.finish() { self.map.stroke_path(&path, &Self::paint(c, alpha), &stroke, self.view(), None); }
    }
    fn line(&mut self, a: (f32, f32), b: (f32, f32), weight: f32, c: Rgb, alpha: f32) {
        if alpha <= 0.002 { return; }
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = (dx * dx + dy * dy).sqrt();
        if l < 1e-4 { return; }
        let (nx, ny) = (-dy / l * weight / 2.0, dx / l * weight / 2.0);
        self.polygon(&[(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)], c, alpha);
    }
    /// Soft orange light, computed per pixel so small sparkles stay smooth.
    fn glow(&mut self, x: f32, y: f32, radius: f32, alpha: f32) {
        if alpha <= 0.001 || radius < 1.0 { return; }
        let (cx, cy, r) = (self.ox + x * self.scale, self.oy + y * self.scale, radius * self.scale);
        let (w, h) = (self.map.width() as i32, self.map.height() as i32);
        let (x0, x1) = (((cx - r) as i32).max(0), ((cx + r) as i32 + 1).min(w));
        let (y0, y1) = (((cy - r) as i32).max(0), ((cy + r) as i32 + 1).min(h));
        if x0 >= x1 { return; }
        let peak = sat(alpha) * 252.0 / 255.0;
        let data = self.map.data_mut();
        for py in y0..y1 {
            let dy = (py as f32 + 0.5 - cy) / r;
            let row = (py * w) as usize * 4;
            for (i, p) in data[row + x0 as usize * 4..row + x1 as usize * 4].chunks_exact_mut(4).enumerate() {
                let dx = ((x0 + i as i32) as f32 + 0.5 - cx) / r;
                let d = dx * dx + dy * dy;
                if d >= 1.0 { continue; }
                let f = 1.0 - d.sqrt();
                let a = peak * f * f;
                let keep = 1.0 - a;
                for (v, s) in p.iter_mut().zip([14.0 + 22.0 * f, 20.0 + 108.0 * f * f, 255.0, 255.0]) {
                    *v = (s * a + *v as f32 * keep + 0.5) as u8;
                }
            }
        }
    }
    fn sprite(&mut self, sprite: &Pixmap, radius: f32, alpha: f32, degrees: f32) {
        if alpha <= 0.001 || radius < 1.0 { return; }
        let half = sprite.width() as f32 / 2.0;
        let t = self.view().pre_concat(Transform::from_rotate(degrees)).pre_scale(radius / half, radius / half).pre_translate(-half, -half);
        let paint = PixmapPaint { opacity: sat(alpha), blend_mode: BlendMode::SourceOver, quality: FilterQuality::Bilinear };
        self.map.draw_pixmap(0, 0, sprite.as_ref(), &paint, t, None);
    }
    fn shine(&mut self, x: f32, y: f32, size: f32, alpha: f32) {
        if alpha <= 0.001 || size <= 0.1 { return; }
        self.glow(x, y, size * 1.75, alpha);
        let (a, s) = (0.19 * size, 0.68 * size);
        self.polygon(&[(x, y - size), (x + a, y - a), (x + s, y), (x + a, y + a), (x, y + size), (x - a, y + a), (x - s, y), (x - a, y - a)], WHITE, alpha);
    }
    /// Photographic flash: white-hot core, falling light, uneven fine rays and two soft
    /// diffraction streaks. Colour follows brightness, from deep red to white.
    fn flare(&mut self, radius: f32, alpha: f32, seed: f32, tilt: f32) {
        if alpha <= 0.004 || radius < 2.0 { return; }
        let r = radius * self.scale;
        let reach = r * 2.4;
        const STEPS: usize = 720;
        let mut rays = [0f32; STEPS];
        for i in 0..26 {
            let n = i as f32;
            let (at, power) = ((n * 2.39996 + seed + 0.35 * (n * 5.1).sin()).rem_euclid(TAU), 0.5 + 0.5 * (n * 12.99 + 1.7).sin());
            let (mid, wide) = ((at / TAU * STEPS as f32) as i32, 1.6 + 3.2 * (0.5 + 0.5 * (n * 7.7).cos()));
            for k in -14..=14i32 {
                let slot = &mut rays[(mid + k).rem_euclid(STEPS as i32) as usize];
                *slot = slot.max((0.12 + 0.88 * power * power) * (-(k as f32 / wide).powi(2)).exp());
            }
        }
        let (w, h) = (self.map.width() as i32, self.map.height() as i32);
        let (x0, x1) = (((self.ox - reach) as i32).max(0), ((self.ox + reach) as i32 + 1).min(w));
        let (y0, y1) = (((self.oy - reach) as i32).max(0), ((self.oy + reach) as i32 + 1).min(h));
        if x0 >= x1 { return; }
        let (ts, tc) = tilt.sin_cos();
        let (thin, power) = (0.018 + 0.45 / r, sat(alpha).powf(1.35));
        let (ox, oy) = (self.ox, self.oy);
        let data = self.map.data_mut();
        for py in y0..y1 {
            let y = (py as f32 + 0.5 - oy) / r;
            let row = (py * w) as usize * 4;
            for (i, p) in data[row + x0 as usize * 4..row + x1 as usize * 4].chunks_exact_mut(4).enumerate() {
                let x = ((x0 + i as i32) as f32 + 0.5 - ox) / r;
                let d = (x * x + y * y).sqrt();
                if d >= 2.4 { continue; }
                let turn = (y.atan2(x) / TAU + 1.0) * STEPS as f32;
                let (a, b) = (rays[turn as usize % STEPS], rays[(turn as usize + 1) % STEPS]);
                let ray = a + (b - a) * turn.fract();
                let (u, v) = ((x * tc + y * ts).abs(), (y * tc - x * ts).abs());
                let streak = |along: f32, across: f32, length: f32| {
                    let t = 1.0 - along / length;
                    if t <= 0.0 { 0.0 } else { t * t * (-across / (thin * (0.35 + 0.65 * t))).exp() }
                };
                let edge = 1.0 - d / 2.4;
                // Fading lowers the light itself, so the flash cools down to embers instead of turning grey.
                let light = power * edge.min(0.5) * 2.0 * (3.4 * (-(d / 0.15).powi(2)).exp() + 0.95 * (-d / 0.2).exp() + 0.13 * (-(d / 0.8).powi(2)).exp()
                    + 0.62 * ray * (-d / 0.42).exp() + 1.25 * streak(u, v, 2.3) + 0.8 * streak(v, u, 1.5));
                let a = 1.0 - (-1.7 * light).exp();
                let (hot, warm) = (sat((light - 0.55) / 1.1), sat(light / 0.6));
                let keep = 1.0 - a;
                for (o, s) in p.iter_mut().zip([12.0 + 42.0 * warm + 176.0 * hot, 40.0 + 140.0 * warm + 68.0 * hot, 255.0, 255.0]) {
                    *o = (s * a + *o as f32 * keep + 0.5) as u8;
                }
            }
        }
    }
    /// A ray of light through the origin that is widest in the middle and dissolves at both ends.
    fn beam(&mut self, tip: (f32, f32), weight: f32, c: Rgb, alpha: f32) {
        let l = (tip.0 * tip.0 + tip.1 * tip.1).sqrt();
        if alpha <= 0.004 || l < 1.0 { return; }
        let (nx, ny) = (-tip.1 / l * weight / 2.0, tip.0 / l * weight / 2.0);
        let tone = |k: f32| Color::from_rgba8(c[2], c[1], c[0], (sat(alpha * k) * 255.0) as u8);
        let stops = [(0.0, 0.0), (0.2, 0.1), (0.38, 0.5), (0.5, 1.0), (0.62, 0.5), (0.8, 0.1), (1.0, 0.0)].map(|(at, k)| GradientStop::new(at, tone(k)));
        let Some(shader) = LinearGradient::new(Point::from_xy(-tip.0, -tip.1), Point::from_xy(tip.0, tip.1), stops.to_vec(), SpreadMode::Pad, Transform::identity()) else { return };
        let mut b = PathBuilder::new();
        b.move_to(-tip.0, -tip.1);
        b.quad_to(-tip.0 * 0.2 + nx * 0.7, -tip.1 * 0.2 + ny * 0.7, nx, ny);
        b.quad_to(tip.0 * 0.2 + nx * 0.7, tip.1 * 0.2 + ny * 0.7, tip.0, tip.1);
        b.quad_to(tip.0 * 0.2 - nx * 0.7, tip.1 * 0.2 - ny * 0.7, -nx, -ny);
        b.quad_to(-tip.0 * 0.2 - nx * 0.7, -tip.1 * 0.2 - ny * 0.7, -tip.0, -tip.1);
        b.close();
        let paint = Paint { shader, anti_alias: true, ..Paint::default() };
        if let Some(path) = b.finish() { self.map.fill_path(&path, &paint, FillRule::Winding, self.view(), None); }
    }
    /// A cut ruby or gold sliver, with different colours on the two bevels.
    fn facet(&mut self, x: f32, y: f32, size: f32, angle: f32, alpha: f32, gold: bool) {
        if size < 0.28 || alpha < 0.02 { return; }
        let (dx, dy) = polar(size, angle);
        let (tip, foot) = ((x + dx, y + dy), (x - dx, y - dy));
        let (left, right) = ((x + dy * 0.48, y - dx * 0.48), (x - dy * 0.48, y + dx * 0.48));
        self.glow(x, y, 2.12 * size, 0.72 * alpha);
        self.polygon(&[tip, left, foot], if gold { WHITE } else { [255, 132, 96] }, alpha);
        self.polygon(&[tip, right, foot], if gold { GOLD } else { [240, 4, 28] }, alpha);
        self.line(left, tip, 0.85, if gold { WHITE } else { [255, 219, 145] }, alpha);
    }
}

/// Loads an RGBA picture and reduces it by exact area averaging.
fn picture(path: &Path, sizes: &[usize]) -> Result<Vec<Pixmap>, Failure> {
    let mut decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path)?));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info()?;
    let mut data = vec![0; reader.output_buffer_size().ok_or("seal.png is too large")?];
    let info = reader.next_frame(&mut data)?;
    if info.color_type != png::ColorType::Rgba { return Err("seal.png must be an RGBA picture".into()); }
    let (w, h) = (info.width as usize, info.height as usize);
    let spans = |n: usize, size: usize| -> Vec<Vec<(usize, f32)>> {
        (0..size).map(|i| {
            let (a, b) = (i as f32 * n as f32 / size as f32, (i + 1) as f32 * n as f32 / size as f32);
            (a as usize..(b.ceil() as usize).min(n)).map(|k| (k, (b.min(k as f32 + 1.0) - a.max(k as f32)).max(0.0) / (b - a))).collect()
        }).collect()
    };
    sizes.iter().map(|&size| {
        let (xs, ys) = (spans(w, size), spans(h, size));
        let mut out = Pixmap::new(size as u32, size as u32).ok_or("no memory")?;
        for (y, rows) in ys.iter().enumerate() {
            for (x, columns) in xs.iter().enumerate() {
                let mut sum = [0f32; 4];
                for &(j, v) in rows { for &(i, u) in columns {
                    let p = &data[(j * w + i) * 4..][..4];
                    let a = p[3] as f32 * u * v;
                    for (s, &c) in sum.iter_mut().zip(&p[..3]) { *s += c as f32 * a / 255.0; }
                    sum[3] += a;
                } }
                let a = sum[3].round().min(255.0);
                let q = |v: f32| v.round().min(a) as u8;
                out.data_mut()[(y * size + x) * 4..][..4].copy_from_slice(&[q(sum[2]), q(sum[1]), q(sum[0]), a as u8]);
            }
        }
        Ok(out)
    }).collect()
}

#[derive(Default, Clone, Copy)]
struct Node { x: f32, y: f32, nx: f32, ny: f32, width: f32, braid: f32, taper: f32 }
const MAX: usize = 128;

pub struct Painter { seal: Pixmap, small: Pixmap, path: Vec<Node>, strip: Vec<(f32, f32)> }
impl Painter {
    pub fn new(seal: &Path) -> Result<Painter, Failure> {
        let mut p = picture(seal, &[288, 104])?;
        let small = p.pop().unwrap();
        Ok(Painter { seal: p.pop().unwrap(), small, path: Vec::with_capacity(MAX), strip: Vec::with_capacity(2 * MAX) })
    }
    fn seal(&self, g: &mut Canvas, radius: f32, alpha: f32, spin: f32) {
        g.sprite(if radius < 42.0 { &self.small } else { &self.seal }, radius, alpha, spin);
    }
    fn drop(&self, g: &mut Canvas, u: f32, seed: f32) {
        let (flash, open) = (sat(1.0 - u * 1.8), ease(u));
        g.glow(0.0, 0.0, 18.0, flash * 0.92);
        g.facet(0.0, 0.0, 7.5 * flash + 1.0, 1.46 + u * 0.27, flash, false);
        g.shine(-1.0, -3.0, 6.0, flash * flash);
        for i in 0..9 {
            let n = i as f32;
            let angle = seed + TAU * n / 9.0 + 0.13 * (n * 23.0).cos();
            let p = polar(5.0 + open * (24.0 + 11.0 * (n * 19.0 + seed).sin()), angle);
            g.facet(p.0, p.1 + 6.0 * u * u, (3.7 + 1.1 * n.cos()) * (1.0 - 0.55 * u), angle + u * 0.85, 1.0 - u * u * (3.0 - 2.0 * u), i % 3 == 0);
        }
    }
    /// One growing seal for a tap, two counter-rotating levels for a double,
    /// inward collapse for the secondary button, opposing arcs for the middle one.
    pub fn burst(&self, g: &mut Canvas, kind: Spell, u: f32, seed: f32) {
        if kind == Spell::Drop { return self.drop(g, u, seed); }
        let (twice, reverse, pulse) = (kind == Spell::Double, kind == Spell::Reverse, kind == Spell::Pulse);
        let grand = twice || kind == Spell::Charged;
        let base = kind.bound() as f32 * 0.62;
        let reveal = ease(u * 2.1);
        let mut fade = 1.0 - sat((u - 0.37) / 0.63);
        fade = fade * fade * (3.0 - 2.0 * fade);
        let radius = base * if reverse { 1.04 - 0.74 * u * u } else { 0.18 + reveal * 0.8 + 0.145 * u };
        let spin = if reverse { 75.0 - 142.0 * u } else { -33.0 + 49.0 * ease(u) + 23.0 * u };
        let flash = (-u * 9.0).exp();
        g.glow(0.0, 0.0, radius * 1.26, 0.27 * fade + flash);
        if !pulse { self.seal(g, radius, fade, spin); }
        if grand {
            let r = base * (0.22 + 0.42 * ease((u - 0.075) * 3.0));
            self.seal(g, r, sat(u * 11.0) * fade * 0.93, 34.0 - 144.0 * u);
            if twice {
                let lance = (-((u - 0.17) * 6.0).powi(2)).exp();
                let k = base * (1.0 + 0.43 * ease(u * 4.0));
                g.beam((k * 0.23, -k), 13.0, RED, lance * 0.30);
                g.beam((k * 0.23, -k), 5.0, [255, 120, 40], lance * 0.55);
                g.beam((k * 0.23, -k), 1.9, WHITE, lance);
                g.flare(38.0 + 14.0 * lance, lance, seed + 0.5 * u, -0.226);
            }
        }
        let echo = base * if reverse { 1.34 - 0.64 * u } else { 0.4 + 0.99 * ease(u * 1.25) };
        g.arc(echo, 0.0, 360.0, 0.9, GOLD, fade * (1.0 - u) * 0.74);
        let sides = if pulse { 2 } else if reverse { 3 } else if grand { 8 } else { 4 };
        for i in 0..sides {
            let part = 360.0 / sides as f32;
            let angle = part * i as f32 + spin * if reverse { 1.1 } else { -1.85 };
            let sweep = part * if pulse { 0.78 } else { 0.56 };
            let r = radius * 1.045;
            g.arc(r, angle, sweep, 3.1, RED, fade * 0.48);
            g.arc(r, angle, sweep, 0.84, GOLD, fade);
            if pulse || reverse { g.arc(r * 0.66, -angle, -sweep, 1.65, GOLD, fade); }
            let s = polar(r, angle * PI / 180.0);
            g.shine(s.0, s.1, 4.0 + 3.0 * (u * 9.0 + i as f32).sin().powi(2), fade);
        }
        let count = if grand { 34 } else { 17 };
        for i in 0..count {
            let n = i as f32;
            let t = sat((u - (i % 4) as f32 * 0.022) * 1.10);
            let length = base * (1.05 + 0.40 * (0.5 + 0.5 * (n * 19.0 + seed).sin()));
            let a = seed + TAU * n / count as f32 + 0.08 * (n * 7.0).sin() + 0.15 * t;
            let dist = length * if reverse { 1.0 - 0.75 * t * t } else { 0.21 + 0.8 * ease(t * 0.9) };
            let opacity = (1.0 - t) * fade;
            let p = polar(dist, a);
            let q = polar(dist + if reverse { 1.0 } else { -1.0 } * (2.0 + 12.0 * (1.0 - t) * (1.0 - t)), a);
            g.line(p, q, 2.65, RED, 0.58 * opacity);
            g.line(p, q, 1.03, if i % 3 == 0 { WHITE } else { GOLD }, opacity);
            if i % 4 == 0 { g.shine(p.0, p.1, 3.3, opacity); }
        }
        g.flare(13.0 + flash * 15.0, sat(flash * 2.4), seed, 0.0);
    }
    pub fn hold(&self, g: &mut Canvas, button: usize, elapsed: f64) {
        let t = (elapsed % 60.0) as f32;
        let strength = sat(elapsed as f32 / 0.68);
        let arrival = ease(elapsed as f32 * 9.0);
        let radius = 10.0 + 12.0 * arrival + 14.0 * strength;
        let way = if button == 1 { 1.0 } else { -1.0 }; // Left turns counter-clockwise, right mirrors it.
        let spin = way * t * 105.0;
        if button != 2 { self.seal(g, radius, 0.55 * strength, spin); }
        g.arc(radius + 2.0, -90.0, 360.0, 2.0, WINE, 0.78);
        g.arc(radius + 2.0, -90.0, way * (360.0 * strength).max(1.0), 1.25, GOLD, 0.78);
        for i in 0..3 {
            let a = 120.0 * i as f32 + spin * 1.38;
            g.arc(radius + 5.0, a, -28.0 * way, 1.3, RED, 0.89); // Tail behind the spark
            let p = polar(radius + 5.0, a * PI / 180.0);
            g.shine(p.0, p.1, 5.0, 0.9);
        }
        if elapsed < 0.14 { g.shine(0.0, 0.0, 11.0, 1.0 - arrival); }
    }
    /// Two gilded chevrons climb or fall beside the pointer, clear of the artwork.
    pub fn scroll(&self, g: &mut Canvas, direction: i32, u: f32) {
        if !(0.0..1.0).contains(&u) { return; }
        let (fade, d) = (1.0 - sat((u - 0.35) / 0.65), direction as f32);
        for i in 0..2 {
            let t = u - i as f32 * 0.13;
            if t < 0.0 { continue; }
            let y = d * (7.0 + 34.0 * (1.0 - (1.0 - t) * (1.0 - t)) - 7.0 * i as f32);
            let w = if i == 0 { 8.0 } else { 6.0 } * (1.0 - 0.25 * u);
            let alpha = fade * if i == 0 { 1.0 } else { 0.73 } * sat(20.0 * t + 0.36);
            g.glow(-17.0, y, 12.0, alpha * 0.87);
            for side in [-1.0, 1.0] {
                let (apex, wing) = ((-17.0, y), (-17.0 + side * w, y - d * 6.0));
                g.line(apex, wing, 4.0, WINE, alpha * 0.75);
                g.line(apex, wing, 2.6, RED, alpha);
                g.line(apex, wing, 1.2, WHITE, alpha);
                if i == 0 { g.shine(wing.0 + side * 8.0 * u, wing.1 - d * 9.0 * u, 2.6, alpha); }
            }
            g.shine(-17.0, y, 4.0, alpha);
        }
    }
    /// Closed band between two offsets along the normals.
    fn band(&mut self, g: &mut Canvas, c: Rgb, alpha: f32, edge: impl Fn(usize, &Node) -> (f32, f32)) {
        self.strip.clear();
        for (i, p) in self.path.iter().enumerate() { let hi = edge(i, p).0; self.strip.push((p.x + p.nx * hi, p.y + p.ny * hi)); }
        for (i, p) in self.path.iter().enumerate().rev() { let lo = edge(i, p).1; self.strip.push((p.x + p.nx * lo, p.y + p.ny * lo)); }
        g.polygon(&self.strip, c, alpha);
    }
    fn ribbon(&mut self, g: &mut Canvas, size: f32, drift: f32, offset: f32, c: Rgb, alpha: f32) {
        self.band(g, c, alpha, |i, p| { let m = drift * p.width * (offset + i as f32 * 0.14).sin(); (m + p.width * size, m - p.width * size) });
    }
    fn thread(&mut self, g: &mut Canvas, side: f32, size: f32, offset: f32, c: Rgb, alpha: f32) {
        self.band(g, c, alpha, |_, p| { let m = side * (p.braid + p.taper * offset); (m + size * p.taper, m - size * p.taper) });
    }
    /// Resamples a short mouse history with a Catmull-Rom spline and builds tapered
    /// ribbons on the normals. The leading point is the cursor hotspot.
    pub fn trail(&mut self, g: &mut Canvas, history: &[Sample], current: (i32, i32), now: f64, scale: f32, drag: bool) {
        let count = history.len();
        if count < 2 { return; }
        let cubic = |a: i32, b: i32, c: i32, d: i32, s: f32| {
            let (a, b, c, d) = (a as f32, b as f32, c as f32, d as f32);
            b + 0.5 * s * ((c - a) + s * ((2.0 * a - 5.0 * b + 4.0 * c - d) + s * (3.0 * (b - c) + d - a)))
        };
        self.path.clear();
        for i in 0..count - 1 {
            let (a, b, c, d) = (history[i.saturating_sub(1)], history[i], history[i + 1], history[(i + 2).min(count - 1)]);
            for j in 0..4 {
                if self.path.len() >= MAX - 1 { break; }
                let s = j as f32 * 0.25;
                let life = 1.0 - sat((now - b.time - (c.time - b.time) * s as f64) as f32 / 0.244);
                self.path.push(Node {
                    x: (cubic(a.x, b.x, c.x, d.x, s) - current.0 as f32) / scale,
                    y: (cubic(a.y, b.y, c.y, d.y, s) - current.1 as f32) / scale,
                    width: life * life * sat((self.path.len() + 1) as f32 / 7.0),
                    ..Node::default()
                });
            }
        }
        let alive = 1.0 - sat((now - history[count - 1].time) as f32 / 0.24);
        self.path.push(Node { width: alive * 0.82, ..Node::default() });
        let n = self.path.len();
        for i in 0..n {
            let (a, b) = (self.path[i.saturating_sub(1)], self.path[(i + 1).min(n - 1)]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let l = (dx * dx + dy * dy).sqrt() + 0.001;
            (self.path[i].nx, self.path[i].ny) = (-dy / l, dx / l);
        }
        if drag { return self.drag_trail(g, now, alive); }
        let phase = (now % 32.0) as f32 * 11.0;
        self.ribbon(g, 7.0, 0.0, 0.0, RED, 0.12 * alive);
        self.ribbon(g, 4.0, 0.0, 0.0, WINE, 0.35 * alive);
        self.ribbon(g, 2.84, 0.0, 0.0, RED, 0.91 * alive);
        self.ribbon(g, 1.20, 0.0, 0.0, GOLD, 0.97 * alive);
        self.ribbon(g, 0.50, 0.0, 0.0, WHITE, 0.96 * alive);
        self.ribbon(g, 0.68, 10.0, phase, GOLD, 0.9 * alive);
        for p in &history[..count - 1] {
            let u = sat((now - p.time) as f32 / 0.255);
            let seed = (p.time % 16.0) as f32 * 71.0;
            let x = (p.x - current.0) as f32 / scale + 19.0 * u * seed.sin();
            let y = (p.y - current.1) as f32 / scale - 16.0 * u + 18.0 * u * (3.0 * seed).cos();
            g.shine(x, y, 1.3 + 3.25 * (0.5 + 0.5 * (5.0 * seed).sin()), (1.0 - u) * 0.97);
        }
        g.shine(0.0, 0.0, 4.5, alive);
    }
    fn drag_trail(&mut self, g: &mut Canvas, now: f64, alive: f32) {
        let phase = (now % 32.0) as f32 * 7.0;
        let n = self.path.len();
        let gap = |p: &[Node], i: usize| ((p[i].x - p[i + 1].x).powi(2) + (p[i].y - p[i + 1].y).powi(2)).sqrt();
        let mut distance = 0.0;
        for i in (0..n).rev() {
            if i + 1 < n { distance += gap(&self.path, i); }
            let (fade, life) = (sat(distance / 18.0), self.path[i].width.sqrt());
            self.path[i].taper = life * (0.31 + 0.69 * fade) * sat(distance / 3.0);
            self.path[i].braid = life * fade * (10.8 * (distance * 0.039 + phase).sin() + 1.3 * (distance * 0.083 - phase).sin());
        }
        let opacity = alive * sat(distance / 17.0);
        if opacity <= 0.012 { return; }
        for side in [-1.0f32, 1.0] {
            let right = side > 0.0;
            self.thread(g, side, 5.1, 0.0, RED, opacity * 0.12);
            self.thread(g, side, 2.5, 0.0, WINE, opacity * 0.55);
            self.thread(g, side, 1.75, 0.0, if right { [255, 44, 10] } else { [231, 3, 42] }, opacity);
            self.thread(g, side, 0.72, 0.60, if right { [255, 165, 79] } else { [255, 89, 68] }, opacity);
            self.thread(g, side, 0.34, 1.14, WHITE, opacity * 0.96);
        }
        // Facets stay attached to earlier samples, then drift gently outward.
        let mut run = 0.0;
        for i in (1..n - 1).rev() {
            run += gap(&self.path, i);
            if run < 19.0 { continue; }
            run = 0.0;
            let p = self.path[i];
            let seed = (p.x * 0.024 + p.y * 0.017 + phase * 0.4).sin();
            let side = if seed < 0.0 { -1.0 } else { 1.0 };
            let d = side * (p.braid.abs() + 4.0 + seed.abs() * 8.0);
            g.facet(p.x + d * p.nx, p.y + d * p.ny, 1.7 + 2.6 * p.taper, 1.48 + seed * 0.40, opacity * p.taper, side > 0.0);
        }
    }
}
