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

pub struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *mut u32,
    pub width: i32,
    pub height: i32,
    pub pet_width: i32,
    pub pet_height: i32,
    sprite: Vec<u32>,
    pub pad: i32,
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
                pet_width: width,
                pet_height: height,
                sprite,
                pad,
            })
        }
    }
    pub fn shell(&self, x: i32, y: i32) -> bool {
        let x = ((x - self.pad) as f32 / self.pet_width as f32 - 0.64) / 0.37;
        let y = ((y - self.pad) as f32 / self.pet_height as f32 - 0.57) / 0.36;
        x * x + y * y < 1.0
    }
    pub fn draw(
        &mut self,
        hwnd: HWND,
        pos: (i32, i32),
        action: Action,
        t: f32,
        mirror: bool,
        trail: &[(i32, i32)],
        hover: bool,
    ) {
        let pixels =
            unsafe { slice::from_raw_parts_mut(self.pixels, (self.width * self.height) as usize) };
        pixels.fill(0);
        let w = self.width;
        let h = self.height;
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
        let eyes = (action == Action::Blink).then(|| crate::eyes::Eyes::at(t));
        for y in 0..self.pet_height {
            for x in 0..self.pet_width {
                let source_x = if mirror { self.pet_width - 1 - x } else { x };
                let color = match &eyes {
                    Some(eyes) => {
                        eyes.pixel(&self.sprite, self.pet_width, self.pet_height, source_x, y)
                    }
                    None => self.sprite[(y * self.pet_width + source_x) as usize],
                };
                if color >> 24 > 0 {
                    pixels[((y + self.pad) * w + x + self.pad) as usize] = color;
                }
            }
        }
        let cx = self.pad + (self.pet_width as f32 * 0.62) as i32;
        let cy = self.pad + (self.pet_height as f32 * 0.59) as i32;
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
            UpdateLayeredWindow(
                hwnd,
                0,
                &POINT {
                    x: pos.0 - self.pad,
                    y: pos.1 - self.pad,
                },
                &SIZE { cx: w, cy: h },
                self.dc,
                &POINT { x: 0, y: 0 },
                0,
                &blend,
                ULW_ALPHA,
            );
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
