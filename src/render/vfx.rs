//! Event-driven juice: hit-flash, slash arcs, dust, craters, floating gold,
//! screen shake (SPEC §7.1).

use macroquad::prelude::*;

use crate::sim::{
    lane_y, Side, SimEvent, TraitPulseKind, FIELD_X_MAX, FIELD_X_MIN, FIELD_Y_MAX, FIELD_Y_MIN,
};

use super::text::draw_text_bold;
use super::{CRIMSON, GOLD, SEPIA, VELLUM};

struct SlashArc {
    x: f32,
    y: f32,
    dir: f32,
    age: f32,
    life: f32,
    color: Color,
}

struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    gravity: f32,
    size: f32,
    age: f32,
    life: f32,
    color: Color,
}

struct RingEffect {
    x: f32,
    y: f32,
    max_r: f32,
    age: f32,
    life: f32,
    color: Color,
}

struct ChargeWave {
    side: Side,
    age: f32,
    life: f32,
}

struct FloatingPopup {
    x: f32,
    y: f32,
    text: String,
    age: f32,
    life: f32,
}

#[derive(Default)]
pub struct VfxSystem {
    /// Current screen-shake offset in logical px, applied by the renderer.
    pub shake_x: f32,
    pub shake_y: f32,
    /// Toggleable floating damage/bounty popups.
    pub popups_enabled: bool,
    shake_intensity: f32,
    clock: f32,
    slashes: Vec<SlashArc>,
    particles: Vec<Particle>,
    rings: Vec<RingEffect>,
    charge_waves: Vec<ChargeWave>,
    popups: Vec<FloatingPopup>,
}

impl VfxSystem {
    pub fn new() -> Self {
        Self {
            shake_x: 0.0,
            shake_y: 0.0,
            popups_enabled: true,
            ..Default::default()
        }
    }

    pub fn clear(&mut self) {
        self.shake_x = 0.0;
        self.shake_y = 0.0;
        self.shake_intensity = 0.0;
        self.slashes.clear();
        self.particles.clear();
        self.rings.clear();
        self.charge_waves.clear();
        self.popups.clear();
    }

    /// Consume one fixed-step's SimEvents, spawning particles/shake.
    pub fn ingest(&mut self, events: &[SimEvent]) {
        for ev in events {
            match *ev {
                SimEvent::Spawn { x, lane, charged, side, .. } => {
                    let y = lane_y(lane);
                    let dir = side.dir();
                    let col = if charged { GOLD } else { Color::new(0.75, 0.68, 0.54, 0.7) };
                    for k in 0..3 {
                        let kf = k as f32;
                        self.particles.push(Particle {
                            x: x + dir * 4.0,
                            y: y + (kf - 1.0) * 3.0,
                            vx: dir * (14.0 + kf * 8.0),
                            vy: -10.0 - kf * 6.0,
                            gravity: 20.0,
                            size: if charged { 3.2 } else { 2.2 },
                            age: 0.0,
                            life: 0.35,
                            color: col,
                        });
                    }
                }
                SimEvent::Hit { side, x, y, melee, damage, .. } => {
                    if melee {
                        self.slashes.push(SlashArc {
                            x,
                            y: y - 10.0,
                            dir: side.dir(),
                            age: 0.0,
                            life: 0.18,
                            color: if damage >= 35.0 { GOLD } else { VELLUM },
                        });
                    }
                    let count = if damage >= 35.0 { 5 } else { 3 };
                    for k in 0..count {
                        let kf = k as f32;
                        let angle = -1.2 + kf * 0.6;
                        let spd = 38.0 + kf * 14.0;
                        self.particles.push(Particle {
                            x,
                            y: y - 10.0,
                            vx: side.dir() * spd * angle.cos(),
                            vy: -spd * angle.sin().abs() - 12.0,
                            gravity: 110.0,
                            size: 2.2,
                            age: 0.0,
                            life: 0.28,
                            color: if k % 2 == 0 { GOLD } else { CRIMSON },
                        });
                    }
                }
                SimEvent::Kill { x, y, bounty, killer_side, .. } => {
                    for k in 0..6 {
                        let kf = k as f32;
                        let a = kf * std::f32::consts::TAU / 6.0;
                        self.particles.push(Particle {
                            x,
                            y: y - 8.0,
                            vx: a.cos() * 44.0,
                            vy: a.sin() * 28.0 - 18.0,
                            gravity: 95.0,
                            size: 2.6,
                            age: 0.0,
                            life: 0.42,
                            color: if k % 2 == 0 { SEPIA } else { CRIMSON },
                        });
                    }
                    if self.popups_enabled && bounty > 0 && killer_side == Side::Left {
                        self.popups.push(FloatingPopup {
                            x,
                            y: y - 22.0,
                            text: format!("+{bounty}g"),
                            age: 0.0,
                            life: 0.85,
                        });
                    }
                }
                SimEvent::ProjectileImpact { lane, x, siege, .. } => {
                    let y = lane_y(lane);
                    if siege {
                        self.shake_intensity = (self.shake_intensity + 6.0).min(14.0);
                        self.rings.push(RingEffect {
                            x,
                            y,
                            max_r: 42.0,
                            age: 0.0,
                            life: 0.45,
                            color: GOLD,
                        });
                        for k in 0..10 {
                            let kf = k as f32;
                            let a = kf * std::f32::consts::TAU / 10.0;
                            self.particles.push(Particle {
                                x,
                                y,
                                vx: a.cos() * (55.0 + (k % 3) as f32 * 22.0),
                                vy: a.sin() * 30.0 - 40.0,
                                gravity: 140.0,
                                size: 3.4,
                                age: 0.0,
                                life: 0.48,
                                color: if k % 2 == 0 { Color::new(0.85, 0.35, 0.14, 1.0) } else { SEPIA },
                            });
                        }
                    } else {
                        for k in 0..3 {
                            let kf = k as f32;
                            self.particles.push(Particle {
                                x,
                                y: y - 6.0,
                                vx: (kf - 1.0) * 18.0,
                                vy: -22.0 - kf * 8.0,
                                gravity: 90.0,
                                size: 1.8,
                                age: 0.0,
                                life: 0.25,
                                color: SEPIA,
                            });
                        }
                    }
                }
                SimEvent::Breach { side, lane, .. } => {
                    self.shake_intensity = (self.shake_intensity + 9.0).min(16.0);
                    let x = match side {
                        Side::Left => FIELD_X_MAX,
                        Side::Right => FIELD_X_MIN,
                    };
                    self.rings.push(RingEffect {
                        x,
                        y: lane_y(lane),
                        max_r: 48.0,
                        age: 0.0,
                        life: 0.50,
                        color: CRIMSON,
                    });
                }
                SimEvent::ChargeActivated { side } => {
                    self.shake_intensity = (self.shake_intensity + 8.0).min(15.0);
                    self.charge_waves.push(ChargeWave {
                        side,
                        age: 0.0,
                        life: 0.55,
                    });
                }
                SimEvent::TraitPulse { lane, x, kind, .. } => {
                    let y = lane_y(lane);
                    match kind {
                        TraitPulseKind::SeismicStomp => {
                            self.shake_intensity = (self.shake_intensity + 3.5).min(14.0);
                            self.rings.push(RingEffect {
                                x,
                                y,
                                max_r: 55.0,
                                age: 0.0,
                                life: 0.40,
                                color: Color::new(0.76, 0.55, 0.24, 1.0),
                            });
                            for k in 0..8 {
                                let a = k as f32 * std::f32::consts::TAU / 8.0;
                                self.particles.push(Particle {
                                    x,
                                    y,
                                    vx: a.cos() * 48.0,
                                    vy: a.sin() * 20.0 - 26.0,
                                    gravity: 130.0,
                                    size: 2.8,
                                    age: 0.0,
                                    life: 0.36,
                                    color: SEPIA,
                                });
                            }
                        }
                        TraitPulseKind::NecroticRaise => {
                            self.rings.push(RingEffect {
                                x,
                                y,
                                max_r: 34.0,
                                age: 0.0,
                                life: 0.45,
                                color: Color::new(0.28, 0.78, 0.68, 1.0),
                            });
                            for k in 0..6 {
                                let kf = k as f32;
                                self.particles.push(Particle {
                                    x: x + (kf - 2.5) * 4.0,
                                    y: y - 4.0,
                                    vx: (kf - 2.5) * 6.0,
                                    vy: -34.0 - kf * 4.0,
                                    gravity: 10.0,
                                    size: 2.4,
                                    age: 0.0,
                                    life: 0.50,
                                    color: Color::new(0.32, 0.85, 0.74, 1.0),
                                });
                            }
                        }
                        TraitPulseKind::HellfireBlast => {
                            self.shake_intensity = (self.shake_intensity + 4.0).min(14.0);
                            self.rings.push(RingEffect {
                                x,
                                y,
                                max_r: 50.0,
                                age: 0.0,
                                life: 0.38,
                                color: Color::new(0.95, 0.40, 0.12, 1.0),
                            });
                            for k in 0..8 {
                                let a = k as f32 * std::f32::consts::TAU / 8.0;
                                self.particles.push(Particle {
                                    x,
                                    y: y - 6.0,
                                    vx: a.cos() * 54.0,
                                    vy: a.sin() * 24.0 - 28.0,
                                    gravity: 90.0,
                                    size: 3.0,
                                    age: 0.0,
                                    life: 0.38,
                                    color: if k % 2 == 0 { GOLD } else { Color::new(0.95, 0.35, 0.10, 1.0) },
                                });
                            }
                        }
                        TraitPulseKind::BloodlustKill => {
                            self.rings.push(RingEffect {
                                x,
                                y,
                                max_r: 26.0,
                                age: 0.0,
                                life: 0.30,
                                color: CRIMSON,
                            });
                        }
                    }
                }
                SimEvent::ProjectileFired { .. } | SimEvent::BattleEnded { .. } => {}
            }
        }
    }

    /// Advance particle lifetimes and decay shake.
    pub fn update(&mut self, dt: f32) {
        self.clock += dt;
        self.shake_intensity = (self.shake_intensity - dt * 26.0).max(0.0);
        if self.shake_intensity > 0.05 {
            self.shake_x = (self.clock * 65.0).sin() * self.shake_intensity;
            self.shake_y = (self.clock * 79.0).cos() * self.shake_intensity * 0.65;
        } else {
            self.shake_x = 0.0;
            self.shake_y = 0.0;
        }

        for s in &mut self.slashes {
            s.age += dt;
        }
        self.slashes.retain(|s| s.age < s.life);

        for p in &mut self.particles {
            p.age += dt;
            p.vy += p.gravity * dt;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
        }
        self.particles.retain(|p| p.age < p.life);

        for r in &mut self.rings {
            r.age += dt;
        }
        self.rings.retain(|r| r.age < r.life);

        for w in &mut self.charge_waves {
            w.age += dt;
        }
        self.charge_waves.retain(|w| w.age < w.life);

        for pop in &mut self.popups {
            pop.age += dt;
            pop.y -= 24.0 * dt;
        }
        self.popups.retain(|pop| pop.age < pop.life);
    }

    /// Draw particles/popups in logical space (camera already set).
    pub fn draw(&self) {
        for w in &self.charge_waves {
            let t = (w.age / w.life).clamp(0.0, 1.0);
            let alpha = (1.0 - t) * 0.45;
            let span = FIELD_X_MAX - FIELD_X_MIN;
            let x = match w.side {
                Side::Left => FIELD_X_MIN + span * t,
                Side::Right => FIELD_X_MAX - span * t,
            };
            draw_rectangle(
                x - 18.0,
                FIELD_Y_MIN,
                36.0,
                FIELD_Y_MAX - FIELD_Y_MIN,
                Color::new(GOLD.r, GOLD.g, GOLD.b, alpha),
            );
        }

        for r in &self.rings {
            let t = (r.age / r.life).clamp(0.0, 1.0);
            let alpha = (1.0 - t) * 0.85;
            let radius = 6.0 + r.max_r * t;
            draw_circle(
                r.x,
                r.y,
                radius * 0.65,
                Color::new(r.color.r, r.color.g, r.color.b, alpha * 0.20),
            );
            draw_circle_lines(
                r.x,
                r.y,
                radius,
                2.5 * (1.0 - t * 0.6),
                Color::new(r.color.r, r.color.g, r.color.b, alpha),
            );
        }

        for s in &self.slashes {
            let t = (s.age / s.life).clamp(0.0, 1.0);
            let alpha = 1.0 - t;
            let col = Color::new(s.color.r, s.color.g, s.color.b, alpha);
            let r = 13.0 + t * 5.0;
            let segs = 5;
            let mut prev = vec2(
                s.x + s.dir * r * (-0.9f32).cos(),
                s.y + r * (-0.9f32).sin(),
            );
            for k in 1..=segs {
                let a = -0.9 + 1.8 * (k as f32 / segs as f32);
                let next = vec2(s.x + s.dir * r * a.cos(), s.y + r * a.sin());
                draw_line(prev.x, prev.y, next.x, next.y, 2.4 * alpha + 0.6, col);
                prev = next;
            }
        }

        for p in &self.particles {
            let t = (p.age / p.life).clamp(0.0, 1.0);
            let alpha = 1.0 - t;
            draw_circle(
                p.x,
                p.y,
                p.size * (1.0 - t * 0.4),
                Color::new(p.color.r, p.color.g, p.color.b, p.color.a * alpha),
            );
        }

        for pop in &self.popups {
            let t = (pop.age / pop.life).clamp(0.0, 1.0);
            let alpha = 1.0 - t;
            draw_text_bold(
                &pop.text,
                pop.x - 10.0 + 1.0,
                pop.y + 1.0,
                15.0,
                Color::new(SEPIA.r, SEPIA.g, SEPIA.b, alpha * 0.7),
            );
            draw_text_bold(
                &pop.text,
                pop.x - 10.0,
                pop.y,
                15.0,
                Color::new(GOLD.r, GOLD.g, GOLD.b, alpha),
            );
        }
    }
}
