use crate::{
    effects::Effects,
    face::{self, Face},
    motion::{Action, Wall},
};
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
    pub face: Face,
    pub t: f32,
    pub mirror: bool,
    pub trail: &'a [(i32, i32)],
    pub hover: bool,
    pub pull: Option<(usize, i32, i32)>,
    pub squash: Option<(Wall, f32)>,
    pub drag_halo: bool,
    pub cursor: (i32, i32),
    pub greedy: bool,
    pub jets: bool,
}
pub(super) struct Canvas {
    pub(super) dc: HDC,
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
    squash_source: Vec<u32>,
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
            squash_source: Vec::new(),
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
        let sx = x as f32 * 400. / self.pet_width as f32;
        let sy = y as f32 * 387. / self.pet_height as f32;
        (0..2)
            .rev()
            .find(|&i| crate::eyes::eye_head(i, sx, sy))
            .or_else(|| crate::eyes::stalk(sx, sy))
    }
    pub fn draw(&mut self, output: Output, frame: Frame) {
        let Frame {
            pos,
            action,
            face,
            t,
            mirror,
            trail,
            hover,
            pull,
            squash,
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
        let pull = pull.map(|(i, dx, dy)| {
            let scale = 400. / self.pet_width as f32;
            (
                i,
                (
                    dx as f32 * scale * if mirror { -1. } else { 1. },
                    dy as f32 * scale,
                ),
            )
        });
        if let Some((i, offset)) = pull {
            let mut raster = Effects::new(pixels, (w, h), (ox, oy), self.pet_width, mirror);
            face::stretch(&mut raster, i, offset);
        }
        let face_x = if mirror { 0.78 } else { 0.22 };
        let gx = (cursor.0 - pos.0) as f32 - face_x * self.pet_width as f32;
        let gy = (cursor.1 - pos.1) as f32 - 0.22 * self.pet_height as f32;
        let length = gx.hypot(gy).max(18.);
        let gaze = (if mirror { -gx / length } else { gx / length }, gy / length);
        let eyes =
            crate::eyes::Eyes::at(if action == Action::Blink { t } else { 0. }, gaze, greedy);
        for y in 0..self.pet_height {
            for x in 0..self.pet_width {
                let source_x = if mirror { self.pet_width - 1 - x } else { x };
                let color = if face == Face::Calm {
                    eyes.pixel(&self.sprite, self.pet_width, self.pet_height, source_x, y)
                } else {
                    let sx = source_x as f32 * 400. / self.pet_width as f32;
                    let sy = y as f32 * 387. / self.pet_height as f32;
                    if crate::eyes::eye_art(sx, sy) {
                        continue;
                    }
                    let skin = face.skin(
                        &self.sprite,
                        (self.pet_width, self.pet_height),
                        source_x,
                        y,
                        (sx, sy),
                    );
                    if let Some((i, _)) =
                        pull.filter(|&(i, _)| crate::eyes::stalk(sx, sy) == Some(i))
                    {
                        let keep = ((sy - [175., 170.][i]) / 9.).clamp(0., 1.);
                        multiply_alpha(skin, (keep * 255.).round() as u32)
                    } else {
                        skin
                    }
                };
                if color >> 24 > 0 {
                    let pixel = &mut pixels[((y + oy) * w + x + ox) as usize];
                    *pixel = if *pixel != 0 && color >> 24 < 255 {
                        color + multiply_alpha(*pixel, 255 - (color >> 24))
                    } else {
                        color
                    };
                }
            }
        }
        let seconds = self.epoch.elapsed().as_secs_f32();
        let mut effects = Effects::new(pixels, (w, h), (ox, oy), self.pet_width, mirror);
        effects.shell(action, t, seconds, hover);
        if jets {
            effects.jets(action, t, seconds);
        }
        if face != Face::Calm {
            face.draw(&mut effects, pull, gaze, t);
        }
        if let Some((wall, force)) = squash.filter(|(_, force)| *force > 0.015) {
            self.squash_source.clear();
            self.squash_source.extend_from_slice(pixels);
            pixels.fill(0);
            let scale = 1. - 0.50 * force;
            let pivot = match wall {
                Wall::Left => (ox, h / 2),
                Wall::Right => (ox + self.pet_width, h / 2),
                Wall::Top => (w / 2, oy),
                Wall::Bottom => (w / 2, oy + self.pet_height),
            };
            let (kx, ky) = if matches!(wall, Wall::Left | Wall::Right) {
                (scale, 1.)
            } else {
                (1., scale)
            };
            for y in 0..h {
                for x in 0..w {
                    let u = ((x - pivot.0) as f32 / kx).round() as i32 + pivot.0;
                    let v = ((y - pivot.1) as f32 / ky).round() as i32 + pivot.1;
                    if (0..w).contains(&u) && (0..h).contains(&v) {
                        pixels[(y * w + x) as usize] = self.squash_source[(v * w + u) as usize];
                    }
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
                    AlphaBlend(dc, x - ox, y - oy, w, h, self.canvas.dc, 0, 0, w, h, blend);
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

fn multiply_alpha(color: u32, opacity: u32) -> u32 {
    let channel = |shift: u32| (((color >> shift & 255) * opacity + 127) / 255) << shift;
    channel(24) | channel(16) | channel(8) | channel(0)
}

impl Canvas {
    pub(super) fn pixels_mut(&mut self) -> &mut [u32] {
        unsafe { slice::from_raw_parts_mut(self.pixels, (self.width * self.height) as usize) }
    }

    pub(super) fn new(w: i32, h: i32) -> Result<Self, String> {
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
                    face: Face::during(action, pull.is_some()),
                    pos: (0, 0),
                    t: 0.5,
                    mirror: false,
                    squash: (action == Action::Squash).then_some((Wall::Left, 0.8)),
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
        let flying = render((900, 40), None, false, true, Action::Fly);
        let burst = render((900, 40), None, false, false, Action::Burst);
        let pulled = render((900, 40), Some((1, 350, -140)), false, false, Action::Idle);
        let pulled_left = render((-250, 0), Some((0, -140, -30)), false, false, Action::Idle);
        let angry = render((900, 40), None, false, false, Action::Angry);
        let flat = render((900, 40), None, false, true, Action::Squash);
        let grounded = render((900, 40), None, false, false, Action::Squash);
        let floor = (surface.pad + surface.pet_height) * grounded.0;
        assert!(grounded.2[floor as usize..].iter().all(|pixel| *pixel == 0));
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
        let engine = |x, y| ((pad + y) * equipped.0 + pad + x) as usize;
        assert_ne!(equipped.2[engine(146, 180)], right.2[engine(146, 180)]);
        assert_ne!(equipped.2[engine(177, 164)], right.2[engine(177, 164)]);
        assert!((214..230).any(|y| (145..175).any(|x| {
            let p = engine(x, y);
            equipped.2[p] == 0 && flying.2[p] >> 24 > 18
        })));
        let spark_pixels = (64..197)
            .flat_map(|y| (75..213).map(move |x| engine(x, y)))
            .filter(|&p| (burst.2[p] >> 16 & 255) > (right.2[p] >> 16 & 255) + 25)
            .count();
        assert!(spark_pixels > 20);
        assert_eq!(pulled.0, left.0 + 350);
        for (frame, eye, dx, dy) in [(&pulled, 1, 350i32, -140i32), (&pulled_left, 0, -140, -30)] {
            let (x, y) = crate::eyes::TIPS[eye];
            let (ox, oy) = (pad + (-dx).max(0), pad + (-dy).max(0));
            let (x, y) = (x * 0.55, y * 0.55);
            let eye_radius = [45., 36.][eye] * 0.55;
            let radius = eye_radius * 0.91;
            for step in 0..24 {
                let angle = step as f32 * std::f32::consts::TAU / 24.;
                let px = ox + dx + (x + radius * angle.cos()).round() as i32;
                let py = oy + dy + (y + radius * angle.sin()).round() as i32;
                assert!(frame.2[(py * frame.0 + px) as usize] >> 24 >= 240);
            }
            let old_center = (oy + y.round() as i32) * frame.0 + ox + x.round() as i32;
            assert!(frame.2[old_center as usize] >> 24 < 30);
            let center_x = (ox + dx) as f32 + x;
            let center_y = (oy + dy) as f32 + y;
            let lash_pixels = ((center_y - eye_radius * 1.4) as i32..center_y as i32)
                .flat_map(|py| {
                    (center_x as i32..(center_x + eye_radius * 1.6) as i32).map(move |px| (px, py))
                })
                .filter(|&(px, py)| {
                    (px as f32 - center_x).hypot(py as f32 - center_y) > eye_radius * 1.08
                        && frame.2[(py * frame.0 + px) as usize] >> 24 > 100
                })
                .count();
            assert!(lash_pixels > 16);
        }
        let mouth = |frame: &(i32, i32, Vec<u32>), offset_y, offset_x| {
            let i = ((pad + offset_y + 121) * frame.0 + pad + offset_x + 47) as usize;
            frame.2[i]
        };
        assert_ne!(mouth(&pulled, 140, 0), mouth(&right, 0, 0));
        assert_ne!(mouth(&pulled, 140, 0), mouth(&angry, 0, 0));
        let cheek = (103..131).flat_map(|y| (35..61).map(move |x| engine(x, y)));
        assert!(cheek.filter(|&p| angry.2[p] != right.2[p]).count() > 40);
        assert_ne!(equipped.2, flat.2);
        unsafe {
            DeleteDC(dc);
        }
    }
}
