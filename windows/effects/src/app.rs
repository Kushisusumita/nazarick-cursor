//! Turns pointer samples into effects and owns the tray menu.
use crate::{atlas::{self, Atlas, Failure}, painter::{Canvas, Painter, Sample, Spell}, win::{self, t, Event, Host, Item, Layer}};
use std::{path::Path, sync::{Arc, OnceLock}, time::Instant};

type Point = (i32, i32);

struct Burst { layer: Layer, active: bool, start: f64, origin: Point, scale: f32, kind: Spell }
impl Burst {
    fn hide(&mut self) { self.active = false; self.layer.hide(); }
    fn render(&mut self, painter: &Painter, now: f64) {
        if !self.active { return; }
        let u = ((now - self.start) / self.kind.duration()) as f32;
        if u >= 1.0 { return self.hide(); }
        let extent = (self.kind.bound() as f32 * self.scale).ceil() as i32;
        let side = extent as usize * 2;
        let Some((bytes, w, h)) = self.layer.surface(side, side, false) else { return };
        if let Some(mut g) = Canvas::new(bytes, w, h, self.scale, extent as f32, extent as f32) {
            painter.burst(&mut g, self.kind, u, (self.start % 12.0) as f32);
        }
        self.layer.present(self.origin.0 - extent, self.origin.1 - extent, side, side);
    }
}

/// The grand spell. While the button is held it stays centred on the pointer.
struct Magic {
    atlas: Option<Arc<OnceLock<Option<Atlas>>>>, layer: Layer, pixels: Vec<u8>, unpacked: usize,
    shown: Option<(usize, Point, usize, usize)>, at: Point, size: (usize, usize), held: f64, release: Option<f64>, active: bool,
}
impl Magic {
    fn new(sheet: &Path) -> Magic {
        Magic {
            atlas: Atlas::load_later(sheet), layer: Layer::new(), pixels: Vec::new(), unpacked: usize::MAX,
            shown: None, at: (0, 0), size: (0, 0), held: 0.0, release: None, active: false,
        }
    }
    fn available(&self) -> bool { self.atlas.as_ref().is_some_and(|a| a.get().is_none_or(|a| a.is_some())) }
    fn ready(&self) -> bool { self.atlas.as_ref().is_some_and(|a| matches!(a.get(), Some(Some(_)))) }
    fn previewing(&self) -> bool { self.active && self.release.is_none() }
    fn press(&mut self, p: Point, scale: f32, duration: f64, drag: bool, down: bool, now: f64) -> bool {
        if !self.ready() || drag || duration < 0.70 || (!down && duration < 1.10) {
            if self.previewing() { self.stop(); }
            return false;
        }
        self.size = ((scale * atlas::WIDTH as f32).round() as usize, (scale * atlas::HEIGHT as f32).round() as usize);
        self.at = (p.0 - self.size.0 as i32 / 2, p.1 - self.size.1 as i32 / 2);
        self.held = duration;
        self.release = (!down).then_some(now);
        self.active = true;
        true
    }
    fn render(&mut self, now: f64) {
        if !self.active { return; }
        let Some(index) = atlas::frame(self.held, self.release.map(|t| now - t)) else { return self.stop() };
        let ((w, h), at) = (self.size, self.at);
        let same = matches!(self.shown, Some((i, _, a, b)) if (i, a, b) == (index, w, h));
        if same && self.shown.is_some_and(|s| s.1 == at) { return; }
        if !same {
            if self.unpacked != index {
                let Some(Some(sheet)) = self.atlas.as_ref().and_then(|a| a.get()) else { return };
                self.pixels.resize(atlas::WIDTH * atlas::HEIGHT * 4, 0);
                if !sheet.unpack(index, &mut self.pixels) { return self.stop(); }
                self.unpacked = index;
            }
            let Some((bytes, _, _)) = self.layer.surface(w, h, true) else { return };
            atlas::stretch(&self.pixels, bytes, w, h);
        }
        self.layer.present(at.0, at.1, w, h);
        self.shown = Some((index, at, w, h));
    }
    fn stop(&mut self) { self.layer.hide(); self.active = false; self.shown = None; }
}

#[derive(Default, Clone, Copy)]
struct Press { down: bool, drag: bool, repeat: bool, ignore: bool, origin: Point, time: f64 }

const TRAILS: u32 = 1;
const SIGNS: u32 = 2;
const ASCENSION: u32 = 4;
const SCROLLING: u32 = 8;
const SMALL: u32 = 16;
const PAUSE: u32 = 100;
const EXIT: u32 = 101;
const SIZE: u32 = 200;

pub struct App {
    host: Host, painter: Painter, magic: Magic, ribbon: Layer, bursts: Vec<Burst>, history: Vec<Sample>, presses: [Press; 3],
    options: u32, paused: bool, in_menu: bool, inactive: bool, clock: Instant, last_tick: f64,
    wheel: i32, wheel_direction: i32, wheel_time: f64, prior_wheel_time: f64,
    previous_click: f64, previous_point: Point, previous_burst: Option<usize>,
    monitor: isize, metrics_time: f64, scale: f32, drag: Point, double: Point, double_time: f64,
}

fn apart(a: Point, b: Point, limit: Point) -> bool { (a.0 - b.0).abs() > limit.0 || (a.1 - b.1).abs() > limit.1 }

impl App {
    pub fn new(folder: &Path) -> Result<App, Failure> {
        Ok(App {
            host: Host::new(), painter: Painter::new(&folder.join("seal.png"))?, magic: Magic::new(&folder.join("super.png")),
            ribbon: Layer::new(), bursts: Vec::new(), history: Vec::with_capacity(64), presses: Default::default(),
            options: win::load_options().unwrap_or(TRAILS | SIGNS | ASCENSION | SCROLLING), paused: false, in_menu: false, inactive: true,
            clock: Instant::now(), last_tick: -2.0, wheel: 0, wheel_direction: 0, wheel_time: -2.0, prior_wheel_time: -2.0,
            previous_click: -2.0, previous_point: (0, 0), previous_burst: None,
            monitor: 0, metrics_time: -2.0, scale: 1.0, drag: (4, 4), double: (2, 2), double_time: 0.5,
        })
    }
    fn on(&self, option: u32) -> bool { self.options & option != 0 }
    fn suspended(&self) -> bool { self.paused || self.options & (TRAILS | SIGNS | SCROLLING) == 0 }
    fn running(&self) -> bool { !self.in_menu && !self.suspended() }
    fn refresh(&mut self) {
        self.clear();
        self.metrics_time = -2.0;
        let listen = self.running() && self.on(SCROLLING);
        self.host.listen(listen);
        self.host.tray(if self.suspended() { t("Nazarick • Paused", "Назарик • Пауза") } else { t("Nazarick • Cursor effects", "Назарик • Эффекты курсора") }, false);
    }
    fn clear(&mut self) {
        self.ribbon.hide();
        self.magic.stop();
        self.bursts.iter_mut().for_each(Burst::hide);
        self.history.clear();
        (self.wheel_time, self.prior_wheel_time, self.previous_click) = (-2.0, -2.0, -2.0);
        self.wheel = 0;
        self.previous_burst = None;
        self.inactive = true;
        self.presses = Default::default();
    }
    fn measure(&mut self, p: Point, now: f64) {
        let monitor = win::monitor_at(p);
        if monitor == self.monitor && now - self.metrics_time < 1.0 { return; }
        let m = win::metrics(monitor);
        (self.monitor, self.metrics_time) = (monitor, now);
        self.scale = (m.dpi as f32 / 96.0).min(3.0) * if self.on(SMALL) { 0.70 } else { 1.0 };
        (self.drag, self.double, self.double_time) = (m.drag, m.double, win::double_click_seconds());
    }
    fn cast(&mut self, kind: Spell, origin: Point, now: f64) -> usize {
        let index = self.bursts.iter().position(|b| !b.active).unwrap_or_else(|| {
            if self.bursts.len() < 5 {
                self.bursts.push(Burst { layer: Layer::new(), active: false, start: now, origin, scale: 1.0, kind });
                return self.bursts.len() - 1;
            }
            (0..self.bursts.len()).min_by(|&a, &b| self.bursts[a].start.total_cmp(&self.bursts[b].start)).unwrap()
        });
        let b = &mut self.bursts[index];
        b.hide();
        (b.kind, b.origin, b.start, b.scale, b.active) = (kind, origin, now, self.scale, true);
        index
    }
    fn button(&mut self, index: usize, down: bool, p: Point, now: f64) {
        let mut key = self.presses[index];
        if self.inactive { key.ignore = down; }
        if key.ignore { key.ignore = down; self.presses[index] = key; return; }
        if down && !key.down {
            let repeat = index == 0 && now - self.previous_click <= self.double_time && !apart(p, self.previous_point, self.double);
            key = Press { down: true, drag: false, repeat, ignore: false, origin: p, time: now };
            self.previous_click = -2.0;
        }
        if !key.down { self.presses[index] = key; return; }
        // Moving cancels the charge only until the spell appears. After that it follows the pointer.
        let casting = index == 0 && self.magic.previewing();
        if !casting && apart(p, key.origin, self.drag) { key.drag = true; }
        let special = index == 0 && self.on(ASCENSION) && self.magic.press(p, self.scale, now - key.time, key.drag, down, now);
        if !down { key.down = false; }
        self.presses[index] = key;
        if down || special { return; }
        if key.drag { self.cast(Spell::Drop, p, now); }
        else if index == 1 { self.cast(Spell::Reverse, p, now); }
        else if index == 2 { self.cast(Spell::Pulse, p, now); }
        else if now - key.time >= 0.64 { self.cast(Spell::Charged, p, now); }
        else if key.repeat {
            if let Some(b) = self.previous_burst.map(|i| &mut self.bursts[i]) { if b.active && b.kind == Spell::Strike { b.hide(); } }
            self.cast(Spell::Double, p, now);
        } else {
            self.previous_burst = Some(self.cast(Spell::Strike, p, now));
            (self.previous_click, self.previous_point) = (key.time, key.origin);
        }
    }
    fn motion(&mut self, p: Point, now: f64, held: Option<usize>) {
        let (mut left, mut top, mut right, mut bottom) = (p.0, p.1, p.0, p.1);
        if self.on(TRAILS) {
            let jump = (250.0 * self.scale) as i32;
            if self.history.last().is_some_and(|s| apart((s.x, s.y), p, (jump, jump))) { self.history.clear(); }
            if self.history.last().is_none_or(|s| (s.x, s.y) != p) { self.history.push(Sample { x: p.0, y: p.1, time: now }); }
            let reach = ((440.0 * self.scale) as i32).min(800);
            for i in (0..self.history.len()).rev() {
                let s = self.history[i];
                let (l, r, t, b) = (left.min(s.x), right.max(s.x), top.min(s.y), bottom.max(s.y));
                if now - s.time > 0.26 || self.history.len() - i > 32 || r - l > reach || b - t > reach { self.history.drain(..=i); break; }
                (left, right, top, bottom) = (l, r, t, b);
            }
        }
        let drag = held.is_some_and(|i| self.presses[i].drag);
        let ring = held.filter(|&i| !drag && !(i == 0 && self.magic.previewing()));
        if self.history.len() < 2 && ring.is_none() && now - self.wheel_time >= 0.30 { return self.ribbon.hide(); }
        let pad = (57.0 * self.scale).ceil() as i32;
        let (x, y) = (left - pad, top - pad);
        let (w, h) = ((right + pad - x) as usize, (bottom + pad - y) as usize);
        let Some((bytes, sw, sh)) = self.ribbon.surface(w, h, false) else { return };
        if let Some(mut g) = Canvas::new(bytes, sw, sh, self.scale, (p.0 - x) as f32, (p.1 - y) as f32) {
            if self.history.len() >= 2 { self.painter.trail(&mut g, &self.history, p, now, self.scale, drag); }
            if let Some(i) = ring { self.painter.hold(&mut g, i, now - self.presses[i].time); }
            for t in [self.prior_wheel_time, self.wheel_time] {
                if now - t < 0.30 { self.painter.scroll(&mut g, self.wheel_direction, ((now - t) / 0.30) as f32); }
            }
        }
        self.ribbon.present(x, y, w, h);
    }
    /// One step. Returns false while the pointer is hidden, so the loop can slow down.
    fn tick(&mut self) -> bool {
        let now = self.clock.elapsed().as_secs_f64();
        let Some(p) = win::pointer() else {
            if !self.inactive { self.clear(); }
            self.wheel = 0;
            return false;
        };
        if now - self.last_tick > 0.28 && !self.inactive { self.clear(); }
        self.last_tick = now;
        self.measure(p, now);
        let turn = std::mem::take(&mut self.wheel);
        if turn != 0 && (turn != self.wheel_direction || now - self.wheel_time > 0.117) {
            self.prior_wheel_time = if turn == self.wheel_direction { self.wheel_time } else { -2.0 };
            (self.wheel_time, self.wheel_direction) = (now, turn);
        }
        let mut held = None;
        if self.on(SIGNS) {
            for (i, down) in win::buttons().into_iter().enumerate() { self.button(i, down, p, now); }
            held = self.presses.iter().position(|k| k.down);
        }
        self.inactive = false;
        for b in &mut self.bursts { b.render(&self.painter, now); }
        self.magic.render(now);
        self.motion(p, now, held);
        true
    }
    /// Shows the tray menu. Returns true when the user chose to exit.
    fn menu(&mut self) -> bool {
        self.in_menu = true;
        self.refresh();
        let check = |app: &App, id, text, enabled| Item::Check(id, text, app.on(id), enabled);
        let magic = self.on(SIGNS) && self.magic.available();
        let items = [
            Item::Title(t("Nazarick   ·   Ainz Regalia", "Назарик   ·   Регалии Айнза")), Item::Line, Item::Check(PAUSE, t("Pause", "Пауза"), self.paused, true),
            check(self, TRAILS, t("Trail", "Шлейф"), true), check(self, SIGNS, t("Click seals and sparks", "Печати и искры при нажатии"), true),
            check(self, ASCENSION, t("Super-tier magic", "Сверхуровневая магия"), magic), check(self, SCROLLING, t("Scrolling", "Прокрутка"), true),
            check(self, SMALL, t("Compact effects", "Компактные эффекты"), true), Item::Line, Item::Line, Item::Plain(EXIT, t("Exit", "Выход")),
        ];
        let size = win::pointer_size();
        let sizes = [(t("Normal   ·   32", "Обычный   ·   32"), 32), (t("Medium   ·   48", "Средний   ·   48"), 48), (t("Large   ·   64", "Крупный   ·   64"), 64), (t("Huge   ·   96", "Огромный   ·   96"), 96)]
            .map(|(text, n)| Item::Radio(SIZE + n, text, n == size));
        let chosen = self.host.menu(&items, (t("Cursor size", "Размер курсора"), &sizes));
        match chosen {
            0 => {}
            PAUSE => self.paused = !self.paused,
            EXIT => return true,
            n if n > SIZE => if !win::set_pointer_size(n - SIZE) { win::message(t("Windows did not accept the new cursor size.", "Windows не приняла новый размер курсора."), true); },
            n => { self.options ^= n; win::save_options(self.options); }
        }
        self.in_menu = false;
        self.refresh();
        false
    }
}

pub fn run(folder: &Path) -> Result<(), Failure> {
    let mut app = App::new(folder)?;
    let mut pacer = win::Pacer::new();
    // One step per screen refresh, within reason.
    let frame = (1.0 / win::refresh_rate()).clamp(1.0 / 165.0, 1.0 / 60.0);
    let mut period = frame;
    app.refresh();
    loop {
        let Some(tick) = pacer.wait(app.running().then_some(period)) else { return Ok(()) };
        for event in win::events() {
            match event {
                Event::Wheel(d) => app.wheel = d,
                Event::Toggle => { app.paused = !app.paused; app.refresh(); }
                Event::Menu => if app.menu() { return Ok(()); },
                Event::Restore => { app.host.tray("", true); app.refresh(); },
                Event::Quit => return Ok(()),
            }
        }
        if tick && app.running() { period = if app.tick() { frame } else { 0.08 }; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> App {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/assets");
        let app = App::new(Path::new(folder)).unwrap();
        while !app.magic.ready() { assert!(app.magic.available()); std::thread::sleep(std::time::Duration::from_millis(5)); }
        app
    }
    /// Plays a left press along `path`: (spell seen, spell lost, centred on the pointer, drag, release plays)
    fn play(app: &mut App, path: impl Fn(f64) -> Point, up: f64) -> (bool, bool, bool, bool, bool) {
        app.clear();
        app.options = 15;
        app.inactive = false;
        let (mut seen, mut lost, mut p) = (false, false, (0, 0));
        for i in 0..(up * 100.0) as i32 {
            p = path(i as f64 / 100.0);
            app.button(0, true, p, 100.0 + i as f64 / 100.0);
            if app.magic.previewing() { seen = true } else if seen { lost = true }
        }
        let (at, size) = (app.magic.at, app.magic.size);
        let centred = !apart((at.0 + size.0 as i32 / 2, at.1 + size.1 as i32 / 2), p, (1, 1));
        let drag = app.presses[0].drag;
        app.button(0, false, p, 100.0 + up);
        (seen, lost, centred, drag, app.magic.active && app.magic.release.is_some())
    }
    #[test]
    fn spell_follows_the_pointer() {
        let mut a = app();
        assert_eq!(play(&mut a, |_| (500, 500), 2.5), (true, false, true, false, true));
        assert_eq!(play(&mut a, |t| if t < 1.0 { (500, 500) } else { (500 + (300.0 * (t - 1.0)) as i32, 480) }, 2.5), (true, false, true, false, true));
    }
    #[test]
    fn early_drag_cancels() {
        let mut a = app();
        let r = play(&mut a, |t| (500 + (200.0 * t) as i32, 500), 2.5);
        assert!(!r.0 && r.3 && !r.4);
        assert_eq!(a.bursts.iter().filter(|b| b.active && b.kind == Spell::Drop).count(), 1);
    }
    #[test]
    fn clicks_pick_the_right_spell() {
        let mut a = app();
        a.clear();
        a.inactive = false;
        for (i, down) in [true, false, true, false].into_iter().enumerate() { a.button(0, down, (10, 10), 50.0 + i as f64 * 0.08); }
        assert!(a.bursts.iter().any(|b| b.active && b.kind == Spell::Double));
        a.button(1, true, (10, 10), 60.0); a.button(1, false, (10, 10), 60.1);
        assert!(a.bursts.iter().any(|b| b.active && b.kind == Spell::Reverse));
    }
}
