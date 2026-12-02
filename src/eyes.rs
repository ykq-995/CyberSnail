use std::f32::consts::PI;

// The control points are in the 400 x 387 coordinate system of the classic skin.
const ROWS: [f32; 9] = [64., 70., 78., 88., 98., 120., 140., 160., 186.];
fn edge(y: f32, values: [f32; 9]) -> f32 {
    let i = ROWS.partition_point(|row| *row < y);
    match i {
        0 => values[0],
        9 => values[8],
        i => {
            let t = (y - ROWS[i - 1]) / (ROWS[i] - ROWS[i - 1]);
            values[i - 1] + t * (values[i] - values[i - 1])
        }
    }
}
fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn blink(time: f32) -> f32 {
    if time <= 0. || time >= 0.32 {
        0.
    } else if time < 0.08 {
        ease(time / 0.08)
    } else if time < 0.16 {
        1.
    } else {
        ease((0.32 - time) / 0.16)
    }
}
pub struct Eyes {
    left: (f32, f32),
    right: (f32, f32),
    closure: [f32; 2],
    rotation: (f32, f32),
    greedy: bool,
}
impl Eyes {
    pub fn at(progress: f32, direction: (f32, f32), greedy: bool) -> Self {
        let t = progress * 1.65;
        let envelope = (progress * PI).sin();
        let heading = if direction.0.hypot(direction.1) > 0.04 {
            direction.1.atan2(direction.0)
        } else {
            0.65
        };
        let (sin, cos) = (0.65 - heading).sin_cos();
        Self {
            left: (
                7.7 * envelope * (t * 4.35).sin(),
                3.8 * envelope * (t * 5.2 + 1.8).sin(),
            ),
            right: (
                9.1 * envelope * (t * 4.35 - 0.65).sin(),
                4.5 * envelope * (t * 5.2 + 1.1).sin(),
            ),
            closure: [blink(t - 0.54), blink(t - 0.58)],
            rotation: (cos, sin),
            greedy,
        }
    }
    pub fn pixel(&self, sprite: &[u32], w: i32, h: i32, x: i32, y: i32) -> u32 {
        let sx = x as f32 * 400. / w as f32;
        let sy = y as f32 * 387. / h as f32;
        if sx > 212. || sy > 197. {
            return sprite[(y * w + x) as usize];
        }
        let split = edge(sy, [163., 108., 100., 86., 57., 51., 39., 34., 41.]);
        let shell = edge(sy, [205., 205., 205., 205., 204., 153., 131., 122., 108.]);
        let protect = 1. - ease((sx - shell + 15.) / 15.);
        let left_mix = 1. - ease((sx - split + 10.) / 20.);
        let l = (1. - ease((sy - 83.) / 104.)) * protect * left_mix;
        let r = (1. - ease((sy - 125.) / 63.)) * protect * (1. - left_mix);
        let mut u = sx - l * self.left.0 - r * self.right.0;
        let mut v = sy - l * self.left.1 - r * self.right.1;
        let mut coin = false;
        let mut engraving = false;
        let mut lid = 0.;
        let mut crease = 0.;
        for (i, (cx, cy, rx, ry)) in [(63.7, 61., 41., 39.1), (117.7, 107.8, 33.4, 31.5)]
            .into_iter()
            .enumerate()
        {
            let (ex, ey) = ((u - cx) / rx, (v - cy) / ry);
            let radius = ex * ex + ey * ey;
            if radius >= 1. {
                continue;
            }
            let rim = (1. - ex * ex).sqrt();
            let seam = rim * (0.13 + 0.15 * (1. - ex * ex));
            let close = self.closure[i];
            let cover =
                ((-rim + (seam + rim) * close) - ey).max(ey - (rim + (seam - rim) * close)) * ry;
            lid = ease(cover + 0.63) * ease((1. - radius) * ry) * ease(close * 7.);
            crease = ease((1.7 - (ey - seam).abs() * ry) / 1.5) * ease((close - 0.81) / 0.19);
            // Rotate only the painted eyeball inside its elliptical rim.
            // This carries the original iris and highlight without stretching them.
            let (cos, sin) = self.rotation;
            let (source_x, source_y) = (ex * cos - ey * sin, ex * sin + ey * cos);
            u = cx + rx * source_x;
            v = cy + ry * source_y;
            if self.greedy {
                let (ix, iy) = ((source_x - 0.53) / 0.41, (source_y - 0.40) / 0.44);
                coin = ix * ix + iy * iy < 1.;
                engraving = ix.abs() + iy.abs() < 0.62;
            }
            break;
        }
        let px = u * w as f32 / 400.;
        let py = v * h as f32 / 387.;
        if px < 0. || py < 0. || px >= w as f32 - 1. || py >= h as f32 - 1. {
            return 0;
        }
        let j = py as usize * w as usize + px as usize;
        let dx = px.fract();
        let dy = py.fract();
        let stride = w as usize;
        let blend = |shift: u32| {
            let channel = |k: usize| ((sprite[k] >> shift) & 255) as f32;
            let top = channel(j) * (1. - dx) + channel(j + 1) * dx;
            let bottom = channel(j + stride) * (1. - dx) + channel(j + stride + 1) * dx;
            top * (1. - dy) + bottom * dy
        };
        let a = blend(24);
        let shade = |shift, skin: f32, line: f32| {
            let color = if coin {
                let gold = if engraving {
                    0xfffff3ae_u32
                } else {
                    0xffffbd34
                };
                ((gold >> shift) & 255) as f32 * a / 255.
            } else {
                blend(shift)
            };
            (color * (1. - lid) + (skin + (line - skin) * crease) * lid * a / 255.).round() as u32
        };
        (a.round() as u32) << 24
            | shade(16, 77., 13.) << 16
            | shade(8, 90., 17.) << 8
            | shade(0, 119., 37.)
    }
}

pub const TIPS: [(f32, f32); 2] = [(64., 61.), (118., 108.)];
pub const ROOTS: [(f32, f32); 2] = [(26., 193.), (55., 183.)];

pub fn eye_head(i: usize, x: f32, y: f32) -> bool {
    let (cx, cy) = TIPS[i];
    let (rx, ry) = [(46., 44.), (37., 35.)][i];
    ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) <= 1.
}

pub fn eye_art(x: f32, y: f32) -> bool {
    eye_head(0, x, y)
        || eye_head(1, x, y)
        || ((92. ..135.).contains(&x) && y < 49.)
        || ((141. ..176.).contains(&x) && (68. ..105.).contains(&y))
}

/// Partition the two painted stalks above their attachment to the head.
pub fn stalk(x: f32, y: f32) -> Option<usize> {
    if y < 0. || x < 0. {
        return None;
    }
    let split = edge(y, [163., 108., 100., 86., 57., 51., 39., 34., 41.]);
    let right = edge(y, [185., 185., 185., 185., 180., 154., 120., 89., 77.]);
    let i = usize::from(x >= split);
    (y < ROOTS[i].1 && x < right).then_some(i)
}
