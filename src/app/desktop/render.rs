//! Animation and cached rendering state for a single window.
use super::*;
use crate::presentation::paint;
use std::collections::HashMap;
// Display interpolation is deliberately separate from the ledger and MCP.
// One task receiving a new event must not finish a sibling's animation.
pub(super) const RESUME_GAP: Ms = 1_300;
// Leave time for the final 100% frame before the completion reminder expires.
pub(super) const FINISH_DEADLINE: Ms = HOLD - 660;
struct Transition {
    from: f32,
    to: f32,
    start: Ms,
    span: Ms,
    finishing: bool,
}

impl Transition {
    fn value(&self, at: Ms, last_frame: Ms, last: f32) -> Option<f32> {
        let age = at.saturating_sub(self.start).max(0);
        let f = (age as f32 / self.span as f32).min(1.);
        let eased = if self.finishing {
            f * f * (3. - 2. * f)
        } else {
            1. - (1. - f).powi(3)
        };
        let target = self.from + (self.to - self.from) * eased;
        let gap = at.saturating_sub(last_frame.max(self.start));
        if self.finishing && gap < RESUME_GAP && age < FINISH_DEADLINE {
            // Several slow frames are different from one long suspension.
            // As the reminder approaches its deadline, allow larger steps.
            let distance = self.to - self.from;
            let catch_up =
                ((age - RESUME_GAP) as f32 / (FINISH_DEADLINE - RESUME_GAP) as f32).clamp(0., 1.);
            let limit = (last + (distance / 8.).max(1.)).max(self.from + distance * catch_up);
            if target > limit + 0.001 {
                return Some(limit);
            }
        }
        (f < 1.).then_some(target.max(last))
    }
}

#[derive(Default)]
pub(super) struct Renderer {
    motion: Motion,
    tip_anchor: Option<(f32, bool)>,
    transitions: HashMap<String, Transition>,
    animating: bool,
    text: draw::Text,
    layers: paint::Layers,
    last_render: Ms,
}
impl Renderer {
    pub(super) fn last_render(&self) -> Ms {
        self.last_render
    }
    pub(super) fn animating(&self) -> bool {
        self.animating
    }
    pub(super) fn fraction(&self, ms: Ms) -> f32 {
        self.motion.fraction(ms)
    }
    pub(super) fn has_cjk(&self) -> bool {
        self.text.has_cjk()
    }

    pub(super) fn update(&mut self, view: &mut View, previous: &[Task], reduced: bool, ms: Ms) {
        let mut transitions = std::mem::take(&mut self.transitions);
        let shown = std::mem::take(&mut view.displayed);
        for t in &view.tasks {
            if t.provider().is_some()
                || reduced
                || !view.online
                || !matches!(t.status, Status::Run | Status::Done)
            {
                continue;
            }
            let Some(old) = previous.iter().find(|p| p.id == t.id && p.turn == t.turn) else {
                // Attach to an already running job at its observed position.
                continue;
            };
            let from = shown.get(&old.key).copied().unwrap_or(old.percent as f32);
            let to = t.percent as f32;
            let change = if t.percent > old.percent {
                let distance = (to - from).max(0.) as Ms;
                let finishing = t.status == Status::Done || (t.answering && t.percent == 98);
                let span = if finishing {
                    460 + (distance * 4).min(300)
                } else {
                    120 + (distance * 7).min(360)
                };
                Transition {
                    from,
                    to,
                    start: ms,
                    span,
                    finishing,
                }
            } else if let Some(running) = transitions.remove(&old.key).filter(|v| v.to == to) {
                running
            } else {
                continue;
            };
            view.displayed.insert(t.key.clone(), from);
            self.transitions.insert(t.key.clone(), change);
        }
    }

    fn advance(&mut self, view: &mut View, t: Ms, last_frame: Ms, reduced: bool) {
        self.transitions.retain(|key, change| {
            let Some(value) = view.displayed.get_mut(key) else {
                return false;
            };
            if let Some(n) = change.value(t, last_frame, *value).filter(|_| !reduced) {
                *value = n;
                true
            } else {
                view.displayed.remove(key);
                false
            }
        });
    }
}

impl Desk {
    fn hover_tip(&mut self, t: Ms) {
        if self.v.page == Page::Mini
            && self.input.tip.is_none()
            && t - self.input.hover_since >= 550
            && !self.input.pressed()
        {
            if let Action::Jump(_, ref turn) = self.v.hot {
                if let Some(task) = self
                    .v
                    .tasks
                    .iter()
                    .find(|task| &task.turn == turn && !task.status.ended())
                {
                    self.input.tip = Some(if self.layout.w < 290. {
                        task.reason(self.v.lang())
                    } else {
                        format!(
                            "{}  ·  {}",
                            task.display_title(self.v.lang()),
                            task.reason(self.v.lang())
                        )
                    });
                    self.dirty = true;
                }
            }
        }
    }
    fn refresh_layout(&mut self) {
        self.layout = self.v.layout(self.screen.logical());
        self.renderer.tip_anchor = None;
        let l = &mut self.layout;
        if let Some(tip) = self
            .input
            .tip
            .as_ref()
            .filter(|_| self.v.page == Page::Mini && !l.ended && !self.v.tasks.is_empty())
        {
            if l.h + 28. <= self.screen.logical().h && l.w > 130. {
                // Grow away from the pointer. In particular a bottom-docked
                // row must remain directly under the original click target.
                let base = self.screen.frame(self.v.cfg.pos, l.w, l.h);
                let above = base.bottom() + 34. * self.screen.unit > self.screen.area.bottom();
                self.renderer.tip_anchor = Some((l.h, above));
                let y = if above {
                    for el in &mut l.elements {
                        el.b.y += 26.;
                    }
                    7.
                } else {
                    l.h - 1.
                };
                l.h += 26.;
                l.elements.push(Element {
                    b: rect(17., y, l.w - 34., 20.),
                    kind: Kind::Label(
                        tip.clone(),
                        12.,
                        false,
                        self.v.appearance.palette().secondary,
                        draw::MID,
                    ),
                    action: Action::None,
                });
            }
        }
    }
    fn position_frame(&mut self, t: Ms, reduced: bool) {
        let l = &self.layout;
        let drag = self.input.dragging();
        self.renderer
            .motion
            .target(l.w, l.h, t, l.ended, reduced, drag);
        let (w, h) = self.renderer.motion.current(t);
        self.frame = self.screen.frame(self.v.cfg.pos, w, h);
        if let Some((base_h, above)) = self.renderer.tip_anchor {
            let base = self.screen.frame(self.v.cfg.pos, w, base_h);
            let area = self.screen.area.inset(8. * self.screen.unit);
            self.frame.y = if above {
                base.bottom() - self.frame.h
            } else {
                base.y
            }
            .clamp(area.y, (area.bottom() - self.frame.h).max(area.y))
            .round();
        }
    }
    // Full-screen notices bypass the normal transition cache. A prior list
    // or settings page must never be blended into the passive surface.
    pub(super) fn show_notice(
        &mut self,
        summary: crate::features::game_mode::Notice,
        host: &mut impl Native,
    ) {
        let (w, pixels) = draw::notice(
            summary,
            self.v.lang(),
            self.v.appearance,
            self.screen.pixels,
            self.screen.logical().w,
            &mut self.renderer.text,
        );
        let frame = self.screen.frame(self.v.cfg.pos, w, 38.);
        host.present(frame, 19. * self.screen.unit, self.screen, true, &pixels);
        host.set_visible(true);
    }

    pub(super) fn reset_overlay(&mut self) {
        self.page(Page::Mini);
        self.input = Default::default();
        self.v.hover = false;
        self.v.displayed.clear();
        self.renderer.layers = Default::default();
        self.renderer.motion = Default::default();
        self.renderer.transitions.clear();
        self.renderer.animating = false;
    }
    pub fn render(&mut self, t: Ms) -> Option<Pixmap> {
        if self.last_save.is_some_and(|a| t >= a) {
            self.save()
        }
        self.hover_tip(t);
        if !self.dirty && !self.renderer.animating {
            return None;
        }
        let invalid = self.dirty || !self.v.displayed.is_empty();
        let last_frame = std::mem::replace(&mut self.renderer.last_render, t);
        let reduced = self.v.cfg.reduce_motion || self.system_reduce;
        if self.dirty || self.layout.elements.is_empty() {
            self.refresh_layout();
        }
        self.renderer.advance(&mut self.v, t, last_frame, reduced);
        self.position_frame(t, reduced);
        self.dirty = false;
        self.renderer.animating = self.renderer.motion.active(t) || !self.v.displayed.is_empty();
        Some(self.renderer.layers.compose(
            &self.v,
            &self.layout,
            &mut self.renderer.text,
            paint::Frame {
                size: (
                    self.frame.w / self.screen.unit,
                    self.frame.h / self.screen.unit,
                ),
                density: self.screen.pixels,
                fraction: self.renderer.motion.fraction(t),
                invalid,
            },
        ))
    }
    pub(super) fn delay(&self, at: Ms) -> u32 {
        if self.renderer.animating {
            return 15;
        }
        if self.input.pressed() || self.v.page != Page::Mini {
            return 50;
        }
        if self.v.hover || self.last_save.is_some() {
            return 100;
        }
        if !self.v.online && at < 3000 {
            return 200;
        }
        1500
    }
}
