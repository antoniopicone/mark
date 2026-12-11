//! Mark: a trackpad scroll bounces at a viewport's ends, as in Safari. Under the fingers the
//! content follows past an end with growing resistance and springs back when they lift.
//! Momentum that reaches an end carries on past it and springs back. macOS supplies the
//! momentum itself, as wheel deltas. The spring is the one a touch's edge return uses
//! (`runtime/scroll/touch.rs`). A mouse wheel, which has no phases, stops at the ends.
use super::*;
use crate::machine::Attempt;
use super::scroll_touch::TouchScroll;

/// How hard the content resists past an end, and the distance it can never reach: the same
/// curve a touch pan follows.
const RESIST: f64 = 0.55;
const REACH: f64 = 300.0;
/// The fastest momentum that carries past an end, in points a second: about 80 points out.
const MAX_SPEED: f64 = 3000.0;

/// The bounce of the wheel gesture in progress.
#[derive(Debug, Default)]
pub(super) struct Bounce {
    /// The viewport and axis the fingers hold past an end.
    pulling: Option<(NodeId, bool)>,
    /// The gesture whose momentum a bounce has taken over: its later deltas do nothing.
    spent: Option<Attempt>,
    /// When the last delta came.
    at: Option<f64>,
}

impl Bounce {
    /// The fingers hold a viewport past an end.
    pub(super) fn pulling(&self) -> bool { self.pulling.is_some() }
}

/// How far the content shows past an end, for `raw` points of finger travel past it.
fn resisted(raw: f64) -> f64 {
    raw * RESIST / (1.0 + raw.abs() * RESIST / REACH)
}

/// The finger travel that shows `over` points past an end.
fn travel(over: f64) -> f64 {
    let over = over.clamp(-REACH * 0.95, REACH * 0.95);
    over / (RESIST * (1.0 - over.abs() / REACH))
}

impl<S: 'static> Runtime<S> {
    /// A wheel delta of `d` offset points for viewport `id`. True when the bounce takes it,
    /// false when it scrolls as usual.
    pub(super) fn bounce_wheel(&mut self, id: NodeId, horizontal: bool, d: f64) -> bool {
        self.kinetic_sample(id, horizontal, d);
        if !cfg!(any(target_os = "macos", target_os = "linux")) || !self.wheel_lock.phased() {
            return false;
        }
        let now = self.now_clock();
        let gesture = self.wheel_lock.gesture;
        let momentum = self.platform_momentum();
        let since = self.wheel_lock.bounce.at.replace(now).map(|at| now - at);
        if momentum && self.wheel_lock.bounce.spent == Some(gesture) {
            return true;
        }
        let Some(st) = self.scrolls.get_mut(&id) else { return false };
        let (offset, max) = st.axis(horizontal);
        // Content that fits doesn't bounce, as in an AppKit scroll view.
        if max <= 0.5 {
            return false;
        }
        let at = *offset;
        let edge = at.clamp(0.0, max);
        if momentum {
            let to = at + d;
            if at == edge && (0.0..=max).contains(&to) {
                return false;
            }
            // The momentum reached an end: the spring takes its speed from here.
            if at == edge {
                let dt = since.unwrap_or(1.0 / 60.0).clamp(1.0 / 120.0, 1.0 / 30.0);
                let end = to.clamp(0.0, max);
                // A hair past the end, so the spring and not the friction moves it.
                *offset = end + d.signum() * 0.2;
                let v = (d / dt).clamp(-MAX_SPEED, MAX_SPEED) as f32;
                if horizontal { st.x.v = v } else { st.mode = st.mode.to_momentum(v) }
            }
            st.moved();
            self.wheel_lock.bounce.spent = Some(gesture);
            self.touch.scroll = Some(TouchScroll::Coasting { id, horizontal });
            return true;
        }
        let from = if at == edge { at } else { edge + travel(at - edge) };
        let to = from + d;
        let end = to.clamp(0.0, max);
        if at == edge && to == end {
            return false;
        }
        *offset = end + resisted(to - end);
        let shown = *offset;
        if horizontal { st.x.v = 0.0 } else { st.mode = st.mode.to_rest() }
        st.moved();
        if to == end {
            // The fingers brought it back inside: scrolling goes on as usual.
            self.wheel_lock.bounce.pulling = None;
            self.touch.scroll = None;
        } else {
            self.wheel_lock.bounce.pulling = Some((id, horizontal));
            self.touch.scroll = Some(TouchScroll::Dragging { id, origin: shown, horizontal });
        }
        self.scroll_cancels_press(id);
        true
    }

    /// Fingers touched down while a bounce springs back: they hold it where it is.
    pub(super) fn bounce_catch(&mut self) {
        let Some(TouchScroll::Coasting { id, horizontal }) = self.touch.scroll else { return };
        let Some(st) = self.scrolls.get_mut(&id) else { return };
        let (offset, max) = st.axis(horizontal);
        let at = *offset;
        if at == at.clamp(0.0, max) {
            return;
        }
        if horizontal { st.x.v = 0.0 } else { st.mode = st.mode.to_rest() }
        self.wheel_lock.bounce.pulling = Some((id, horizontal));
        self.touch.scroll = Some(TouchScroll::Dragging { id, origin: at, horizontal });
    }

    /// The fingers lifted, or the gesture was lost: content pulled past an end springs back,
    /// and the gesture's momentum does nothing.
    pub(super) fn bounce_release(&mut self) {
        let Some((id, horizontal)) = self.wheel_lock.bounce.pulling.take() else { return };
        self.wheel_lock.bounce.spent = Some(self.wheel_lock.gesture);
        let Some(st) = self.scrolls.get_mut(&id) else { return };
        if horizontal { st.x.v = 0.0 } else { st.mode = st.mode.to_rest() }
        self.touch.scroll = Some(TouchScroll::Coasting { id, horizontal });
    }
}
