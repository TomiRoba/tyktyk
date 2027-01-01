//! Pure animation maths: how the stick leans after the cursor and how the hand taps.

/// Two clicks closer than this belong to one series and raise its energy.
const SERIES_GAP: f64 = 0.42;
pub const MAX_LEVEL: f32 = 5.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// The stick is "held" somewhere below the screen. The grip trails the cursor on a spring,
/// so the hand leans into fast moves and swings back.
#[derive(Default)]
pub struct Tilt {
    grip: f32,
    vel: f32,
    ready: bool,
}

impl Tilt {
    const OMEGA: f32 = 15.0;
    const ZETA: f32 = 0.82;
    const LIMIT: f32 = 1.3;

    fn target(x: f32, b: Bounds) -> f32 {
        let w = b.right - b.left;
        (x + 0.25 * w).clamp(b.left + 0.12 * w, b.right + 0.06 * w)
    }

    pub fn reset(&mut self) {
        self.ready = false;
    }

    /// Returns the lean in radians (positive leans the hand to the left) and whether it has settled.
    pub fn step(&mut self, (x, y): (f32, f32), b: Bounds, dt: f32) -> (f32, bool) {
        let target = Self::target(x, b);
        if !self.ready {
            self.grip = target;
            self.vel = 0.0;
            self.ready = true;
        }
        let mut left = dt.clamp(0.0, 0.05);
        while left > 0.0 {
            let h = left.min(1.0 / 240.0);
            let acc = Self::OMEGA * Self::OMEGA * (target - self.grip)
                - 2.0 * Self::ZETA * Self::OMEGA * self.vel;
            self.vel += acc * h;
            self.grip += self.vel * h;
            left -= h;
        }
        let settled = (target - self.grip).abs() < 0.5 && self.vel.abs() < 4.0;
        if settled {
            self.grip = target;
            self.vel = 0.0;
        }
        let grip_y = b.bottom + 0.14 * (b.bottom - b.top);
        let angle = (self.grip - x).atan2((grip_y - y).max(1.0));
        (angle.clamp(-Self::LIMIT, Self::LIMIT), settled)
    }
}

/// Counts quick clicks and turns them, together with the mood slider, into a tap level 0..=5.
#[derive(Default)]
pub struct Series {
    count: u32,
    last: f64,
}

impl Series {
    pub fn press(&mut self, now: f64, mood: f32) -> Hit {
        self.count = if self.count > 0 && now - self.last <= SERIES_GAP { self.count + 1 } else { 1 };
        self.last = now;
        let mood = mood.clamp(0.0, 1.0);
        let base = ((mood - 0.5) * 2.0).max(0.0) * MAX_LEVEL;
        let level = (base + mood * 2.0 * (self.count - 1) as f32).min(MAX_LEVEL).min(mood * 10.0);
        let flash = level.round() as u8;
        // Once the top is reached, keep the long series varied.
        let flash = if flash == 5 { [5, 3, 4][(self.count % 3) as usize] } else { flash };
        Hit { energy: level / MAX_LEVEL, flash }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// 0 is a shy touch, 1 is a full smack.
    pub energy: f32,
    /// 0 means no flash, 1..=5 picks the burst.
    pub flash: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Radians the stick is drawn back from the target.
    pub swing: f32,
    pub scale: f32,
}

impl Pose {
    pub const REST: Pose = Pose { swing: 0.0, scale: 1.0 };
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Idle,
    Raise,
    Smack,
    Recoil,
}

pub struct Tap {
    phase: Phase,
    since: f64,
    from: Pose,
    pose: Pose,
    hit: Hit,
    next: Option<Hit>,
}

impl Default for Tap {
    fn default() -> Self {
        Tap {
            phase: Phase::Idle,
            since: 0.0,
            from: Pose::REST,
            pose: Pose::REST,
            hit: Hit { energy: 0.0, flash: 0 },
            next: None,
        }
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Tap {
    fn raise_time(&self) -> f64 {
        0.058 + 0.022 * self.hit.energy as f64
    }
    fn smack_time(&self) -> f64 {
        0.052 + 0.008 * self.hit.energy as f64
    }
    fn recoil_time(&self) -> f64 {
        0.18 + 0.16 * self.hit.energy as f64
    }
    fn raised(&self) -> Pose {
        Pose { swing: 0.06 + 0.15 * self.hit.energy, scale: 1.09 + 0.18 * self.hit.energy }
    }
    fn squash(&self) -> f32 {
        0.03 + 0.07 * self.hit.energy
    }

    pub fn idle(&self) -> bool {
        self.phase == Phase::Idle
    }

    fn enter(&mut self, phase: Phase, at: f64) {
        self.phase = phase;
        self.since = at;
        self.from = self.pose;
    }

    pub fn press(&mut self, hit: Hit, now: f64) {
        match self.phase {
            Phase::Idle | Phase::Recoil => {
                self.hit = hit;
                self.enter(Phase::Raise, now);
            }
            // A click that lands mid-air hurries the current tap and queues one more.
            Phase::Raise => {
                self.enter(Phase::Smack, now);
                self.next = Some(hit);
            }
            Phase::Smack => self.next = Some(hit),
        }
    }

    /// Advances to `now`; returns the pose and the hit that landed since the last call, if any.
    pub fn step(&mut self, now: f64) -> (Pose, Option<Hit>) {
        let mut landed = None;
        loop {
            let t = (now - self.since).max(0.0);
            match self.phase {
                Phase::Idle => {
                    self.pose = Pose::REST;
                    break;
                }
                Phase::Raise => {
                    let (d, to) = (self.raise_time(), self.raised());
                    if t >= d {
                        self.pose = to;
                        self.enter(Phase::Smack, self.since + d);
                        continue;
                    }
                    let u = (t / d) as f32;
                    let k = 1.0 - (1.0 - u) * (1.0 - u);
                    self.pose = Pose {
                        swing: mix(self.from.swing, to.swing, k),
                        scale: mix(self.from.scale, to.scale, k),
                    };
                    break;
                }
                Phase::Smack => {
                    let d = self.smack_time();
                    let to = Pose { swing: 0.0, scale: 1.0 - self.squash() };
                    if t >= d {
                        self.pose = to;
                        landed = Some(self.hit);
                        let at = self.since + d;
                        if let Some(next) = self.next.take() {
                            self.hit = next;
                            self.enter(Phase::Raise, at);
                        } else {
                            self.enter(Phase::Recoil, at);
                        }
                        continue;
                    }
                    let u = (t / d) as f32;
                    self.pose = Pose {
                        swing: mix(self.from.swing, to.swing, u * u),
                        scale: mix(self.from.scale, to.scale, u * u),
                    };
                    break;
                }
                Phase::Recoil => {
                    let d = self.recoil_time();
                    if t >= d {
                        self.phase = Phase::Idle;
                        continue;
                    }
                    let u = (t / d) as f32;
                    let fade = (-4.0 * u).exp() * (1.0 - u);
                    let wave = u * std::f32::consts::TAU * 1.25;
                    self.pose = Pose {
                        swing: 0.22 * self.raised().swing * fade * wave.sin().abs(),
                        scale: 1.0 - self.squash() * fade * wave.cos(),
                    };
                    break;
                }
            }
        }
        (self.pose, landed)
    }
}

/// Burst animation: pops out fast, then fades. Returns (scale, opacity), or None when over.
pub fn flash_at(age: f64) -> Option<(f32, f32)> {
    let u = (age / 0.32) as f32;
    if !(0.0..1.0).contains(&u) {
        return None;
    }
    let scale = 0.2 + 0.8 * (1.0 - (1.0 - u).powi(3));
    let alpha = (u / 0.12).min(1.0) * ((1.0 - u) / 0.5).min(1.0);
    Some((scale, alpha))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Bounds = Bounds { left: 0.0, top: 0.0, right: 1920.0, bottom: 1080.0 };

    #[test]
    fn series_climbs_and_resets() {
        let mut s = Series::default();
        let flashes: Vec<u8> = (0..6).map(|i| s.press(10.0 + i as f64 * 0.2, 0.5).flash).collect();
        assert_eq!(&flashes[..5], &[0, 1, 2, 3, 4]);
        assert!(flashes[5] >= 3);
        assert_eq!(s.press(20.0, 0.5).flash, 0);
    }

    #[test]
    fn mood_sets_the_range() {
        let mut shy = Series::default();
        assert!((0..10).all(|i| shy.press(i as f64 * 0.1, 0.0).energy == 0.0));
        assert_eq!(Series::default().press(1.0, 1.0).energy, 1.0);
    }

    #[test]
    fn every_queued_click_lands_and_tap_ends() {
        let mut tap = Tap::default();
        let hit = Hit { energy: 0.5, flash: 2 };
        tap.press(hit, 0.0);
        tap.press(hit, 0.02);
        let mut landed = 0;
        for i in 0..200 {
            landed += tap.step(i as f64 * 0.005).1.is_some() as u32;
        }
        assert_eq!(landed, 2);
        assert!(tap.idle());
        assert_eq!(tap.step(2.0).0, Pose::REST);
    }

    #[test]
    fn tilt_settles_so_the_overlay_can_sleep() {
        let mut t = Tilt::default();
        t.step((200.0, 500.0), SCREEN, 0.016);
        let (_, settled) = t.step((1500.0, 500.0), SCREEN, 0.016);
        assert!(!settled);
        let frames = (0..400).take_while(|_| !t.step((1500.0, 500.0), SCREEN, 0.016).1).count();
        assert!(frames < 90, "took {frames} frames");
    }
}
