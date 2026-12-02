use crate::motion::Action;
use std::f32::consts::{PI, TAU};

type Point = (f32, f32);
const ICE: u32 = 0x83eaff;
const BLUE: u32 = 0x4779ff;
const LILAC: u32 = 0xab79ff;
const GOLD: u32 = 0xffce80;

/// Draw in 220-pixel sprite coordinates, using premultiplied alpha on the DIB.
pub struct Effects<'a> {
    pixels: &'a mut [u32],
    size: (i32, i32),
    origin: Point,
    scale: f32,
    flip: f32,
}

impl<'a> Effects<'a> {
    pub fn new(
        pixels: &'a mut [u32],
        size: (i32, i32),
        origin: (i32, i32),
        width: i32,
        mirror: bool,
    ) -> Self {
        Self {
            pixels,
            size,
            origin: (
                (origin.0 + if mirror { width - 1 } else { 0 }) as f32,
                origin.1 as f32,
            ),
            scale: width as f32 / 220.,
            flip: if mirror { -1. } else { 1. },
        }
    }

    fn point(&self, (x, y): Point) -> Point {
        (
            self.origin.0 + x * self.scale * self.flip,
            self.origin.1 + y * self.scale,
        )
    }

    fn blend(&mut self, x: i32, y: i32, rgb: u32, opacity: f32) {
        let alpha = (255. * opacity.clamp(0., 1.)).round() as u32;
        if alpha == 0 {
            return;
        }
        let pixel = &mut self.pixels[(y * self.size.0 + x) as usize];
        let inv = 255 - alpha;
        let channel = |shift: u32| -> u32 {
            ((((rgb >> shift) & 255u32) * alpha + ((*pixel >> shift) & 255u32) * inv + 127) / 255)
                << shift
        };
        *pixel = ((alpha + ((*pixel >> 24) * inv + 127) / 255) << 24)
            | channel(16)
            | channel(8)
            | channel(0);
    }

    fn sample(&mut self, min: Point, max: Point, color: impl Fn(Point) -> (u32, f32)) {
        for y in (min.1.floor() as i32).max(0)..(max.1.ceil() as i32).min(self.size.1) {
            for x in (min.0.floor() as i32).max(0)..(max.0.ceil() as i32).min(self.size.0) {
                let (rgb, alpha) = color((x as f32 + 0.5, y as f32 + 0.5));
                self.blend(x, y, rgb, alpha);
            }
        }
    }

    pub(super) fn shade(
        &mut self,
        from: Point,
        to: Point,
        color: impl Fn(Point, f32) -> (u32, f32),
    ) {
        let (a, b) = (self.point(from), self.point(to));
        let pixel = 1. / self.scale;
        let (ox, oy) = self.origin;
        let flip = self.flip;
        self.sample(
            (a.0.min(b.0) - 1., a.1 - 1.),
            (a.0.max(b.0) + 1., b.1 + 1.),
            |(x, y)| color(((x - ox) * pixel * flip, (y - oy) * pixel), pixel),
        );
    }

    fn light(&mut self, p: Point, radius: f32, rgb: u32, opacity: f32) {
        let (x, y) = self.point(p);
        let r = (radius * self.scale).max(0.65);
        self.sample((x - r, y - r), (x + r, y + r), |(px, py)| {
            let distance = (px - x).hypot(py - y) / r;
            (rgb, (1. - distance).max(0.).powi(2) * opacity)
        });
    }

    pub(super) fn line(&mut self, a: Point, b: Point, width: f32, rgb: u32, opacity: f32) {
        let (a, b) = (self.point(a), self.point(b));
        let r = width * self.scale / 2.;
        let edge = r + 1.;
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = (dx * dx + dy * dy).max(0.001);
        self.sample(
            (a.0.min(b.0) - edge, a.1.min(b.1) - edge),
            (a.0.max(b.0) + edge, a.1.max(b.1) + edge),
            |(x, y)| {
                let t = (((x - a.0) * dx + (y - a.1) * dy) / length).clamp(0., 1.);
                let distance = (x - a.0 - t * dx).hypot(y - a.1 - t * dy);
                (rgb, opacity * (r + 0.5 - distance).clamp(0., 1.))
            },
        );
    }

    fn mote(&mut self, p: Point, size: f32, color: u32, alpha: f32) {
        self.light(p, 6.5 * size, color, alpha * 0.7);
        self.light(p, 2.5 * size, mix(color, 0xffffff, 0.58), alpha);
    }

    pub fn shell(&mut self, action: Action, t: f32, seconds: f32, hover: bool) {
        let center = (137., 128.);
        match action {
            Action::Idle | Action::Blink => {
                let strength = if hover { 1. } else { 0.78 };
                for (i, color) in [ICE, LILAC, 0x7ab1ff].into_iter().enumerate() {
                    let angle = seconds * (0.62 + i as f32 * 0.12) + i as f32 * 2.26;
                    let radius = [0.89, 0.72, 0.49][i];
                    let point = |age: f32| spiral(angle - age * 1.20, radius + age * 0.15);
                    for step in (1..=14).rev() {
                        let age = step as f32 / 14.;
                        let head = point(age - 1. / 14.);
                        let tail = point(age);
                        let alpha = (1. - age).powf(1.35) * strength;
                        self.line(tail, head, 4.3, color, alpha * 0.18);
                        self.line(tail, head, 1.35, mix(color, 0xffffff, 0.29), alpha * 0.78);
                    }
                    self.mote(point(0.), [1.24, 1.18, 1.02][i], color, strength);
                }
                if hover {
                    let glow = 0.60 + 0.16 * (seconds * 4.).sin();
                    self.light(center, 27., BLUE, glow);
                    self.light(center, 9., ICE, glow * 0.67);
                }
            }
            Action::Swallow => self.swallow(t),
            Action::Burst if t < 0.68 => self.burst(t / 0.68),
            _ => {}
        }
    }

    fn swallow(&mut self, t: f32) {
        let envelope = (PI * t).sin().max(0.).powf(0.53);
        let center = (137., 128.);
        self.light(center, 42., LILAC, envelope * 0.50);
        self.light(center, 19., BLUE, envelope * 0.84);

        // Bright leading tips pull the longer trails and the scattered fragments inward.
        for (i, color) in [ICE, LILAC, GOLD].into_iter().enumerate() {
            let point = |age: f32| {
                let p = (t * 1.08 - i as f32 * 0.043 - age).clamp(0., 1.);
                let radius = 1.18 * (1. - p).powf(0.85) + 0.05;
                spiral(i as f32 * TAU / 3. + p * 5.7 - 1.65, radius)
            };
            for step in (1..=11).rev() {
                let age = step as f32 * 0.017;
                let strength = envelope * (1. - step as f32 / 12.);
                self.line(point(age), point(age - 0.017), 5.2, color, strength * 0.26);
                self.line(
                    point(age),
                    point(age - 0.017),
                    1.8,
                    mix(color, 0xffffff, 0.30),
                    strength,
                );
            }
            self.mote(point(0.), 1.77, color, envelope);
        }
        for i in 0..18 {
            let p = (t * 1.31 - (i % 6) as f32 * 0.066).clamp(0., 1.);
            let alpha = (PI * p).sin().max(0.).powf(0.63) * envelope;
            let angle = i as f32 * 2.399_963 + p * (4.1 + (i % 3) as f32 * 0.36);
            let r = (1.03 + (i % 4) as f32 * 0.09) * (1. - p).powf(0.79);
            let color = [ICE, 0x7c72ff, LILAC, GOLD][i % 4];
            let head = spiral(angle, r);
            let tail = spiral(angle - 0.16, (r + 0.04).min(1.40));
            self.line(tail, head, if i % 4 == 0 { 1.6 } else { 1.0 }, color, alpha);
            self.mote(head, if i % 4 == 0 { 1.18 } else { 0.82 }, color, alpha);
        }
        let pulse = (1. - (t - 0.72).abs() * 4.15).max(0.);
        self.light(center, 15., 0xb3eaff, pulse * 0.93);
        self.mote(center, 2.30, ICE, pulse);
    }

    fn burst(&mut self, t: f32) {
        let center = (137., 128.);
        let flash = (1. - t).powi(3);
        self.light(center, 40. + 16. * t, LILAC, flash * 0.87);
        self.light(center, 17., 0xffe7c0, flash);
        let travel = 1. - (1. - t).powf(1.7);
        for i in 0..16 {
            let angle = i as f32 * 2.399_963 + 0.4 + t * 0.54;
            let (sin, cos) = angle.sin_cos();
            let r = 8. + travel * (49. + (i * 13 % 47) as f32);
            let head = (center.0 + cos * r, center.1 + sin * r * 0.83 + t * t * 7.);
            let length = 2. + (1. - t) * (6. + (i % 4) as f32 * 2.);
            let tail = (head.0 - cos * length, head.1 - sin * length);
            let alpha = (0.30 + t * 8.).min(1.) * (1. - t).powf(1.07);
            let color = [GOLD, ICE, LILAC, GOLD][i % 4];
            self.line(
                tail,
                head,
                if i % 4 == 0 { 1.70 } else { 1.05 },
                color,
                alpha * 0.79,
            );
            self.mote(head, if i % 4 == 0 { 1.75 } else { 1.05 }, color, alpha);
            if i % 5 == 0 {
                let (x, y) = head;
                let ray = (1. - t) * 5.8 + 2.;
                self.line(
                    (x - ray * 0.67, y),
                    (x + ray * 0.67, y),
                    0.95,
                    color,
                    alpha * 0.78,
                );
                self.line((x, y - ray), (x, y + ray), 0.95, 0xfff0d0, alpha * 0.82);
            }
        }
    }

    pub fn jets(&mut self, action: Action, t: f32, seconds: f32) {
        let throttle = match action {
            Action::Fly => 1. - t * 0.55,
            Action::Enter => (t * 10.).min(1.),
            Action::Leave => ((1. - t) * 10.).min(1.),
            _ => 0.,
        };
        // Draw the farther engine first. The nozzles follow the lower sweep of the shell.
        for (i, (center, size, tilt)) in [((176., 164.), 0.82, 0.46_f32), ((146., 180.), 1., 0.33)]
            .into_iter()
            .enumerate()
        {
            let (sin, cos) = tilt.sin_cos();
            let at = |(x, y): Point| {
                (
                    center.0 + (x * cos + y * sin) * size,
                    center.1 + (y * cos - x * sin) * size,
                )
            };
            let pulse = (seconds * 29. + i as f32 * 2.).sin();
            let length = 8. + throttle * (30. + pulse * 3.);
            self.plume(at((0., 15.)), at((0., 15. + length)), size, throttle, pulse);
            if throttle > 0.4 {
                for ember in 0..3 {
                    let age = (seconds * (4.8 + ember as f32 * 0.45) + ember as f32 * 0.36).fract();
                    let spread = (ember as f32 - 1.) * (2. + age * 6.);
                    self.mote(
                        at((spread, 19. + age * (length + 5.))),
                        0.72,
                        if ember == 0 { LILAC } else { ICE },
                        (1. - age) * throttle,
                    );
                }
            }
            self.panel(
                [
                    (-8., -16.),
                    (7., -16.),
                    (13., -8.),
                    (11., 9.),
                    (8., 17.),
                    (-8., 17.),
                    (-11., 9.),
                    (-13., -8.),
                ]
                .map(at),
                0x737ca9,
                0x111329,
                1.,
            );
            self.panel(
                [
                    (-7., -14.),
                    (7., -14.),
                    (11., -8.),
                    (9., 6.),
                    (6., 12.),
                    (-6., 12.),
                    (-9., 6.),
                    (-11., -8.),
                ]
                .map(at),
                0xc1cbe0,
                0x2d3659,
                1.,
            );
            self.panel(
                [
                    (-6., -11.),
                    (6., -11.),
                    (8., -7.),
                    (6., 4.),
                    (-6., 4.),
                    (-8., -7.),
                ]
                .map(at),
                0x586480,
                0x171c35,
                1.,
            );
            self.line(at((-9., -7.)), at((-7., 3.)), 1.1, 0xe2e9ff, 0.78);
            self.line(at((7., -6.)), at((6., 2.)), 1.0, LILAC, 0.76);
            self.line(at((-3.5, -5.)), at((3.5, -5.)), 1.65, ICE, 0.93);
            self.line(at((-2., -1.)), at((2., -1.)), 1.05, BLUE, 0.8);
            self.panel(
                [
                    (-9., 6.),
                    (9., 6.),
                    (10., 10.),
                    (7., 17.),
                    (-7., 17.),
                    (-10., 10.),
                ]
                .map(at),
                0x9baac8,
                0x202844,
                1.,
            );
            self.line(at((-6., 12.)), at((6., 12.)), 2.8, 0x12192e, 1.);
            self.line(
                at((-4.3, 13.)),
                at((4.3, 13.)),
                1.35,
                ICE,
                0.74 + throttle * 0.26,
            );
        }
    }

    fn plume(&mut self, start: Point, end: Point, scale: f32, throttle: f32, pulse: f32) {
        let (a, b) = (self.point(start), self.point(end));
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx.hypot(dy);
        let (ux, uy) = (dx / length, dy / length);
        let width = (6. + throttle * 3.) * scale * self.scale;
        self.sample(
            (a.0.min(b.0) - width, a.1.min(b.1) - width),
            (a.0.max(b.0) + width, a.1.max(b.1) + width),
            |(x, y)| {
                let (x, y) = (x - a.0, y - a.1);
                let progress = (x * ux + y * uy) / length;
                if !(-0.1..1.).contains(&progress) {
                    return (0, 0.);
                }
                let p = progress.max(0.);
                let taper = width * (1. - p).powf(0.75) * (0.81 + 0.19 * (PI * p).sin());
                let cross = (x * uy - y * ux).abs() / taper;
                let core = (1. - cross * 1.8).clamp(0., 1.);
                let glow = (1. - cross).max(0.).powf(1.5);
                let band = 0.91 + 0.09 * (p * 32. + pulse * 1.8).cos();
                let color = mix(mix(LILAC, BLUE, (1. - p) * 0.8), 0xe7fbff, core);
                let alpha = glow * (1. - p).powf(0.65) * band * (0.62 + 0.38 * throttle);
                (color, alpha)
            },
        );
    }

    fn panel<const N: usize>(&mut self, shape: [Point; N], top: u32, bottom: u32, opacity: f32) {
        let points = shape.map(|p| self.point(p));
        let mut edges = [(0., 0., 0., 0., 0.); N];
        let winding = self.flip;
        for (i, &(ax, ay)) in points.iter().enumerate() {
            let (bx, by) = points[(i + 1) % N];
            let (dx, dy) = (bx - ax, by - ay);
            edges[i] = (ax, ay, dx, dy, winding / dx.hypot(dy));
        }
        let min = points.iter().fold((f32::INFINITY, f32::INFINITY), |a, b| {
            (a.0.min(b.0), a.1.min(b.1))
        });
        let max = points
            .iter()
            .fold((f32::NEG_INFINITY, f32::NEG_INFINITY), |a, b| {
                (a.0.max(b.0), a.1.max(b.1))
            });
        let span = (max.1 - min.1).max(1.);
        self.sample(
            (min.0 - 1., min.1 - 1.),
            (max.0 + 1., max.1 + 1.),
            |(x, y)| {
                let distance = edges
                    .iter()
                    .fold(f32::INFINITY, |d, &(ax, ay, dx, dy, norm)| {
                        d.min((dx * (y - ay) - dy * (x - ax)) * norm)
                    });
                (
                    mix(top, bottom, ((y - min.1) / span).clamp(0., 1.)),
                    opacity * (distance + 0.5).clamp(0., 1.),
                )
            },
        );
    }
}

fn spiral(angle: f32, radius: f32) -> Point {
    let (sin, cos) = angle.sin_cos();
    (
        137. + cos * radius * 64.,
        128. + (sin * 53. + cos * 9.) * radius,
    )
}

pub(super) fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |n| {
        let from = ((a >> n) & 255u32) as f32;
        let to = ((b >> n) & 255u32) as f32;
        ((from + (to - from) * t).round() as u32) << n
    };
    channel(16) | channel(8) | channel(0)
}
