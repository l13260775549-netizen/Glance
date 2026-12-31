use crate::shared::settings::{Edge, Position};
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}
impl Point {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    pub fn distance(self, other: Point) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub fn cx(self) -> f32 {
        self.x + self.w / 2.
    }
    pub fn cy(self) -> f32 {
        self.y + self.h / 2.
    }
    pub fn inset(self, n: f32) -> Rect {
        rect(self.x + n, self.y + n, self.w - 2. * n, self.h - 2. * n)
    }
    pub fn contains(self, p: Point) -> bool {
        p.x >= self.x && p.y >= self.y && p.x <= self.right() && p.y <= self.bottom()
    }
    pub fn round_hit(self, p: Point, r: f32) -> bool {
        if !self.contains(p) {
            return false;
        }
        let r = r.min(self.w / 2.).min(self.h / 2.).max(0.);
        let x = (p.x - self.cx()).abs() - (self.w / 2. - r);
        let y = (p.y - self.cy()).abs() - (self.h / 2. - r);
        x <= 0. || y <= 0. || x.hypot(y) <= r
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub id: i64,
    pub area: Rect,
    pub unit: f32,
    pub pixels: f32,
}
impl Screen {
    pub fn logical(self) -> Rect {
        rect(
            0.,
            0.,
            self.area.w / self.unit - 16.,
            self.area.h / self.unit - 16.,
        )
    }
    pub fn frame(self, pos: Position, w: f32, h: f32) -> Rect {
        let a = self.area.inset(8. * self.unit);
        let w = (w * self.unit).round().min(a.w);
        let h = (h * self.unit).round().min(a.h);
        let mut x = a.x + pos.x * a.w - w / 2.;
        let mut y = a.y + pos.y * a.h - h / 2.;
        match pos.edge {
            Edge::Top => y = a.y,
            Edge::Bottom => y = a.bottom() - h,
            Edge::Left => x = a.x,
            Edge::Right => x = a.right() - w,
            Edge::Free => {}
        }
        rect(
            x.clamp(a.x, (a.right() - w).max(a.x)).round(),
            y.clamp(a.y, (a.bottom() - h).max(a.y)).round(),
            w,
            h,
        )
    }
    pub fn dock(self, center: Point, previous: Position, w: f32, h: f32) -> Position {
        let a = self.area.inset(8. * self.unit);
        let (w, h) = (w * self.unit, h * self.unit);
        let x = (center.x - a.x) / a.w;
        let y = (center.y - a.y) / a.h;
        let d = [
            (Edge::Top, center.y - a.y - h / 2.),
            (Edge::Left, center.x - a.x - w / 2.),
            (Edge::Bottom, a.bottom() - center.y - h / 2.),
            (Edge::Right, a.right() - center.x - w / 2.),
        ];
        let best = d.iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        let last = d
            .iter()
            .find(|p| p.0 == previous.edge && previous.screen == self.id);
        let edge = if let Some(last) =
            last.filter(|p| p.1 <= 40. * self.unit && p.1 <= best.1 + 14. * self.unit)
        {
            last.0
        } else if best.1 <= 22. * self.unit {
            best.0
        } else {
            Edge::Free
        };
        Position {
            screen: self.id,
            x: x.clamp(0., 1.),
            y: y.clamp(0., 1.),
            edge,
            vertical: if edge == Edge::Free {
                a.h > a.w
            } else {
                edge.side()
            },
        }
    }
}
impl Default for Screen {
    fn default() -> Self {
        Self {
            id: 0,
            area: rect(0., 0., 1440., 874.),
            unit: 1.,
            pixels: 2.,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    from: (f32, f32),
    to: (f32, f32),
    start: i64,
    span: i64,
}
impl Motion {
    pub fn target(&mut self, w: f32, h: f32, t: i64, done: bool, reduce: bool, instant: bool) {
        if self.to == (w, h) && !instant {
            return;
        }
        self.from = self.current(t);
        self.to = (w, h);
        self.start = t;
        self.span = if instant || self.from.0 == 0. {
            0
        } else if reduce {
            110
        } else if done {
            460
        } else if w < self.from.0 || h < self.from.1 {
            380
        } else {
            320
        };
        if reduce {
            self.from = self.to
        }
    }
    pub fn active(&self, t: i64) -> bool {
        t < self.start + self.span && self.span > 0
    }
    pub fn fraction(&self, t: i64) -> f32 {
        if self.span == 0 {
            1.
        } else {
            ((t - self.start) as f32 / self.span as f32).clamp(0., 1.)
        }
    }
    pub fn current(&self, t: i64) -> (f32, f32) {
        let u = self.fraction(t);
        let ease = if self.to.0 > self.from.0 || self.to.1 > self.from.1 {
            // Critically damped approach with a small settling phase, no moving anchor.
            1. - (1. - u).powi(3) * (1. - 1.35 * u)
        } else {
            1. - (1. - u).powi(3)
        };
        (
            self.from.0 + (self.to.0 - self.from.0) * ease,
            self.from.1 + (self.to.1 - self.from.1) * ease,
        )
    }
}
