use crate::motion::Action;
use image::{
    imageops::{resize, FilterType},
    RgbaImage,
};
use std::{
    mem::{size_of, zeroed},
    ptr, slice,
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, SIZE},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA},
};

pub enum Output {
    Desktop(HWND),
    Preview(HDC, i32, i32),
}
pub struct Frame<'a> {
    pub pos: (i32, i32),
    pub action: Action,
    pub t: f32,
    pub mirror: bool,
    pub trail: &'a [(i32, i32)],
    pub hover: bool,
    pub pull: Option<(usize, i32, i32)>,
    pub wall: crate::motion::Wall,
    pub drag_halo: bool,
    pub cursor: (i32, i32),
    pub greedy: bool,
    pub jets: bool,
}
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *mut u32,
    pub width: i32,
    pub height: i32,
}
pub struct Surface {
    canvas: Canvas,
    pub pet_width: i32,
    pub pet_height: i32,
    sprite: Vec<u32>,
    pub pad: i32,
    epoch: std::time::Instant,
    moved_eye: Vec<(usize, u32)>,
}
impl Surface {
    pub fn new(width: i32) -> Result<Self, String> {
        let mut image: RgbaImage = image::load_from_memory(include_bytes!("../assets/Pet.png"))
            .map_err(|e| e.to_string())?
            .to_rgba8();
        for px in image.pixels_mut() {
            let a = px[3] as u32;
            for c in &mut px.0[..3] {
                *c = ((*c as u32 * a + 127) / 255) as u8;
            }
        }
        let height = width * image.height() as i32 / image.width() as i32;
        let sprite = resize(&image, width as u32, height as u32, FilterType::Triangle)
            .pixels()
            .map(|p| u32::from_le_bytes([p[2], p[1], p[0], p[3]]))
            .collect();
        let pad = width / 3;
        let (w, h) = (width + pad * 2, height + pad * 2);
        Ok(Self {
            canvas: Canvas::new(w, h)?,
            pet_width: width,
            pet_height: height,
            sprite,
            pad,
            epoch: std::time::Instant::now(),
            moved_eye: Vec::new(),
        })
    }
    pub fn near_shell(&self, x: i32, y: i32) -> bool {
        let dx = ((x - self.pad) as f32 / self.pet_width as f32 - 0.64) / 0.52;
        let dy = ((y - self.pad) as f32 / self.pet_height as f32 - 0.57) / 0.51;
        dx * dx + dy * dy < 1.
    }
    pub fn shell(&self, x: i32, y: i32) -> bool {
        let x = ((x - self.pad) as f32 / self.pet_width as f32 - 0.64) / 0.37;
        let y = ((y - self.pad) as f32 / self.pet_height as f32 - 0.57) / 0.36;
        x * x + y * y < 1.0
    }
    pub fn hit_eye(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (x - self.pad, y - self.pad);
        if !(0..self.pet_width).contains(&x)
            || !(0..self.pet_height).contains(&y)
            || self.sprite[(y * self.pet_width + x) as usize] >> 24 < 32
        {
            return None;
        }
        crate::eyes::stalk(
            x as f32 * 400. / self.pet_width as f32,
            y as f32 * 387. / self.pet_height as f32,
        )
    }
    pub fn draw(&mut self, output: Output, frame: Frame) {
        let Frame {
            pos,
            action,
            t,
            mirror,
            trail,
            hover,
            pull,
            wall,
            drag_halo,
            cursor,
            greedy,
            jets,
        } = frame;
        let (_, dx, dy) = pull.unwrap_or((0, 0, 0));
        let (ox, oy) = (self.pad + (-dx).max(0), self.pad + (-dy).max(0));
        let (w, h) = (
            self.pet_width + 2 * self.pad + dx.abs(),
            self.pet_height + 2 * self.pad + dy.abs(),
        );
        if (self.canvas.width, self.canvas.height) != (w, h) {
            let Ok(canvas) = Canvas::new(w, h) else {
                return;
            };
            self.canvas = canvas;
        }
        let pixels = unsafe { slice::from_raw_parts_mut(self.canvas.pixels, (w * h) as usize) };
        pixels.fill(0);
        if drag_halo {
            // Alpha-zero pixels pass input straight through a layered window.
            // Give OLE a narrow target around the shell during external drags.
            for y in 0..h {
                let dy = ((y - oy) as f32 / self.pet_height as f32 - 0.57) / 0.51;
                if dy.abs() >= 1. {
                    continue;
                }
                let half = (1. - dy * dy).sqrt() * 0.52;
                let x0 = ox + ((0.64 - half) * self.pet_width as f32) as i32;
                let x1 = ox + ((0.64 + half) * self.pet_width as f32) as i32;
                pixels[(y * w + x0) as usize..(y * w + x1) as usize].fill(0x01000000);
            }
        }
        let star = |pixels: &mut [u32], x: i32, y: i32, r: i32, color: u32| {
            for dy in -r..=r {
                for dx in -r..=r {
                    let (xx, yy) = (x + dx, y + dy);
                    if xx >= 0
                        && xx < w
                        && yy >= 0
                        && yy < h
                        && (dx.abs() + 1) * (dy.abs() + 1) <= r + 1
                    {
                        pixels[(yy * w + xx) as usize] = color;
                    }
                }
            }
        };
        for (i, &(x, y)) in trail.iter().enumerate() {
            star(
                pixels,
                x - pos.0 + self.pad,
                y - pos.1 + self.pad,
                2 + i as i32 / 3,
                [0xffffb74d, 0xffffdf92, 0xfffff2bf][i % 3],
            );
        }
        if let Some((i, dx, dy)) = pull {
            let point = |(x, y): (f32, f32)| {
                (
                    ox + (x * self.pet_width as f32 / 400.) as i32,
                    oy + (y * self.pet_height as f32 / 387.) as i32,
                )
            };
            let (ax, ay) = point(crate::eyes::ROOTS[i]);
            let (bx, by) = point(crate::eyes::TIPS[i]);
            let (vx, vy) = (bx + dx - ax, by + dy - ay);
            let steps = vx.abs().max(vy.abs()).max(1);
            let r = (self.pet_width / 55).max(2);
            for n in 0..=steps {
                let (cx, cy) = (ax + vx * n / steps, ay + vy * n / steps);
                for j in -r..=r {
                    for k in -r..=r {
                        if j * j + k * k <= r * r {
                            pixels[((cy + j) * w + cx + k) as usize] =
                                if k < 0 { 0xff75d8ee } else { 0xff464574 };
                        }
                    }
                }
            }
        }
        let face_x = if mirror { 0.78 } else { 0.22 };
        let gx = (cursor.0 - pos.0) as f32 - face_x * self.pet_width as f32;
        let gy = (cursor.1 - pos.1) as f32 - 0.22 * self.pet_height as f32;
        let length = gx.hypot(gy).max(18.);
        let eyes = crate::eyes::Eyes::at(
            if action == Action::Blink { t } else { 0. },
            (if mirror { -gx / length } else { gx / length }, gy / length),
            greedy,
        );
        self.moved_eye.clear();
        for y in 0..self.pet_height {
            for x in 0..self.pet_width {
                let source_x = if mirror { self.pet_width - 1 - x } else { x };
                let color = eyes.pixel(&self.sprite, self.pet_width, self.pet_height, source_x, y);
                if color >> 24 > 0 {
                    let (mut xx, mut yy) = (x, y);
                    if let Some((i, dx, dy)) = pull {
                        let (sx, sy) = (
                            x as f32 * 400. / self.pet_width as f32,
                            y as f32 * 387. / self.pet_height as f32,
                        );
                        if crate::eyes::stalk(sx, sy) == Some(i) {
                            if sy > crate::eyes::TIPS[i].1 + if i == 0 { 39. } else { 32. } {
                                continue;
                            }
                            xx += dx;
                            yy += dy;
                            self.moved_eye
                                .push((((yy + oy) * w + xx + ox) as usize, color));
                            continue;
                        }
                    }
                    pixels[((yy + oy) * w + xx + ox) as usize] = color;
                }
            }
        }
        let cx = ox + (self.pet_width as f32 * 0.62) as i32;
        let cy = oy + (self.pet_height as f32 * 0.59) as i32;
        let phase = self.epoch.elapsed().as_secs_f32() * 1.8;
        let cx = if mirror { w - cx } else { cx };
        for i in 0..8 {
            let angle = phase + i as f32 * std::f32::consts::TAU / 8.;
            let dx = self.pet_width as f32 * 0.29 * angle.cos();
            let dy = self.pet_height as f32 * 0.21 * angle.sin();
            star(
                pixels,
                cx + dx as i32,
                cy + (dy - 0.18 * dx) as i32,
                if angle.sin() > 0. { 3 } else { 1 },
                [0xff78ecff, 0xffffd58c][i % 2],
            );
        }
        if hover {
            star(pixels, cx - 12, cy - 10, 5, 0xffa0ecff);
        }
        if action == Action::Burst {
            for i in 0..13 {
                let angle = i as f32 * 2.39996;
                let r = t * (36 + i * 7 % 64) as f32 * self.pet_width as f32 / 180.0;
                star(
                    pixels,
                    cx + (r * angle.cos()) as i32,
                    cy + (r * angle.sin()) as i32,
                    (5.0 * (1.0 - t)) as i32 + 1,
                    [0xffffcf73, 0xff5eebff, 0xffc494ff][i % 3],
                );
            }
        } else if action == Action::Swallow {
            let r = (1.0 - t) * self.pet_width as f32 * 0.45;
            star(
                pixels,
                cx + (t.mul_add(6.0, 0.5).cos() * r) as i32,
                cy + (t.mul_add(6.0, 0.5).sin() * r) as i32,
                7,
                0xffcaedff,
            );
        }
        if jets {
            // Two titanium nacelles with a hot core and tapered exhaust.
            for (cx, cy) in [(0.53, 0.80), (0.76, 0.77)] {
                let scale = self.pet_width as f32 / 220.;
                for y in (-13. * scale) as i32..((26. + 3. * phase.sin()) * scale) as i32 {
                    let row = y as f32 / scale;
                    let radius = if row < -8. {
                        3. + (row + 13.)
                    } else if row < 9. {
                        8.
                    } else if row < 13. {
                        9.
                    } else {
                        (27. - row) * 0.46
                    };
                    for x in -(radius * scale) as i32..=(radius * scale) as i32 {
                        let shimmer = x as f32 / scale;
                        let color = if row >= 13. {
                            if shimmer.abs() < radius * 0.45 {
                                0xfff3ffff
                            } else {
                                0xff51ccff
                            }
                        } else if (6.0..9.0).contains(&row) {
                            0xff50ecff
                        } else if shimmer.abs() > radius - 2. {
                            0xff252946
                        } else if shimmer < -1. {
                            0xffc0c9e8
                        } else {
                            0xff69698e
                        };
                        let xx = (cx * self.pet_width as f32) as i32 + x - y / 5;
                        let xx = if mirror { self.pet_width - 1 - xx } else { xx };
                        pixels[((oy + (cy * self.pet_height as f32) as i32 + y) * w + ox + xx)
                            as usize] = color;
                    }
                }
            }
        }
        for &(index, color) in &self.moved_eye {
            pixels[index] = color;
        }
        if action == Action::Squash {
            let original = pixels.to_vec();
            pixels.fill(0);
            let scale = 1. - 0.44 * (std::f32::consts::PI * t).sin();
            use crate::motion::Wall;
            let pivot = match wall {
                Wall::Left => (ox, h / 2),
                Wall::Right => (ox + self.pet_width, h / 2),
                Wall::Top => (w / 2, oy),
                Wall::Bottom => (w / 2, oy + self.pet_height),
            };
            let (kx, ky) = if matches!(wall, Wall::Left | Wall::Right) {
                (scale, 1. + (1. - scale) * 0.28)
            } else {
                (1. + (1. - scale) * 0.28, scale)
            };
            for y in 0..h {
                for x in 0..w {
                    let u = ((x - pivot.0) as f32 / kx) as i32 + pivot.0;
                    let v = ((y - pivot.1) as f32 / ky) as i32 + pivot.1;
                    if (0..w).contains(&u) && (0..h).contains(&v) {
                        pixels[(y * w + x) as usize] = original[(v * w + u) as usize];
                    }
                }
            }
        }
        if action == Action::Angry {
            for (i, (x, y)) in crate::eyes::TIPS.into_iter().enumerate() {
                let cx = ox + (x * self.pet_width as f32 / 400.) as i32;
                let cy = oy + ((y - 19.) * self.pet_height as f32 / 387.) as i32;
                let radius = self.pet_width / 18;
                for k in -radius..=radius {
                    star(
                        pixels,
                        cx + k,
                        cy + if i == 0 { k / 2 } else { -k / 2 },
                        2,
                        0xffed555e,
                    );
                }
            }
        }
        let alpha = match action {
            Action::Enter => (0.23 + t * 7.0).min(1.0),
            Action::Leave => (0.1 + (1.0 - t) * 7.0).min(1.0),
            _ => 1.0,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (255.0 * alpha) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            match output {
                Output::Preview(dc, x, y) => {
                    AlphaBlend(
                        dc,
                        x,
                        y,
                        self.pet_width,
                        self.pet_height,
                        self.canvas.dc,
                        ox,
                        oy,
                        self.pet_width,
                        self.pet_height,
                        blend,
                    );
                }
                Output::Desktop(hwnd) => {
                    UpdateLayeredWindow(
                        hwnd,
                        0,
                        &POINT {
                            x: pos.0 - ox,
                            y: pos.1 - oy,
                        },
                        &SIZE { cx: w, cy: h },
                        self.canvas.dc,
                        &POINT { x: 0, y: 0 },
                        0,
                        &blend,
                        ULW_ALPHA,
                    );
                }
            }
        }
    }
}
impl Canvas {
    fn new(w: i32, h: i32) -> Result<Self, String> {
        unsafe {
            let dc = CreateCompatibleDC(0);
            if dc == 0 {
                return Err("无法创建绘图上下文".into());
            }
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, 0, 0);
            if bitmap == 0 {
                DeleteDC(dc);
                return Err("无法创建透明画布".into());
            }
            let previous = SelectObject(dc, bitmap);
            Ok(Self {
                dc,
                bitmap,
                previous,
                pixels: bits.cast(),
                width: w,
                height: h,
            })
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::Wall;
    #[test]
    fn classic_skin_expression_and_component_layers() {
        let mut surface = Surface::new(220).unwrap();
        let dc = unsafe { CreateCompatibleDC(0) };
        let mut render = |cursor, pull, greedy, jets, action| {
            surface.draw(
                Output::Preview(dc, 0, 0),
                Frame {
                    cursor,
                    pull,
                    greedy,
                    jets,
                    action,
                    pos: (0, 0),
                    t: 0.5,
                    mirror: false,
                    wall: Wall::Left,
                    trail: &[],
                    hover: false,
                    drag_halo: false,
                },
            );
            let c = &surface.canvas;
            let data = unsafe { slice::from_raw_parts(c.pixels, (c.width * c.height) as usize) };
            (c.width, c.height, data.to_vec())
        };
        let left = render((-900, 40), None, false, false, Action::Idle);
        let right = render((900, 40), None, false, false, Action::Idle);
        let hungry = render((900, 40), None, true, false, Action::Idle);
        let equipped = render((900, 40), None, false, true, Action::Idle);
        let pulled = render((900, 40), Some((1, 350, -140)), false, false, Action::Idle);
        let angry = render((900, 40), None, false, false, Action::Angry);
        let flat = render((900, 40), None, false, true, Action::Squash);
        let pad = 220 / 3;
        let pupil_x = |frame: &(i32, i32, Vec<u32>)| {
            let (mut sum, mut count) = (0, 0);
            for y in 19..48 {
                for x in 18..53 {
                    let c = frame.2[((y + pad) * frame.0 + x + pad) as usize];
                    if (c >> 24) > 240 && (c >> 16 & 255) < 40 {
                        sum += x;
                        count += 1;
                    }
                }
            }
            assert!(count > 0);
            sum as f32 / count as f32
        };
        assert!(pupil_x(&right) > pupil_x(&left) + 4.);
        let coin_pixels = |buf: &[u32]| {
            buf.iter()
                .filter(|&&p| {
                    (p >> 16 & 255) > 235
                        && (175..195).contains(&(p >> 8 & 255))
                        && (45..56).contains(&(p & 255))
                })
                .count()
        };
        assert!(coin_pixels(&hungry.2) > coin_pixels(&right.2) + 50);
        assert!(equipped.2.contains(&0xff51ccff));
        assert!(!right.2.contains(&0xff51ccff));
        assert_eq!(pulled.0, left.0 + 350);
        assert!(angry.2.contains(&0xffed555e));
        assert_ne!(equipped.2, flat.2);
        unsafe {
            DeleteDC(dc);
        }
    }
}
