//! The transparent sheet super.png: 48 intro, 96 loop and 72 release frames at 48 fps.
//! Frames are decoded in the background and stay deflated; only the visible one is unpacked.
use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression};
use std::{fs::File, io::{BufReader, Read, Write}, path::Path, sync::{Arc, OnceLock}, thread};

pub const WIDTH: usize = 432;
pub const HEIGHT: usize = 384;
const COLUMNS: usize = 9;
const ROWS: usize = 24;
const RATE: f64 = 48.0;
const INTRO: i32 = 48;
const LOOP: i32 = 96;
const OUTRO: i32 = 72;
const EPS: f64 = 1e-6;
pub type Failure = Box<dyn std::error::Error + Send + Sync>;

pub struct Atlas { packed: Vec<Vec<u8>> }

fn open(path: &Path) -> Result<png::Reader<BufReader<File>>, Failure> {
    let reader = png::Decoder::new(BufReader::with_capacity(1 << 18, File::open(path)?)).read_info()?;
    let info = reader.info();
    if (info.width as usize, info.height as usize) != (WIDTH * COLUMNS, HEIGHT * ROWS)
        || info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err("super.png has an unexpected format".into());
    }
    Ok(reader)
}

/// Cuts one cell out of a band of rows as premultiplied BGRA and deflates it.
fn pack(band: &[u8], column: usize) -> Vec<u8> {
    let mut frame = Vec::with_capacity(WIDTH * HEIGHT * 4);
    for y in 0..HEIGHT {
        let at = (y * WIDTH * COLUMNS + column * WIDTH) * 4;
        for p in band[at..at + WIDTH * 4].chunks_exact(4) {
            let a = p[3] as u32;
            let m = |v: u8| { let t = v as u32 * a + 128; ((t + (t >> 8)) >> 8) as u8 };
            frame.extend([m(p[2]), m(p[1]), m(p[0]), p[3]]);
        }
    }
    let mut out = DeflateEncoder::new(Vec::new(), Compression::fast());
    out.write_all(&frame).expect("memory write");
    out.finish().expect("memory write")
}

impl Atlas {
    pub fn load(path: &Path) -> Result<Atlas, Failure> {
        let mut reader = open(path)?;
        let stride = WIDTH * COLUMNS * 4;
        let mut band = vec![0u8; stride * HEIGHT];
        let mut packed = Vec::with_capacity(COLUMNS * ROWS);
        for _ in 0..ROWS {
            for line in band.chunks_exact_mut(stride) {
                line.copy_from_slice(reader.next_row()?.ok_or("super.png is truncated")?.data());
            }
            let source = &band;
            packed.extend(thread::scope(|s| {
                let jobs: Vec<_> = (0..COLUMNS).map(|c| s.spawn(move || pack(source, c))).collect();
                jobs.into_iter().map(|j| j.join().unwrap()).collect::<Vec<_>>()
            }));
        }
        Ok(Atlas { packed })
    }
    /// Checks the header now and unpacks the sheet on a background thread.
    pub fn load_later(path: &Path) -> Option<Arc<OnceLock<Option<Atlas>>>> {
        open(path).ok()?;
        let cell = Arc::new(OnceLock::new());
        let (target, path) = (cell.clone(), path.to_path_buf());
        thread::spawn(move || { let _ = target.set(Atlas::load(&path).ok()); });
        Some(cell)
    }
    pub fn unpack(&self, index: usize, frame: &mut [u8]) -> bool {
        DeflateDecoder::new(&self.packed[index][..]).read_exact(frame).is_ok()
    }
}

/// Frame for a press held for `held` seconds; `released` is the time since release, if any.
pub fn frame(held: f64, released: Option<f64>) -> Option<usize> {
    if held + 1e-7 < 0.70 { return None; }
    let Some(since) = released else {
        let n = ((held - 0.70) * RATE + EPS).floor() as i32;
        return Some(if n < INTRO { n } else { INTRO + (n - INTRO) % LOOP } as usize);
    };
    if held + 1e-7 < 1.10 { return None; }
    // A release during the intro finishes it three times faster.
    let finish = (1.70 - held).max(0.0) / 3.0;
    if since + 1e-7 < finish {
        return Some((((held - 0.70 + 3.0 * since) * RATE + EPS) as i32).min(INTRO - 1) as usize);
    }
    let n = ((since - finish) * RATE + EPS) as i32;
    (n < OUTRO).then_some((INTRO + LOOP + n) as usize)
}

#[inline]
fn mix(a: u32, b: u32, t: u32) -> u32 {
    const PAIRS: u32 = 0x00ff_00ff;
    let m = 256 - t;
    let rb = ((a & PAIRS) * m + (b & PAIRS) * t + 0x0080_0080) >> 8 & PAIRS;
    let ag = ((a >> 8 & PAIRS) * m + (b >> 8 & PAIRS) * t + 0x0080_0080) & !PAIRS;
    rb | ag
}

fn coordinate(i: usize, source: usize, target: usize) -> (usize, u32) {
    let p = ((2 * i + 1) as i64 * source as i64 * 128 / target as i64 - 128).clamp(0, (source as i64 - 1) * 256);
    let at = (p >> 8).min(source as i64 - 2);
    (at as usize, (p - at * 256) as u32)
}

/// Bilinear scaling of premultiplied pixels straight into the window surface.
pub fn stretch(source: &[u8], target: &mut [u8], w: usize, h: usize) {
    if (w, h) == (WIDTH, HEIGHT) { target.copy_from_slice(source); return; }
    let px = |i: usize| u32::from_le_bytes(source[i * 4..i * 4 + 4].try_into().unwrap());
    let columns: Vec<_> = (0..w).map(|x| coordinate(x, WIDTH, w)).collect();
    let fill = |y: usize, line: &mut Vec<u32>| {
        line.clear();
        line.extend(columns.iter().map(|&(x, t)| mix(px(y * WIDTH + x), px(y * WIDTH + x + 1), t)));
    };
    let (mut a, mut b, mut last) = (Vec::with_capacity(w), Vec::with_capacity(w), usize::MAX);
    for (y, line) in target.chunks_exact_mut(w * 4).enumerate() {
        let (at, t) = coordinate(y, HEIGHT, h);
        if at != last {
            if last != usize::MAX && at == last + 1 { std::mem::swap(&mut a, &mut b); } else { fill(at, &mut a); }
            fill(at + 1, &mut b);
            last = at;
        }
        for (out, (&p, &q)) in line.chunks_exact_mut(4).zip(a.iter().zip(&b)) {
            out.copy_from_slice(&mix(p, q, t).to_le_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frames_run_in_order() {
        let mut last = None;
        for i in 0..1200 {
            let f = frame(0.70 + i as f64 / 200.0, None).unwrap();
            if let Some(l) = last { assert!(f == l || f == l + 1 || (l == 143 && f == 48), "{l} -> {f}"); }
            last = Some(f);
        }
        assert_eq!(frame(0.69, None), None);
        assert_eq!(frame(0.9, Some(0.0)), None);
        assert_eq!(frame(3.0, Some(0.0)), Some(144));
        assert_eq!(frame(3.0, Some(1.6)), None);
    }
}
