use crate::{
    desktop::{notify, wear, wide},
    face::Face,
    motion::Action,
    surface::{Canvas, Frame, Output, Surface},
};
use std::{
    cell::{Cell, RefCell},
    mem::{size_of, zeroed},
    path::PathBuf,
    ptr,
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{
        Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE},
        Gdi::*,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED},
        HiDpi::*,
        Input::KeyboardAndMouse::SetFocus,
        WindowsAndMessaging::*,
    },
};

const CLASS: &str = "CyberSnail.Rust.Wardrobe";
const JETS: isize = 102;
const APPLY: isize = IDOK as isize;
const CANCEL: isize = IDCANCEL as isize;
const ANIMATE: usize = 1;
const WIDTH: i32 = 552;
const HEIGHT: i32 = 477;
const STAGE: [i32; 4] = [24, 70, 528, 312];
const CONTROLS: [(isize, [i32; 4]); 3] = [
    (JETS, [24, 349, 528, 409]),
    (CANCEL, [336, 425, 423, 459]),
    (APPLY, [433, 425, 528, 459]),
];
const INK: u32 = 0xf2f1ff;
const MUTED: u32 = 0xa5a9c4;
const EDGE: u32 = 0x333753;
const ACCENT: u32 = 0x99eaff;
const BASE: u32 = 0x101222;

#[derive(Clone, Copy)]
struct Layout(u32);

impl Layout {
    fn px(self, logical: i32) -> i32 {
        (logical * self.0 as i32 + 48) / 96
    }

    fn rect(self, [left, top, right, bottom]: [i32; 4]) -> RECT {
        RECT {
            left: self.px(left),
            top: self.px(top),
            right: self.px(right),
            bottom: self.px(bottom),
        }
    }
}

struct Preview {
    layout: Layout,
    surface: Surface,
    backdrop: Canvas,
    buffer: Canvas,
    fonts: Fonts,
    jets: bool,
    ignition: Option<Instant>,
}

thread_local! {
    static PREVIEW: RefCell<Option<Preview>> = const { RefCell::new(None) };
    static WINDOW: Cell<HWND> = const { Cell::new(0) };
}

pub(super) unsafe fn handle_key(message: &MSG) -> bool {
    let hwnd = WINDOW.get();
    if hwnd == 0
        || !(WM_KEYFIRST..=WM_KEYLAST).contains(&message.message)
        || (message.hwnd != hwnd && IsChild(hwnd, message.hwnd) == 0)
    {
        return false;
    }
    if message.message == WM_KEYDOWN {
        let id = GetDlgCtrlID(message.hwnd) as isize;
        match message.wParam {
            0x0d => SendMessageW(
                GetDlgItem(hwnd, if id == CANCEL { CANCEL } else { APPLY } as i32),
                BM_CLICK,
                0,
                0,
            ),
            0x1b => SendMessageW(hwnd, WM_CLOSE, 0, 0),
            _ => return IsDialogMessageW(hwnd, message) != 0,
        };
        return true;
    }
    IsDialogMessageW(hwnd, message) != 0
}

fn settings() -> std::io::Result<PathBuf> {
    let folder = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| std::io::Error::other("找不到本地应用数据目录"))?;
    Ok(PathBuf::from(folder)
        .join("CyberSnail")
        .join("classic-jets.txt"))
}
pub fn load() -> bool {
    settings()
        .ok()
        .and_then(|p| std::fs::read(p).ok())
        .is_some_and(|s| s == b"on")
}
fn save(jets: bool) -> std::io::Result<()> {
    let path = settings()?;
    std::fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, if jets { "on" } else { "off" })?;
    std::fs::rename(tmp, path)
}

impl Preview {
    fn new(layout: Layout, jets: bool) -> Result<Self, String> {
        let (w, h) = (layout.px(WIDTH), layout.px(HEIGHT));
        let mut backdrop = Canvas::new(w, h)?;
        let rect = layout.rect(STAGE);
        let pixels = backdrop.pixels_mut();
        pixels.fill(BASE);
        let width = (rect.right - rect.left) as f32;
        let height = (rect.bottom - rect.top) as f32;
        for y in rect.top..rect.bottom {
            let fy = (y - rect.top) as f32 / height;
            for x in rect.left..rect.right {
                let fx = (x - rect.left) as f32 / width;
                let dx = (fx - 0.54) * 2.5;
                let dy = (fy - 0.57) * 1.5;
                let lamp = (1. - dx * dx - dy * dy).max(0.).powi(2);
                let floor = (1. - ((fy - 0.83) * 8.).abs()).max(0.)
                    * (1. - ((fx - 0.56) * 3.).abs()).max(0.);
                let dx = fx - 0.51;
                let dy = fy - 0.82;
                let rings = [(0.29, 0.055, 0.55), (0.245, 0.037, 0.88)]
                    .into_iter()
                    .map(|(rx, ry, strength)| {
                        let r = (dx / rx).hypot(dy / ry);
                        let slope = (dx / (rx * rx * width)).hypot(dy / (ry * ry * height));
                        let distance = (r - 1.).abs() / (slope / r.max(0.001)).max(0.06);
                        (1. - distance).max(0.) * strength
                    })
                    .sum::<f32>();
                let red = (17. + lamp * 21. + floor * 4. + rings * 21.) as u32;
                let green = (18. + lamp * 12. + floor * 9. + rings * 33.) as u32;
                let blue = (34. + lamp * 36. + floor * 14. + rings * 63.) as u32;
                pixels[(y * w + x) as usize] = red << 16 | green << 8 | blue;
            }
        }
        Ok(Self {
            layout,
            surface: Surface::new(layout.px(194))?,
            backdrop,
            buffer: Canvas::new(w, h)?,
            fonts: Fonts::new(layout),
            jets,
            ignition: None,
        })
    }

    unsafe fn paint(&mut self, dc: HDC) {
        let l = self.layout;
        let dst = self.buffer.dc;
        BitBlt(
            dst,
            0,
            0,
            l.px(WIDTH),
            l.px(HEIGHT),
            self.backdrop.dc,
            0,
            0,
            SRCCOPY,
        );
        SetBkMode(dst, TRANSPARENT as i32);
        self.fonts.text(
            dst,
            l.rect([24, 18, 528, 57]),
            "衣柜",
            self.fonts.title,
            INK,
            DT_LEFT,
        );
        self.fonts.text(
            dst,
            l.rect([24, 317, 528, 343]),
            "背部装备",
            self.fonts.label,
            MUTED,
            DT_LEFT,
        );

        let stage = l.rect(STAGE);
        let clip = CreateRoundRectRgn(
            stage.left,
            stage.top,
            stage.right,
            stage.bottom,
            l.px(24),
            l.px(24),
        );
        // Mask off the four corners of the gradient before adding the scene.
        let corners = CreateRectRgnIndirect(&stage);
        CombineRgn(corners, corners, clip, RGN_DIFF);
        let cover = CreateSolidBrush(color(BASE));
        FillRgn(dst, corners, cover);
        DeleteObject(cover);
        DeleteObject(corners);

        let saved = SaveDC(dst);
        SelectClipRgn(dst, clip);
        let elapsed = self
            .ignition
            .map(|time| time.elapsed().as_secs_f32() / 0.72);
        if elapsed.is_some_and(|t| t >= 1.) {
            self.ignition = None;
        }
        let (action, t) = match elapsed {
            Some(t) if t < 1. => (Action::Fly, t),
            _ => (Action::Idle, 0.),
        };
        self.surface.draw(
            Output::Preview(dst, l.px(178), l.px(80)),
            Frame {
                pos: (0, 0),
                action,
                face: Face::Calm,
                t,
                mirror: false,
                trail: &[],
                hover: false,
                pull: None,
                squash: None,
                drag_halo: false,
                cursor: (l.px(140), l.px(140)),
                greedy: false,
                jets: self.jets,
            },
        );
        self.fonts.text(
            dst,
            l.rect([43, 87, 157, 113]),
            "经典小蜗",
            self.fonts.section,
            INK,
            DT_LEFT,
        );
        RestoreDC(dst, saved);
        let border = CreateSolidBrush(color(EDGE));
        FrameRgn(dst, clip, border, l.px(1), l.px(1));
        DeleteObject(border);
        DeleteObject(clip);
        BitBlt(dc, 0, 0, l.px(WIDTH), l.px(HEIGHT), dst, 0, 0, SRCCOPY);
    }

    unsafe fn button(&self, item: &DRAWITEMSTRUCT) {
        let dc = item.hDC;
        let l = self.layout;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let focused = item.itemState & ODS_FOCUS != 0;
        let id = item.CtlID as isize;
        let rect = item.rcItem;
        let full = CreateSolidBrush(color(BASE));
        FillRect(dc, &rect, full);
        DeleteObject(full);
        SetBkMode(dc, TRANSPARENT as i32);
        if id == JETS {
            let bg = if pressed {
                0x272c49
            } else if self.jets {
                0x1d2940
            } else {
                0x1b1e34
            };
            let edge = if self.jets { 0x47728e } else { EDGE };
            rounded(dc, rect, l.px(12), bg, if focused { ACCENT } else { edge });
            rounded(dc, l.rect([12, 10, 54, 50]), l.px(9), 0x15182b, 0x393b5a);
            // The two tilted nozzles echo the equipment in the live preview.
            for (x, y) in [(23, 22), (34, 18)] {
                let points = [
                    POINT {
                        x: l.px(x),
                        y: l.px(y),
                    },
                    POINT {
                        x: l.px(x + 5),
                        y: l.px(y - 3),
                    },
                    POINT {
                        x: l.px(x + 12),
                        y: l.px(y + 9),
                    },
                    POINT {
                        x: l.px(x + 7),
                        y: l.px(y + 12),
                    },
                ];
                let pen = CreatePen(PS_SOLID, l.px(1), color(0x7e9ec7));
                let brush = CreateSolidBrush(color(0x424e75));
                let old_pen = SelectObject(dc, pen);
                let old_brush = SelectObject(dc, brush);
                Polygon(dc, points.as_ptr(), points.len() as i32);
                SelectObject(dc, old_brush);
                SelectObject(dc, old_pen);
                DeleteObject(brush);
                DeleteObject(pen);
                stroke(dc, l, [(x + 9, y + 11), (x + 12, y + 16)], ACCENT);
            }
            self.fonts.text(
                dc,
                l.rect([67, 9, 391, 30]),
                "双联喷射器",
                self.fonts.section,
                INK,
                DT_LEFT,
            );
            self.fonts.text(
                dc,
                l.rect([67, 30, 391, 50]),
                "飞行时点火，待机时保留微光",
                self.fonts.label,
                MUTED,
                DT_LEFT,
            );
            let track = if self.jets { 0x20536b } else { 0x30344e };
            rounded(dc, l.rect([444, 19, 487, 41]), l.px(23), track, track);
            let knob = if self.jets { 467 } else { 447 };
            let dot = if self.jets { ACCENT } else { 0xa5a9c4 };
            rounded(dc, l.rect([knob, 22, knob + 16, 38]), l.px(16), dot, dot);
        } else {
            let (label, bg, edge, ink) = if id == APPLY {
                (
                    "应用",
                    if pressed { 0x7bc6e9 } else { ACCENT },
                    0xbff2ff,
                    0x11273d,
                )
            } else {
                ("取消", if pressed { 0x272c49 } else { BASE }, EDGE, INK)
            };
            rounded(dc, rect, l.px(9), bg, if focused { 0xe6e6ff } else { edge });
            self.fonts
                .text(dc, rect, label, self.fonts.action, ink, DT_CENTER);
        }
    }
}

struct Fonts {
    title: HFONT,
    section: HFONT,
    label: HFONT,
    action: HFONT,
}

impl Fonts {
    fn new(l: Layout) -> Self {
        let face = wide("Microsoft YaHei UI");
        let font = |height, weight| unsafe {
            CreateFontW(
                -l.px(height),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                DEFAULT_PITCH as u32,
                face.as_ptr(),
            )
        };
        Self {
            title: font(27, FW_SEMIBOLD as i32),
            section: font(15, FW_SEMIBOLD as i32),
            label: font(12, FW_NORMAL as i32),
            action: font(14, FW_SEMIBOLD as i32),
        }
    }

    unsafe fn text(&self, dc: HDC, mut rect: RECT, text: &str, font: HFONT, ink: u32, align: u32) {
        let old = SelectObject(dc, font);
        SetTextColor(dc, color(ink));
        DrawTextW(
            dc,
            wide(text).as_ptr(),
            -1,
            &mut rect,
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | align,
        );
        SelectObject(dc, old);
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for font in [self.title, self.section, self.label, self.action] {
            unsafe {
                DeleteObject(font);
            }
        }
    }
}

fn color(rgb: u32) -> COLORREF {
    (rgb & 0xff) << 16 | rgb & 0xff00 | (rgb >> 16) & 0xff
}

unsafe fn stroke(dc: HDC, l: Layout, [(x0, y0), (x1, y1)]: [(i32, i32); 2], rgb: u32) {
    let pen = CreatePen(PS_SOLID, l.px(1), color(rgb));
    let old = SelectObject(dc, pen);
    MoveToEx(dc, l.px(x0), l.px(y0), ptr::null_mut());
    LineTo(dc, l.px(x1), l.px(y1));
    SelectObject(dc, old);
    DeleteObject(pen);
}

unsafe fn rounded(dc: HDC, rect: RECT, radius: i32, fill: u32, edge: u32) {
    let brush = CreateSolidBrush(color(fill));
    let pen = CreatePen(PS_SOLID, 1, color(edge));
    let old_pen = SelectObject(dc, pen);
    let old_brush = SelectObject(dc, brush);
    RoundRect(
        dc,
        rect.left,
        rect.top,
        rect.right,
        rect.bottom,
        radius,
        radius,
    );
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    DeleteObject(brush);
    DeleteObject(pen);
}

fn fit_layout(dpi: u32, work: RECT, frame: RECT) -> Layout {
    let available_w = work.right - work.left - (frame.right - frame.left);
    let available_h = work.bottom - work.top - (frame.bottom - frame.top);
    Layout(
        (dpi as i32)
            .min(available_w * 96 / WIDTH)
            .min(available_h * 96 / HEIGHT)
            .max(1) as u32,
    )
}

unsafe fn fit_window(dpi: u32, work: RECT, requested: Option<(i32, i32)>) -> (Layout, RECT) {
    let mut frame = zeroed();
    AdjustWindowRectExForDpi(
        &mut frame,
        WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
        0,
        WS_EX_TOOLWINDOW,
        dpi,
    );
    let layout = fit_layout(dpi, work, frame);
    let width = layout.px(WIDTH) + frame.right - frame.left;
    let height = layout.px(HEIGHT) + frame.bottom - frame.top;
    let (x, y) = requested.unwrap_or((
        (work.left + work.right - width) / 2,
        (work.top + work.bottom - height) / 2,
    ));
    let left = x.clamp(work.left, (work.right - width).max(work.left));
    let top = y.clamp(work.top, (work.bottom - height).max(work.top));
    (
        layout,
        RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        },
    )
}

unsafe fn size_window(hwnd: HWND, rect: RECT) {
    SetWindowPos(
        hwnd,
        0,
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

fn jets_label(jets: bool) -> &'static str {
    if jets {
        "双联喷射器，已装备"
    } else {
        "双联喷射器，未装备"
    }
}

pub unsafe fn open(owner: HWND, jets: bool) -> Result<(), String> {
    let existing = WINDOW.get();
    if existing != 0 {
        SetForegroundWindow(existing);
        return Ok(());
    }
    let class = wide(CLASS);
    let instance = GetModuleHandleW(ptr::null());
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = Some(proc);
    wc.hInstance = instance;
    wc.hCursor = LoadCursorW(0, IDC_ARROW);
    wc.lpszClassName = class.as_ptr();
    if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let monitor = MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST);
    let mut info: MONITORINFO = zeroed();
    info.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(monitor, &mut info);
    let work = info.rcWork;
    let x = (work.left + work.right) / 2;
    let y = (work.top + work.bottom) / 2;
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        class.as_ptr(),
        wide("赛博小蜗 · 衣柜").as_ptr(),
        WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
        x,
        y,
        10,
        10,
        owner,
        0,
        instance,
        ptr::null(),
    );
    if hwnd == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let (layout, rect) = fit_window(GetDpiForWindow(hwnd).max(96), work, None);
    let preview = match Preview::new(layout, jets) {
        Ok(preview) => preview,
        Err(e) => {
            DestroyWindow(hwnd);
            return Err(e);
        }
    };
    let dark = 1i32;
    DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        (&dark as *const i32).cast(),
        size_of::<i32>() as u32,
    );
    size_window(hwnd, rect);

    for ((id, bounds), label) in CONTROLS.into_iter().zip([jets_label(jets), "取消", "应用"]) {
        let r = layout.rect(bounds);
        let child = CreateWindowExW(
            0,
            wide("BUTTON").as_ptr(),
            wide(label).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            hwnd,
            id,
            instance,
            ptr::null(),
        );
        if child == 0 {
            let error = std::io::Error::last_os_error();
            DestroyWindow(hwnd);
            return Err(error.to_string());
        }
    }
    PREVIEW.with(|p| p.replace(Some(preview)));
    WINDOW.set(hwnd);
    SetTimer(hwnd, ANIMATE, 33, None);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    SetFocus(GetDlgItem(hwnd, JETS as i32));
    Ok(())
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND if w as u16 as isize == JETS && (w >> 16) as u32 == BN_CLICKED => {
            let updated = PREVIEW.with(|p| {
                let mut p = p.borrow_mut();
                p.as_mut().map(|p| {
                    p.jets = !p.jets;
                    p.ignition = p.jets.then(Instant::now);
                    (p.jets, p.layout.rect(STAGE))
                })
            });
            if let Some((jets, stage)) = updated {
                SetWindowTextW(l, wide(jets_label(jets)).as_ptr());
                InvalidateRect(l, ptr::null(), 0);
                InvalidateRect(hwnd, &stage, 0);
            }
        }
        WM_COMMAND if w as u16 as isize == APPLY => {
            let jets = PREVIEW.with(|p| p.borrow().as_ref().is_some_and(|p| p.jets));
            match save(jets) {
                Ok(()) => {
                    wear(jets);
                    DestroyWindow(hwnd);
                }
                Err(e) => notify(&format!("无法保存衣柜设置：{e}")),
            }
        }
        WM_COMMAND if w as u16 as isize == CANCEL => {
            DestroyWindow(hwnd);
        }
        WM_TIMER if w == ANIMATE => {
            let rect = PREVIEW.with(|p| p.borrow().as_ref().map(|p| p.layout.rect(STAGE)));
            if let Some(rect) = rect {
                InvalidateRect(hwnd, &rect, 0);
            }
        }
        WM_DRAWITEM => {
            PREVIEW.with(|p| {
                if let Some(p) = p.borrow().as_ref() {
                    p.button(&*(l as *const DRAWITEMSTRUCT));
                }
            });
            return 1;
        }
        WM_DPICHANGED => {
            let suggested = &*(l as *const RECT);
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(
                MonitorFromRect(suggested, MONITOR_DEFAULTTONEAREST),
                &mut info,
            ) == 0
            {
                return 0;
            }
            let (layout, rect) = fit_window(
                w as u16 as u32,
                info.rcWork,
                Some((suggested.left, suggested.top)),
            );
            let jets = PREVIEW.with(|p| p.borrow().as_ref().map(|p| p.jets));
            if let Some(jets) = jets {
                if let Ok(preview) = Preview::new(layout, jets) {
                    PREVIEW.with(|p| p.replace(Some(preview)));
                    size_window(hwnd, rect);
                    for (id, bounds) in CONTROLS {
                        let r = layout.rect(bounds);
                        MoveWindow(
                            GetDlgItem(hwnd, id as i32),
                            r.left,
                            r.top,
                            r.right - r.left,
                            r.bottom - r.top,
                            1,
                        );
                    }
                    InvalidateRect(hwnd, ptr::null(), 0);
                }
            }
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            PREVIEW.with(|p| {
                if let Some(p) = p.borrow_mut().as_mut() {
                    p.paint(dc);
                }
            });
            EndPaint(hwnd, &ps);
        }
        WM_DESTROY => {
            KillTimer(hwnd, ANIMATE);
            WINDOW.set(0);
            PREVIEW.with(|p| p.replace(None));
        }
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scaled_window_fits_short_work_area() {
        let work = RECT {
            left: -1280,
            top: 0,
            right: 0,
            bottom: 680,
        };
        let (layout, rect) = unsafe { fit_window(168, work, Some((-150, 500))) };
        assert!(
            rect.left >= work.left
                && rect.top >= work.top
                && rect.right <= work.right
                && rect.bottom <= work.bottom
        );
        assert!(layout.px(HEIGHT) < 680 && layout.px(CONTROLS[2].1[3]) <= layout.px(HEIGHT));
    }
    #[test]
    #[ignore = "opens the native wardrobe; run explicitly with a private settings directory"]
    fn wardrobe_preview_apply_and_cancel() {
        let sandbox = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("wardrobe-test-{}", std::process::id()));
        std::fs::create_dir(&sandbox).unwrap();
        // This test runs alone in a dedicated test process.
        std::env::set_var("LOCALAPPDATA", &sandbox);
        unsafe {
            assert!(!load());
            open(0, false).unwrap();
            let hwnd = WINDOW.get();
            assert_eq!(
                windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus(),
                GetDlgItem(hwnd, JETS as i32)
            );
            SendDlgItemMessageW(hwnd, JETS as i32, BM_CLICK, 0, 0);
            UpdateWindow(hwnd);
            assert!(PREVIEW.with(|p| p.borrow().as_ref().unwrap().jets));
            assert!(!load());
            let mut key: MSG = zeroed();
            key.hwnd = GetDlgItem(hwnd, JETS as i32);
            key.message = WM_KEYDOWN;
            key.wParam = 0x0d;
            assert!(handle_key(&key));
            assert_eq!(WINDOW.get(), 0);
            assert!(load());
            open(0, load()).unwrap();
            let hwnd = WINDOW.get();
            assert!(PREVIEW.with(|p| p.borrow().as_ref().unwrap().jets));
            SendDlgItemMessageW(hwnd, JETS as i32, BM_CLICK, 0, 0);
            key.hwnd = GetDlgItem(hwnd, JETS as i32);
            key.wParam = 0x09;
            assert!(handle_key(&key));
            assert_eq!(
                windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus(),
                GetDlgItem(hwnd, CANCEL as i32)
            );
            key.hwnd = GetDlgItem(hwnd, CANCEL as i32);
            key.wParam = 0x1b;
            assert!(handle_key(&key));
            assert_eq!(WINDOW.get(), 0);
            assert!(load());
            open(0, load()).unwrap();
            let hwnd = WINDOW.get();
            SendDlgItemMessageW(hwnd, JETS as i32, BM_CLICK, 0, 0);
            SendDlgItemMessageW(hwnd, APPLY as i32, BM_CLICK, 0, 0);
            assert!(!load());
        }
        std::fs::remove_file(settings().unwrap()).unwrap();
        std::fs::remove_dir(sandbox.join("CyberSnail")).unwrap();
        std::fs::remove_dir(sandbox).unwrap();
    }
}
