//! Mark: inertia after a trackpad scroll on Linux. Wayland sends only the finger's deltas and
//! their end, so the app computes the momentum. The curve is Chromium's physics-based fling
//! (`ui/events/gestures/physics_based_fling_curve.cc`), so a swipe travels as far as it does
//! in a Chromium browser. A fling that reaches an end hands its speed to the bounce.
use super::*;
use super::scroll_touch::TouchScroll;

/// In page pixels a second squared, and the speed that makes a fling last one second.
const DECELERATION: f64 = 2645.7;
const DURATION_DIVISOR: f64 = 2300.0;
const MAX_SECONDS: f64 = 2.0;
const MAX_VIEWS: f64 = 3.0;
/// Screen points a page pixel covers, and how much faster than the page the finger moves.
const PAGE: f64 = 1.25;
const FINGER: f64 = 3.125;
/// The release speed comes from a line through this many of the last deltas. Fingers that
/// rest this long before lifting throw nothing.
const SAMPLES: usize = 4;
const PAUSE: f64 = 0.2;
/// The fastest fling that carries past an end, in points a second.
const MAX_BOUNCE_SPEED: f64 = 3000.0;

#[derive(Debug, Default)]
pub(super) struct Kinetic {
    target: Option<(NodeId, bool)>,
    /// When each delta came, and how far it moved the offset.
    samples: Vec<(f64, f64)>,
    fling: Option<Fling>,
}

#[derive(Debug)]
struct Fling {
    id: NodeId,
    horizontal: bool,
    distance: f64,
    seconds: f64,
    /// The curve's first control point. The second is (0.55, 1).
    c1: (f64, f64),
    elapsed: f64,
    travelled: f64,
    /// The offset the last step left: anything else that moves the viewport ends the fling.
    written: f64,
    /// Where the pointer was at release: moving it means the fingers are back.
    pointer: Option<(f32, f32)>,
}

fn bezier(s: f64, a: f64, b: f64) -> f64 {
    let r = 1.0 - s;
    3.0 * r * r * s * a + 3.0 * r * s * s * b + s * s * s
}

/// The share of the distance covered at share `x` of the time.
fn progress(x: f64, c1: (f64, f64)) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..24 {
        let mid = (low + high) / 2.0;
        if bezier(mid, c1.0, 0.55) < x { low = mid } else { high = mid }
    }
    bezier((low + high) / 2.0, c1.1, 1.0)
}

/// The slope of a line through the samples, in points a second.
fn velocity(samples: &[(f64, f64)]) -> f64 {
    let n = samples.len();
    if n < 2 { return 0.0 }
    // Deltas that arrive in a burst mustn't inflate the speed: at least 6 ms apart.
    let mut times: Vec<f64> = samples.iter().map(|s| s.0).collect();
    for i in (0..n - 1).rev() { times[i] = times[i].min(times[i + 1] - 0.006) }
    let (mut x, mut st, mut sx, mut stt, mut stx) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for i in 0..n {
        if i > 0 { x += samples[i].1 }
        let t = times[i] - times[0];
        st += t; sx += x; stt += t * t; stx += t * x;
    }
    let det = n as f64 * stt - st * st;
    if det > 0.0 { (n as f64 * stx - st * sx) / det } else { 0.0 }
}

impl<S: 'static> Runtime<S> {
    /// A trackpad delta moves viewport `id` by `d` offset points.
    pub(super) fn kinetic_sample(&mut self, id: NodeId, horizontal: bool, d: f64) {
        if !cfg!(target_os = "linux") || !self.wheel_lock.phased() { return }
        let now = self.now_clock();
        let k = &mut self.wheel_lock.kinetic;
        k.fling = None;
        if k.target != Some((id, horizontal)) || k.samples.last().is_some_and(|s| now - s.0 > PAUSE) {
            k.samples.clear();
        }
        k.target = Some((id, horizontal));
        k.samples.push((now, d));
        if k.samples.len() > SAMPLES { k.samples.remove(0); }
    }

    /// Fingers or a button are down again: nothing coasts.
    pub(super) fn kinetic_stop(&mut self) {
        let k = &mut self.wheel_lock.kinetic;
        k.fling = None;
        k.samples.clear();
    }

    /// The pointer moved to (x, y).
    pub(super) fn kinetic_pointer(&mut self, x: f32, y: f32) {
        let k = &mut self.wheel_lock.kinetic;
        let Some((px, py)) = k.fling.as_ref().and_then(|f| f.pointer) else { return };
        if (x - px).hypot(y - py) > 3.0 { k.fling = None }
    }

    /// The fingers lifted: the viewport they scrolled carries on.
    pub(super) fn kinetic_release(&mut self) {
        let now = self.now_clock();
        let samples = std::mem::take(&mut self.wheel_lock.kinetic.samples);
        let Some((id, horizontal)) = self.wheel_lock.kinetic.target.take() else { return };
        if samples.last().is_none_or(|s| now - s.0 > PAUSE) { return }
        let v = velocity(&samples);
        let zoom = f64::from(self.zoom());
        let Some(&i) = self.node_index.get(&id) else { return };
        let view = f64::from(if horizontal { self.nodes[i].local.w } else { self.nodes[i].local.h });
        let speed = v.abs() * zoom / FINGER;
        let page = (speed * speed / (2.0 * DECELERATION)).min(MAX_VIEWS * view * zoom / PAGE);
        let seconds = (speed / DURATION_DIVISOR).min(MAX_SECONDS);
        if page < 1.0 || seconds <= 0.0 { return }
        // The curve starts at the fingers' speed.
        let slope = speed * seconds / page;
        let c1 = if slope * 0.2 < 1.0 { (0.2, 0.2 * slope) } else { (1.0 / slope, 1.0) };
        let pointer = self.pointer;
        let Some(st) = self.scrolls.get_mut(&id) else { return };
        let written = *st.axis(horizontal).0;
        let distance = v.signum() * page * PAGE / zoom;
        self.wheel_lock.kinetic.fling = Some(Fling { id, horizontal, distance, seconds, c1, elapsed: 0.0, travelled: 0.0, written, pointer });
    }

    /// One frame of the fling. True while it has more to go.
    pub(super) fn step_kinetic(&mut self, dt: f32) -> bool {
        let Some(mut f) = self.wheel_lock.kinetic.fling.take() else { return false };
        let Some(st) = self.scrolls.get_mut(&f.id) else { return false };
        let (offset, max) = st.axis(f.horizontal);
        if (*offset - f.written).abs() > 0.5 { return false }
        f.elapsed += f64::from(dt);
        let x = (f.elapsed / f.seconds).min(1.0);
        let position = f.distance * if x < 1.0 { progress(x, f.c1) } else { 1.0 };
        let d = position - f.travelled;
        f.travelled = position;
        let to = *offset + d;
        let end = to.clamp(0.0, max);
        if to != end && max > 0.5 {
            // The fling reached an end: the spring takes its speed from here.
            *offset = end + d.signum() * 0.2;
            let v = (d / f64::from(dt.max(1.0 / 120.0))).clamp(-MAX_BOUNCE_SPEED, MAX_BOUNCE_SPEED) as f32;
            if f.horizontal { st.x.v = v } else { st.mode = st.mode.to_momentum(v) }
            st.moved();
            self.touch.scroll = Some(TouchScroll::Coasting { id: f.id, horizontal: f.horizontal });
            return true;
        }
        *offset = end;
        f.written = end;
        if f.horizontal { st.x.v = 0.0 } else { st.mode = st.mode.to_rest() }
        st.moved();
        if x >= 1.0 || to != end { return false }
        self.wheel_lock.kinetic.fling = Some(f);
        true
    }
}
