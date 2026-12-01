use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Idle,
    Blink,
    Enter,
    Leave,
    Swallow,
    Burst,
}

impl Action {
    pub fn seconds(self) -> f32 {
        match self {
            Self::Idle => 0.0,
            Self::Blink => 1.65,
            Self::Enter | Self::Leave => 1.82,
            Self::Swallow => 0.36,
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

#[cfg(test)]
mod tests {
    use super::*;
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
