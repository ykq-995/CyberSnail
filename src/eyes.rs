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
    gaze: f32,
}
impl Eyes {
    pub fn at(progress: f32) -> Self {
        let t = progress * 1.65;
        let envelope = (progress * PI).sin();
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
            gaze: 2.8 * envelope * (t * 4.6 + 0.5).sin(),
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
            let shift = self.gaze * ease((1. - radius) * 2.4);
            u -= shift;
            v -= shift * 0.23;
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
            (blend(shift) * (1. - lid) + (skin + (line - skin) * crease) * lid * a / 255.).round()
                as u32
        };
        (a.round() as u32) << 24
            | shade(16, 77., 13.) << 16
            | shade(8, 90., 17.) << 8
            | shade(0, 119., 37.)
    }
}
