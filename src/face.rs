use crate::{
    effects::{mix, Effects},
    eyes::TIPS,
    motion::Action,
};

type Point = (f32, f32);
const ART: f32 = 220. / 400.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Calm,
    Fear,
    Brace,
    Angry,
    Savor,
}

impl Face {
    pub fn during(action: Action, pulling: bool) -> Self {
        match action {
            Action::Angry => Self::Angry,
            Action::Fly | Action::Squash => Self::Brace,
            Action::Burst => Self::Savor,
            _ if pulling => Self::Fear,
            _ => Self::Calm,
        }
    }

    pub fn skin(self, sprite: &[u32], size: (i32, i32), x: i32, y: i32, (sx, sy): Point) -> u32 {
        let (w, h) = size;
        let original = sprite[(y * w + x) as usize];
        if original >> 24 == 0 || !(65. ..115.).contains(&sx) || !(209. ..235.).contains(&sy) {
            return original;
        }
        // Reconstruct the skin over the painted smile before applying the new mouth.
        let top_row = 208. + (sx - 80.).clamp(0., 28.) * 0.075;
        let bottom_row = 233.;
        let sample = |row: f32| sprite[((row * h as f32 / 387.).round() as i32 * w + x) as usize];
        let vertical = ((sy - top_row) / (bottom_row - top_row)).clamp(0., 1.);
        let mask = ((sx - 65.) / 10.).clamp(0., 1.)
            * ((115. - sx) / 4.).clamp(0., 1.)
            * ((sy - 209.) / 4.).clamp(0., 1.)
            * ((235. - sy) / 4.).clamp(0., 1.);
        let color = mix(
            original,
            mix(sample(top_row), sample(bottom_row), vertical),
            mask,
        );
        let alpha = original >> 24;
        let channel = |shift: u32| (color >> shift & 255).min(alpha) << shift;
        (alpha << 24) | channel(16) | channel(8) | channel(0)
    }

    pub fn draw(self, raster: &mut Effects<'_>, pull: Option<(usize, Point)>, gaze: Point, t: f32) {
        self.cheek(raster);
        self.mouth(raster, t);
        // Keep both globes intact. The moving eye is drawn last during a short overlap.
        let order = if pull.is_some_and(|(eye, _)| eye == 0) {
            [1, 0]
        } else {
            [0, 1]
        };
        for i in order {
            let center = TIPS[i];
            let offset = pull
                .filter(|&(eye, _)| eye == i)
                .map_or((0., 0.), |(_, offset)| offset);
            self.eye(raster, i, (center.0 + offset.0, center.1 + offset.1), gaze);
        }
    }

    fn eye(self, raster: &mut Effects<'_>, index: usize, (cx, cy): Point, gaze: Point) {
        let r = [45., 36.][index];
        let angry = self == Self::Angry;
        let braced = self == Self::Brace;
        lashes(raster, (cx, cy), r);
        paint(
            raster,
            (cx - r, cy - r),
            (cx + r, cy + r),
            |(x, y), pixel| {
                let (ex, ey) = ((x - cx) / r, (y - cy) / r);
                let d = ex.hypot(ey);
                let alpha = cover((1. - d) * r, pixel);
                if alpha == 0. {
                    return (0, 0.);
                }
                let edge_glint = (0.50 - ex * 0.26 - ey * 0.23).clamp(0., 1.);
                let rim = mix(0x0d112c, 0x72cce4, edge_glint * 0.67);
                let light = (1. - (ex + 0.40).hypot(ey + 0.44) * 0.44).clamp(0., 1.);
                let mut color = mix(0xaaa1bb, 0xfff5e6, light);
                if self == Self::Fear && (0.37..0.98).contains(&d) {
                    let point = if index == 0 {
                        (ex, ey)
                    } else {
                        (0.98 * ex - 0.19 * ey, 0.19 * ex + 0.98 * ey)
                    };
                    color = mix(color, 0xb64c69, veins(point, pixel / r));
                }

                let (ix, iy, iris, pupil) = if angry || braced {
                    // The eyes share a glare, with the inner edges lowered by the lids.
                    let x = if angry { 0.38 } else { -0.06 };
                    (x + gaze.0 * 0.13, 0.31 + gaze.1 * 0.11, 0.40, 0.24)
                } else {
                    (0.14 + gaze.0 * 0.28, 0.12 + gaze.1 * 0.26, 0.29, 0.14)
                };
                let (dx, dy) = (ex - ix, ey - iy);
                let lens = dx.hypot(dy * 0.91);
                let iris_shade = mix(
                    0x14233c,
                    0x40c9d2,
                    (0.37 - dx * 0.85 + dy * 0.85).clamp(0., 1.),
                );
                let iris_shade = mix(iris_shade, 0x101328, cover((pupil - lens) * r, pixel));
                color = mix(color, iris_shade, cover((iris - lens) * r, pixel));
                let reflection = (ex - ix + 0.075).hypot(ey - iy + 0.15);
                color = mix(
                    color,
                    0xf8feff,
                    cover((0.066 - reflection) * r, pixel) * 0.94,
                );
                let gloss = ((ex + 0.37) * 0.78 + (ey + 0.63) * 0.35).hypot((ey + 0.63) * 1.7);
                color = mix(color, 0xfffbef, (1. - gloss / 0.27).max(0.) * 0.52);

                if angry || braced {
                    let slope = [0.58, -0.59][index] * if braced { 0.58 } else { 1. };
                    let lid = (if braced { -0.25 } else { -0.01 }) + slope * ex - 0.25 * ex * ex;
                    let height = (lid - ey) * r;
                    let pigment = mix(
                        0x252442,
                        0x89a8c1,
                        (0.37 + height / (r * 1.6) - ex * 0.17).clamp(0., 1.),
                    );
                    color = mix(color, 0x15142c, cover(height + 2.6, pixel));
                    color = mix(color, pigment, cover(height, pixel));
                    let crease = (-height + 5.4).abs();
                    let crease_strength = (1. - ex.abs() * 1.06).max(0.);
                    color = mix(
                        color,
                        0xb4c1d6,
                        cover(1.1 - crease, pixel) * crease_strength * 0.55,
                    );
                }
                if self == Self::Savor {
                    let skin = mix(0x303256, 0xa3bbd4, light);
                    let seam = -0.17 + 0.44 * ex * ex + 0.09 * ex;
                    let seam_width = 2.75 * (1. - (ex / 0.78).powi(2)).max(0.);
                    let closed_lid = cover(seam_width - (ey - seam).abs() * r, pixel)
                        * cover((0.81 - ex.abs()) * r, pixel);
                    color = mix(skin, 0x16213b, closed_lid);
                    color = mix(
                        color,
                        0xb9ccdf,
                        cover(1.4 - (ey - seam - 0.10).abs() * r, pixel)
                            * (1. - (ex / 0.75).powi(2)).max(0.)
                            * 0.44,
                    );
                }
                (mix(rim, color, cover((1. - d) * r - 3.5, pixel)), alpha)
            },
        );
    }

    fn mouth(self, raster: &mut Effects<'_>, t: f32) {
        let angry = self == Self::Angry;
        let clench = angry || self == Self::Brace;
        let savor = self == Self::Savor;
        paint(raster, (64., 204.), (110., 242.), |(x, y), pixel| {
            let dx = x - 87.;
            let dy = y - 221.;
            let jaw = dx / 18.8;
            let width = (1. - jaw * jaw).max(0.).sqrt();
            let curve = 1. + (if angry { 8.6 } else { 4.4 }) * jaw * jaw - dx * 0.08;
            let distance = if clench {
                (7.9 * width - (dy - curve).abs()).min(18.8 - dx.abs())
            } else if savor {
                let chew = (t * 25.).sin() * (1. - t * 2.8).max(0.) * 2.4;
                let smile = 6.0 - jaw * jaw * 12. - dx * 0.12;
                ((4.7 + chew) * width - (dy - smile).abs()).min(18.8 - dx.abs())
            } else {
                (1. - ((dx + dy * 0.17) / 12.9).hypot(dy / 12.1)) * 12.
            };
            let lip = if clench { 0x8d88a7 } else { 0xbba9b9 };
            let mut color = mix(lip, 0x21162b, cover(distance - 1.1, pixel));
            if clench {
                let teeth = cover(distance - 2.35, pixel);
                let bite = dy - curve + 0.48 * (dx * 1.18).sin();
                let seam = cover(0.88 - bite.abs(), pixel);
                let tooth_x = if bite < 0. { dx + 0.7 } else { dx - 1.1 };
                let gaps = cover(0.70 - (tooth_x.abs() - 5.5).abs(), pixel);
                let tooth = if bite < 0. { 0xfff1df } else { 0xd9d1e1 };
                color = mix(color, mix(tooth, 0x71627e, seam.max(gaps * 0.72)), teeth);
            } else if savor {
                let glint = cover(2.8 - (dx - 0.5).hypot((dy - 7.6) * 1.75), pixel);
                color = mix(color, 0xe5a0b4, glint * cover(distance - 1.7, pixel));
            } else {
                let tongue = (1. - ((dx + 1.) / 9.0).hypot((dy - 7.) / 5.4)) * 5.4;
                color = mix(
                    color,
                    0xbf688a,
                    cover(tongue, pixel) * cover(distance - 1.8, pixel),
                );
                let upper = cover(-dy - 6.8, pixel) * cover(distance - 2.2, pixel);
                color = mix(color, 0xded2e0, upper * 0.76);
            }
            (color, cover(distance, pixel))
        });
    }

    fn cheek(self, raster: &mut Effects<'_>) {
        let (center, color, strength) = match self {
            Self::Brace | Self::Angry => ((60., 221.), 0xc486a0, 0.58),
            Self::Savor => ((60., 221.), 0xf7a7b4, 0.61),
            _ => ((58., 212.), 0xadc4df, 0.36),
        };
        paint(raster, (36., 194.), (80., 239.), |(x, y), _| {
            let area = ((x - center.0) / 22.).hypot((y - center.1) / 19.);
            (color, (1. - area).max(0.).powi(2) * strength)
        });
        if matches!(self, Self::Brace | Self::Angry) {
            raster.line(
                to_art((64., 216.)),
                to_art((73., 221.)),
                1.35,
                0x4d496d,
                0.65,
            );
            raster.line(
                to_art((65., 230.)),
                to_art((73., 226.)),
                1.45,
                0x494368,
                0.56,
            );
        } else if self == Self::Fear {
            raster.line(
                to_art((72., 204.)),
                to_art((80., 202.)),
                1.25,
                0xd6d5e5,
                0.48,
            );
        }
    }
}

fn veins((x, y): Point, pixel: f32) -> f32 {
    let branches = [
        ((-0.94, 0.23), (-0.73, 0.25), 0.024, 0.66),
        ((-0.73, 0.25), (-0.61, 0.17), 0.018, 0.60),
        ((-0.61, 0.17), (-0.50, 0.17), 0.011, 0.49),
        ((-0.73, 0.25), (-0.60, 0.37), 0.012, 0.51),
        ((-0.60, 0.37), (-0.49, 0.41), 0.009, 0.40),
        ((0.10, -0.93), (0.16, -0.73), 0.023, 0.65),
        ((0.16, -0.73), (0.27, -0.63), 0.015, 0.55),
        ((0.27, -0.63), (0.34, -0.48), 0.011, 0.42),
        ((0.16, -0.73), (0.03, -0.63), 0.013, 0.48),
        ((0.61, 0.70), (0.52, 0.59), 0.022, 0.58),
        ((0.52, 0.59), (0.36, 0.55), 0.014, 0.48),
    ];
    branches
        .into_iter()
        .fold(0.0_f32, |alpha, ((ax, ay), (bx, by), width, opacity)| {
            let (dx, dy) = (bx - ax, by - ay);
            let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
            let distance = (x - ax - t * dx).hypot(y - ay - t * dy);
            alpha.max(cover(width * (1. - 0.45 * t) - distance, pixel) * opacity)
        })
}

fn lashes(raster: &mut Effects<'_>, (cx, cy): Point, radius: f32) {
    // Swept back from the rim, with the same spacing on both sizes of eye.
    let shapes = [
        [(0.60, -0.69), (0.97, -0.65), (1.23, -1.00), (1.09, -1.29)],
        [(0.74, -0.53), (1.12, -0.48), (1.37, -0.72), (1.36, -1.01)],
        [(0.83, -0.40), (1.13, -0.31), (1.43, -0.47), (1.47, -0.73)],
    ];
    for shape in shapes {
        let path = shape.map(|(x, y)| to_art((cx + x * radius, cy + y * radius)));
        let mut previous = path[0];
        for step in 1..=12 {
            let t = step as f32 / 12.;
            let next = cubic(path, t);
            let width = radius * ART * (0.115 * (1. - t) + 0.031);
            let opacity = 1. - 0.30 * t;
            raster.line(previous, next, width, 0x11162d, opacity);
            raster.line(previous, next, width * 0.49, 0x526884, opacity * 0.82);
            previous = next;
        }
    }
}

pub fn stretch(raster: &mut Effects<'_>, eye: usize, offset: Point) {
    let root = [(26., 184.), (52., 180.)][eye];
    let tip = (TIPS[eye].0 + offset.0, TIPS[eye].1 + offset.1);
    let dx = tip.0 - root.0;
    let dy = tip.1 - root.1;
    let bend = (1. - dx.hypot(dy) / 570.).clamp(0.12, 0.85);
    let a = (
        root.0 + dx * 0.24 - 68. * bend,
        root.1 + dy * 0.24 - 25. * bend,
    );
    let b = (
        root.0 + dx * 0.76 - 62. * bend,
        root.1 + dy * 0.76 - 18. * bend,
    );
    let path = [root, a, b, tip];
    let segments = (dx.hypot(dy) / 18.).clamp(12., 112.) as i32;
    for (shift, thickness, rgb) in [
        (0., 8.0, 0x202341),
        (0., 5.9, 0x4a5985),
        (-1.8, 1.9, 0x75c6e3),
    ] {
        let mut previous = root;
        for step in 1..=segments {
            let t = step as f32 / segments as f32;
            let current = cubic(path, t);
            let shift = |(x, y)| to_art((x + shift, y));
            raster.line(
                shift(previous),
                shift(current),
                thickness * (1. - 0.30 * t),
                rgb,
                1.,
            );
            previous = current;
        }
    }
}

fn cubic([from, a, b, to]: [Point; 4], t: f32) -> Point {
    let u = 1. - t;
    let curve =
        |p, a, b, q| u * u * u * p + 3. * u * u * t * a + 3. * u * t * t * b + t * t * t * q;
    (curve(from.0, a.0, b.0, to.0), curve(from.1, a.1, b.1, to.1))
}

fn to_art((x, y): Point) -> Point {
    (x * ART, y * ART)
}

fn paint(
    raster: &mut Effects<'_>,
    from: Point,
    to: Point,
    color: impl Fn(Point, f32) -> (u32, f32),
) {
    raster.shade(to_art(from), to_art(to), |(x, y), pixel| {
        color((x / ART, y / ART), pixel / ART)
    });
}

fn cover(distance: f32, pixel: f32) -> f32 {
    (0.5 + distance / pixel).clamp(0., 1.)
}
