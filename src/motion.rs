use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Idle,
    Blink,
    Enter,
    Leave,
    Swallow,
    Burst,
    Fly,
    Squash,
    Angry,
}

impl Action {
    pub fn seconds(self) -> f32 {
        match self {
            Self::Idle => 0.0,
            Self::Blink => 1.65,
            Self::Enter | Self::Leave => 1.82,
            Self::Swallow => 0.58,
            Self::Fly => 0.34,
            Self::Squash => 0.32,
            Self::Angry => 2.0,
            Self::Burst => 1.32,
        }
    }
}

pub fn orbit(progress: f32, anchor: (i32, i32), bounds: [i32; 4], size: (i32, i32)) -> (i32, i32) {
    let track = |phase: f32| {
        let angle = (0.14 + phase) * TAU;
        let axis = |v: f32, start: i32, end: i32, pet: i32| {
            (start + end - pet) as f32 / 2.0
                + (end - start - pet - 24).max(0) as f32 / 2.0 * v.signum() * v.abs().powf(0.6)
        };
        (
            axis(angle.cos(), bounds[0], bounds[2], size.0),
            axis(angle.sin(), bounds[1], bounds[3], size.1),
        )
    };
    let p = progress.clamp(0.0, 1.0);
    let point = if (0.125..=0.875).contains(&p) {
        track((p - 0.125) / 0.75)
    } else {
        let t = p.min(1.0 - p) / 0.125;
        let smooth = t * t * (3.0 - 2.0 * t);
        let first = track(0.0);
        (
            anchor.0 as f32 + (first.0 - anchor.0 as f32) * smooth,
            anchor.1 as f32 + (first.1 - anchor.1 as f32) * smooth,
        )
    };
    (point.0.round() as i32, point.1.round() as i32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wall {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Copy)]
pub struct Launch {
    origin: (i32, i32),
    contact: (i32, i32),
    wall: Wall,
    sides: (i32, i32),
    floor: i32,
    top: i32,
    height: f32,
    arc: f32,
    speed: f32,
    flight: f32,
    fall: f32,
}

impl Launch {
    const CRUSH: f32 = 0.065;
    const RELEASE: f32 = 0.26;
    const LANDING: f32 = 0.20;

    pub fn new(origin: (i32, i32), pull: (i32, i32), bounds: [i32; 4], size: (i32, i32)) -> Self {
        let floor = (bounds[3] - size.1).max(bounds[1]);
        let right = (bounds[2] - size.0).max(bounds[0]);
        let origin = (
            origin.0.clamp(bounds[0], right),
            origin.1.clamp(bounds[1], floor),
        );
        let (contact, wall) = impact(origin, pull, bounds, size);
        let height = size.1 as f32;
        let travel = ((contact.0 - origin.0) as f32).hypot((contact.1 - origin.1) as f32);
        let spring = (pull.0 as f32).hypot(pull.1 as f32);
        let flight =
            (0.11 + (travel / height).sqrt() * 0.105) / (1. + 0.20 * (spring / height).min(2.));
        let speed =
            (0.48 + (spring / (2.1 * height)).min(0.37) + (travel / height).min(6.) * 0.025)
                .min(1.);
        let drop = (floor - contact.1) as f32;
        Self {
            origin,
            contact,
            wall,
            sides: (bounds[0], right),
            floor,
            top: bounds[1],
            height,
            arc: (travel * 0.14)
                .min(height * 0.31)
                .min((origin.1.max(contact.1) - bounds[1]) as f32 / 4.),
            speed,
            flight: flight.clamp(0.12, 0.51),
            fall: (2. * drop / (height * 13.)).sqrt().clamp(0.12, 0.94),
        }
    }

    pub fn duration(self, action: Action) -> f32 {
        match action {
            Action::Fly => self.flight,
            Action::Squash if self.wall == Wall::Bottom => Self::RELEASE + Self::LANDING,
            Action::Squash => Self::RELEASE.max(Self::CRUSH + self.fall) + Self::LANDING,
            _ => action.seconds(),
        }
    }

    pub fn fly(self, t: f32) -> (i32, i32) {
        let lerp = |a: i32, b: i32| a as f32 + (b - a) as f32 * t;
        (
            lerp(self.origin.0, self.contact.0).round() as i32,
            (lerp(self.origin.1, self.contact.1) - 4. * self.arc * t * (1. - t)).round() as i32,
        )
    }

    pub fn rest(self) -> (i32, i32) {
        (self.contact.0, self.floor)
    }

    pub fn settle(self, t: f32) -> ((i32, i32), (Wall, f32)) {
        let time = t * self.duration(Action::Squash);
        let crush = compression(time, Self::CRUSH, Self::RELEASE) * self.speed;
        let fall = ((time - Self::CRUSH) / self.fall).clamp(0., 1.);
        let lands = if self.wall == Wall::Bottom {
            Self::RELEASE
        } else {
            Self::CRUSH + self.fall
        };
        let landing = time - lands;
        let secondary = compression(landing, 0.038, Self::LANDING) * self.speed * 0.38;
        let rebound_t = ((time - Self::CRUSH) / (Self::RELEASE - Self::CRUSH)).clamp(0., 1.);
        let rebound = 4. * rebound_t * (1. - rebound_t) * self.height * 0.086 * self.speed;
        let x = match self.wall {
            Wall::Left => self.contact.0 + rebound.round() as i32,
            Wall::Right => self.contact.0 - rebound.round() as i32,
            _ => self.contact.0,
        };
        let travel = (self.floor - self.contact.1) as f32;
        let y = self.contact.1 as f32 + travel * fall.powi(2)
            - if self.wall == Wall::Bottom {
                rebound
            } else {
                0.
            };
        let pose = if secondary > crush {
            (Wall::Bottom, secondary)
        } else {
            (self.wall, crush)
        };
        (
            (
                x.clamp(self.sides.0, self.sides.1),
                (y.round() as i32).clamp(self.top, self.floor),
            ),
            pose,
        )
    }
}

fn compression(time: f32, peak: f32, end: f32) -> f32 {
    if time < peak {
        let p = (time / peak).clamp(0., 1.);
        1. - (1. - p).powi(2)
    } else {
        (1. - (time - peak) / (end - peak)).max(0.).powi(2)
    }
}

/// Intersect the release ray with the work area available to the sprite origin.
pub fn impact(
    origin: (i32, i32),
    pull: (i32, i32),
    bounds: [i32; 4],
    size: (i32, i32),
) -> ((i32, i32), Wall) {
    let (dx, dy) = (-pull.0 as f32, -pull.1 as f32);
    let distance = |p: i32, d: f32, lo: i32, hi: i32| {
        if d == 0. {
            return f32::INFINITY;
        }
        ((if d > 0. { hi.max(lo) } else { lo }) - p) as f32 / d
    };
    let tx = distance(origin.0, dx, bounds[0], bounds[2] - size.0);
    let ty = distance(origin.1, dy, bounds[1], bounds[3] - size.1);
    let t = tx.min(ty).max(0.);
    (
        (
            origin.0 + (dx * t).round() as i32,
            origin.1 + (dy * t).round() as i32,
        ),
        if tx <= ty {
            if dx > 0. {
                Wall::Right
            } else {
                Wall::Left
            }
        } else if dy > 0. {
            Wall::Bottom
        } else {
            Wall::Top
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn elastic_hits_first_work_area_edge() {
        let hit = |pull| impact((-500, 200), pull, [-1000, 40, 0, 800], (100, 100));
        assert_eq!(hit((8, 0)), ((-1000, 200), Wall::Left));
        assert_eq!(hit((-9, 0)), ((-100, 200), Wall::Right));
        assert_eq!(hit((3, 8)), ((-560, 40), Wall::Top));
        assert_eq!(hit((-2, -5)), ((-300, 700), Wall::Bottom));
        let bounds = [-1000, 40, 0, 800];
        let size = (100, 100);
        let side = Launch::new((-500, 200), (320, 0), bounds, size);
        assert_eq!(side.fly(1.), (-1000, 200));
        assert!(side.fly(0.50).1 < 200);
        let at =
            |launch: Launch, seconds: f32| launch.settle(seconds / launch.duration(Action::Squash));
        let (_, peak) = at(side, Launch::CRUSH);
        assert_eq!(peak.0, Wall::Left);
        assert!(peak.1 > 0.7 && at(side, 0.14).1 .1 < peak.1);
        assert!(at(side, 0.14).0 .0 > -1000);
        let y = |seconds| at(side, seconds).0 .1;
        assert!(y(0.45) - y(0.30) > y(0.30) - y(0.15));
        assert_eq!(
            at(side, Launch::CRUSH + side.fall + 0.038).1 .0,
            Wall::Bottom
        );
        assert_eq!(side.settle(1.).0, (-1000, 700));

        let floor = Launch::new((-500, 500), (0, -260), bounds, size);
        assert_eq!(floor.fly(1.), (-500, 700));
        assert!(at(floor, 0.15).0 .1 < 700);
        assert_eq!(floor.settle(1.).0, floor.fly(1.));

        let ceiling = Launch::new((-500, 200), (0, 260), bounds, size);
        assert_eq!(ceiling.fly(1.), (-500, 40));
        assert_eq!(at(ceiling, Launch::CRUSH).1 .0, Wall::Top);
        assert_eq!(ceiling.settle(1.).0, (-500, 700));
    }
    #[test]
    fn orbit_returns_to_anchor_on_secondary_monitor() {
        for p in [0.0, 1.0] {
            assert_eq!(
                orbit(p, (-350, 80), [-1920, 0, 0, 1080], (200, 193)),
                (-350, 80)
            );
        }
    }
}
