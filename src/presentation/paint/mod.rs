//! Layer caching, shell composition and transitions.
mod elements;
mod tasks;

use crate::{
    presentation::draw::{Canvas, Text},
    presentation::layout::{Action, Kind, Layout, View},
    shared::geometry::{rect, Rect},
};
use tiny_skia::{FillRule, Mask, Pixmap, PixmapPaint, Transform};

/// Keep the previous foreground while the shell resizes. The avatar is a
/// separate element so it moves between anchors instead of blinking or doubling.
#[derive(Default)]
pub struct Layers {
    front: Option<Layer>,
    back: Option<Layer>,
}
struct Layer {
    pix: Pixmap,
    face: Option<Rect>,
    density: f32,
}
pub struct Frame {
    pub size: (f32, f32),
    pub density: f32,
    pub fraction: f32,
    pub invalid: bool,
}
impl Layers {
    pub fn compose(&mut self, v: &View, l: &Layout, text: &mut Text, frame: Frame) -> Pixmap {
        text.set_language(v.lang());
        self.refresh(v, l, text, &frame);
        let Frame { size, density, .. } = frame;
        let mut bg = Canvas::new(size.0, size.1, density, text, v.appearance);
        let r = l.r.min(size.0 / 2.).min(size.1 / 2.);
        bg.glass(r, v.cfg.transparency, v.reduce_transparency, v.native_blur);
        let fade = self.blend_layers(&mut bg, &frame, r);
        self.draw_face(&mut bg, v, &frame, fade);
        bg.pix
    }

    fn refresh(&mut self, v: &View, l: &Layout, text: &mut Text, frame: &Frame) {
        let Frame {
            density,
            fraction,
            invalid,
            ..
        } = *frame;
        let changing = self.front.as_ref().is_none_or(|b| {
            b.pix.width() != (l.w * density).round() as u32
                || b.pix.height() != (l.h * density).round() as u32
                || b.density != density
        });
        if changing && fraction < 1. {
            self.back = self.front.take()
        }
        if changing || invalid {
            let mut layer = Canvas::new(l.w, l.h, density, text, v.appearance);
            elements::paint(v, l, &mut layer);
            let face = l
                .elements
                .iter()
                .find(|e| matches!(e.kind, Kind::Face))
                .map(|e| e.b);
            self.front = Some(Layer {
                pix: layer.pix,
                face,
                density,
            });
        }
        if fraction >= 1. {
            self.back = None
        }
    }
    fn blend_layers(&self, bg: &mut Canvas<'_>, frame: &Frame, r: f32) -> f32 {
        let Frame {
            size,
            density,
            fraction,
            ..
        } = *frame;
        let front = self.front.as_ref().expect("current foreground");
        let mask = if self.back.is_some() {
            let mut m = Mask::new(bg.pix.width(), bg.pix.height()).unwrap();
            if let Some(path) = crate::presentation::draw::rounded(
                rect(0., 0., size.0, size.1).inset(0.75),
                r - 0.75,
            ) {
                m.fill_path(
                    &path,
                    FillRule::Winding,
                    true,
                    Transform::from_scale(density, density),
                );
            }
            Some(m)
        } else {
            None
        };
        let mut blend = |items: &Layer, opacity: f32| {
            if opacity <= 0. {
                return;
            }
            let x = ((bg.pix.width() as f32 - items.pix.width() as f32) * 0.5).round() as i32;
            let y = ((bg.pix.height() as f32 - items.pix.height() as f32) * 0.5).round() as i32;
            let p = PixmapPaint {
                opacity,
                ..Default::default()
            };
            bg.pix.draw_pixmap(
                x,
                y,
                items.pix.as_ref(),
                &p,
                Transform::identity(),
                mask.as_ref(),
            );
        };
        let a = if self.back.is_none() {
            1.
        } else {
            (fraction / 0.66).clamp(0., 1.)
        };
        let fade = a * a * (3. - 2. * a);
        if let Some(old) = self.back.as_ref() {
            blend(old, 1. - fade)
        }
        blend(front, fade);
        fade
    }
    fn draw_face(&self, bg: &mut Canvas<'_>, v: &View, frame: &Frame, fade: f32) {
        let Frame { size, fraction, .. } = *frame;
        let front = self.front.as_ref().expect("current foreground");
        let previous = self.back.as_ref().and_then(|p| p.face);
        let b = match (previous, front.face) {
            (Some(prev), Some(cur)) => {
                let f = 1. - (1. - fraction).powi(3);
                let mix = |a: f32, b: f32| a + (b - a) * f;
                Some(rect(
                    mix(prev.x, cur.x),
                    mix(prev.y, cur.y),
                    mix(prev.w, cur.w),
                    mix(prev.h, cur.h),
                ))
            }
            (Some(old), None) if fade < 0.5 => Some(old),
            (None, Some(_)) if self.back.is_some() && fade < 0.5 => None,
            (_, result) => result,
        };
        if let Some(b) = b.filter(|b| b.right() <= size.0 + 1. && b.bottom() <= size.1 + 1.) {
            bg.avatar(b, v.avatar.as_ref());
            if v.hot == Action::Avatar {
                bg.rim(
                    b,
                    if v.avatar.is_some() {
                        b.w * 0.5
                    } else {
                        b.w * 0.3
                    },
                    1.35,
                    0.97,
                )
            }
        }
    }
}
pub fn render(
    v: &View,
    l: &Layout,
    text: &mut Text,
    density: f32,
    size: (f32, f32),
    fraction: f32,
) -> Pixmap {
    Layers::default().compose(
        v,
        l,
        text,
        Frame {
            size,
            density,
            fraction,
            invalid: true,
        },
    )
}
