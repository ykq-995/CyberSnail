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
            Self::Swallow => 0.36,
            Self::Fly => 0.34,
            Self::Squash => 0.32,
            Self::Angry => 2.0,
            Self::Burst => 0.66,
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
