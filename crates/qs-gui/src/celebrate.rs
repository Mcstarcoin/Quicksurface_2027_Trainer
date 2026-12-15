//! Confetti, reward toasts and level-up / badge cards.

use std::collections::VecDeque;

use egui::{Color32, Id, LayerId, Order, Pos2, Rect, RichText, Vec2};

use crate::backend::Reward;

const COLORS: [Color32; 6] = [
    Color32::from_rgb(0xF2, 0x55, 0x55),
    Color32::from_rgb(0xFF, 0xB0, 0x20),
    Color32::from_rgb(0x3D, 0xC1, 0x6B),
    Color32::from_rgb(0x2E, 0x8B, 0xF0),
    Color32::from_rgb(0xA6, 0x5C, 0xF0),
    Color32::from_rgb(0xFF, 0x6F, 0xC8),
];

struct Particle {
    pos: Pos2,
    vel: Vec2,
    spin: f32,
    angle: f32,
    life: f32,
    color: Color32,
}

/// Small deterministic random source, so confetti needs no extra crate.
struct Lcg(u64);

impl Lcg {
    fn next_f32(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32) / ((1u64 << 24) as f32)
    }
}

pub struct Toast {
    pub text: String,
    pub age: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub icon: String,
    pub title: String,
    pub subtitle: String,
}

pub struct Celebrations {
    particles: Vec<Particle>,
    rng: Lcg,
    pub toasts: Vec<Toast>,
    pub cards: VecDeque<Card>,
    pub enabled: bool,
    /// Burst requested; placed at the top of the screen on the next frame.
    pending_burst: usize,
}

impl Default for Celebrations {
    fn default() -> Self {
        Self {
            particles: Vec::new(),
            rng: Lcg(0x5EED),
            toasts: Vec::new(),
            cards: VecDeque::new(),
            enabled: true,
            pending_burst: 0,
        }
    }
}

impl Celebrations {
    pub fn is_active(&self) -> bool {
        !self.particles.is_empty() || !self.toasts.is_empty() || self.pending_burst > 0
    }

    pub fn burst(&mut self, count: usize) {
        if self.enabled {
            self.pending_burst += count;
        }
    }

    /// Turn engine rewards into things on screen.
    pub fn handle(&mut self, rewards: &[Reward]) {
        let mut xp = 0;
        for r in rewards {
            match r {
                Reward::Xp { amount, .. } => xp += amount,
                Reward::LevelUp { level, title } => {
                    self.cards.push_back(Card {
                        icon: "⬆".into(),
                        title: format!("Level {level}!"),
                        subtitle: format!("You are now a {title}."),
                    });
                    self.burst(160);
                }
                Reward::Badge(b) => {
                    self.cards.push_back(Card {
                        icon: b.icon.clone(),
                        title: format!("Badge earned: {}", b.title),
                        subtitle: b.description.clone(),
                    });
                    self.burst(100);
                }
                Reward::Streak { days } if *days > 1 => {
                    self.toasts.push(Toast {
                        text: format!("🔥 {days}-day streak!"),
                        age: 0.0,
                    });
                }
                Reward::Streak { .. } => {}
                Reward::Note(text) => self.toasts.push(Toast {
                    text: text.clone(),
                    age: 0.0,
                }),
            }
        }
        if xp != 0 {
            self.toasts.push(Toast {
                text: format!("{xp:+} XP"),
                age: 0.0,
            });
        }
    }

    fn spawn(&mut self, screen: Rect, count: usize) {
        for _ in 0..count {
            let x = screen.left() + self.rng.next_f32() * screen.width();
            let vx = (self.rng.next_f32() - 0.5) * 300.0;
            let vy = 80.0 + self.rng.next_f32() * 260.0;
            let color = COLORS[(self.rng.next_f32() * COLORS.len() as f32) as usize % COLORS.len()];
            self.particles.push(Particle {
                pos: Pos2::new(x, screen.top() - 10.0 - self.rng.next_f32() * 120.0),
                vel: Vec2::new(vx, vy),
                spin: (self.rng.next_f32() - 0.5) * 12.0,
                angle: self.rng.next_f32() * std::f32::consts::TAU,
                life: 2.5 + self.rng.next_f32() * 1.5,
                color,
            });
        }
    }

    pub fn step(&mut self, dt: f32, screen: Rect) {
        if self.pending_burst > 0 {
            let n = std::mem::take(&mut self.pending_burst);
            self.spawn(screen, n);
        }
        for p in &mut self.particles {
            p.vel.y += 300.0 * dt;
            p.vel.x *= 1.0 - 0.6 * dt;
            p.pos += p.vel * dt;
            p.angle += p.spin * dt;
            p.life -= dt;
        }
        self.particles
            .retain(|p| p.life > 0.0 && p.pos.y < screen.bottom() + 20.0);
        for t in &mut self.toasts {
            t.age += dt;
        }
        self.toasts.retain(|t| t.age < 2.5);
    }

    /// Paint confetti and toasts over everything, and show the front card.
    pub fn show(&mut self, ctx: &egui::Context) {
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        let screen = ctx.content_rect();
        self.step(dt, screen);

        let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("confetti")));
        for p in &self.particles {
            let (s, c) = p.angle.sin_cos();
            let w = Vec2::new(c, s) * 5.0;
            let h = Vec2::new(-s, c) * 2.5;
            let alpha = (p.life.min(1.0) * 255.0) as u8;
            let col = Color32::from_rgba_unmultiplied(p.color.r(), p.color.g(), p.color.b(), alpha);
            painter.add(egui::Shape::convex_polygon(
                vec![p.pos - w - h, p.pos + w - h, p.pos + w + h, p.pos - w + h],
                col,
                egui::Stroke::NONE,
            ));
        }

        for (i, t) in self.toasts.iter().enumerate() {
            let alpha = ((2.5 - t.age).min(0.5) / 0.5 * 255.0) as u8;
            let pos =
                screen.right_bottom() + Vec2::new(-24.0, -24.0 - i as f32 * 36.0 - t.age * 12.0);
            let galley = painter.layout_no_wrap(
                t.text.clone(),
                egui::FontId::proportional(18.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
            );
            let rect = Rect::from_min_size(
                pos - galley.size() - Vec2::splat(10.0),
                galley.size() + Vec2::splat(20.0),
            );
            painter.rect_filled(
                rect,
                10.0,
                Color32::from_rgba_unmultiplied(0x2E, 0x8B, 0xF0, alpha),
            );
            painter.galley(rect.min + Vec2::splat(10.0), galley, Color32::WHITE);
        }

        if let Some(card) = self.cards.front().cloned() {
            let mut close = false;
            egui::Modal::new(Id::unique("celebration-card")).show(ctx, |ui| {
                ui.set_width(320.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(crate::widgets::icon_or_medal(ui, &card.icon)).size(56.0),
                    );
                    ui.add_space(4.0);
                    ui.heading(RichText::new(&card.title).strong());
                    ui.label(&card.subtitle);
                    ui.add_space(12.0);
                    let b = ui.add(
                        egui::Button::new(RichText::new("Nice!").size(16.0))
                            .min_size(Vec2::new(120.0, 32.0)),
                    );
                    if b.clicked()
                        || ui.input(|i| {
                            i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape)
                        })
                    {
                        close = true;
                    }
                });
            });
            if close {
                self.cards.pop_front();
            }
        }

        if self.is_active() {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::BadgeInfo;

    #[test]
    fn rewards_become_toasts_cards_and_confetti() {
        let mut c = Celebrations::default();
        c.handle(&[
            Reward::Xp {
                amount: 50,
                reason: "".into(),
            },
            Reward::Xp {
                amount: 10,
                reason: "".into(),
            },
            Reward::LevelUp {
                level: 2,
                title: "Point Cloud Rookie".into(),
            },
            Reward::Badge(BadgeInfo {
                id: "b".into(),
                title: "B".into(),
                description: "d".into(),
                icon: "*".into(),
            }),
        ]);
        assert_eq!(c.toasts.len(), 1);
        assert_eq!(c.toasts[0].text, "+60 XP");
        assert_eq!(c.cards.len(), 2);
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        c.step(0.016, screen);
        assert_eq!(c.particles.len(), 260);
        for _ in 0..400 {
            c.step(0.016, screen);
        }
        assert!(c.particles.is_empty());
        assert!(c.toasts.is_empty());
    }

    #[test]
    fn disabled_means_no_confetti() {
        let mut c = Celebrations {
            enabled: false,
            ..Default::default()
        };
        c.burst(50);
        assert!(!c.is_active());
    }
}
