use crate::{
    face::Face,
    motion::{orbit, Action, Launch},
    recycle,
    surface::{Frame, Output, Surface},
};
use std::{
    cell::RefCell,
    ffi::OsString,
    mem::{size_of, zeroed},
    os::windows::{ffi::OsStringExt, process::CommandExt},
    path::PathBuf,
    process::Command,
    ptr,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{
        Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
        WindowsAndMessaging::*,
    },
};

const TRAY: u32 = WM_APP + 1;
const SHOW: u32 = WM_APP + 2;
const REPORT: u32 = WM_APP + 3;
const WM_MOUSELEAVE: u32 = 0x02A3;
const FRAME: usize = 1;
const EYES: usize = 2;
const CHECK_RELEASE: usize = 3;
const CLASS: &str = "CyberSnail.Rust.Desktop";
pub(super) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn notify(message: &str) {
    unsafe {
        MessageBoxW(
            0,
            wide(message).as_ptr(),
            wide("赛博小蜗").as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}
fn open_bin() {
    let _ = Command::new("explorer.exe")
        .arg("shell:RecycleBinFolder")
        .spawn();
}

fn update(manual: bool) {
    let script = std::env::current_exe()
        .unwrap_or_default()
        .with_file_name("update.ps1");
    if !script.is_file() {
        if manual {
            notify("找不到更新组件，请重新运行安装包。");
        }
        return;
    }
    let shell =
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut cmd = Command::new(shell);
    cmd.creation_flags(0x08000000)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(script)
        .args(["-CurrentVersion", env!("CARGO_PKG_VERSION")]);
    if manual {
        cmd.arg("-Manual");
    }
    if let Err(e) = cmd.spawn() {
        if manual {
            notify(&e.to_string());
        }
    }
}
fn primary_pressed() -> bool {
    unsafe {
        let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        };
        GetAsyncKeyState(key as i32) < 0
    }
}
fn cursor() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut p);
    }
    (p.x, p.y)
}
fn area() -> [i32; 4] {
    area_at(cursor())
}
fn area_at((x, y): (i32, i32)) -> [i32; 4] {
    unsafe {
        let p = POINT { x, y };
        let screen = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(screen, &mut info);
        let r = info.rcWork;
        [r.left, r.top, r.right, r.bottom]
    }
}
fn pick(hwnd: HWND) -> Vec<PathBuf> {
    unsafe {
        let mut buf = vec![0u16; 65535];
        let mut dialog: OPENFILENAMEW = zeroed();
        dialog.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        let title = wide("选择要送入回收站的文件");
        let filter = wide("所有文件\0*.*\0");
        dialog.hwndOwner = hwnd;
        dialog.lpstrTitle = title.as_ptr();
        dialog.lpstrFilter = filter.as_ptr();
        dialog.lpstrFile = buf.as_mut_ptr();
        dialog.nMaxFile = buf.len() as u32;
        dialog.Flags = OFN_EXPLORER
            | OFN_ALLOWMULTISELECT
            | OFN_FILEMUSTEXIST
            | OFN_NODEREFERENCELINKS
            | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut dialog) == 0 {
            return vec![];
        }
        let parts: Vec<_> = buf
            .split(|&x| x == 0)
            .take_while(|x| !x.is_empty())
            .map(OsString::from_wide)
            .collect();
        match parts.as_slice() {
            [one] => vec![one.into()],
            [folder, names @ ..] => names
                .iter()
                .map(|n| PathBuf::from(folder).join(n))
                .collect(),
            _ => vec![],
        }
    }
}
struct Pull {
    eye: usize,
    start: (i32, i32),
}
impl Pull {
    fn offset(&self) -> (i32, i32) {
        let (x, y) = cursor();
        let (dx, dy) = ((x - self.start.0) as f32, (y - self.start.1) as f32);
        let scale = (1200. / dx.hypot(dy)).min(1.);
        ((dx * scale) as i32, (dy * scale) as i32)
    }
}
struct Pet {
    pull: Option<Pull>,
    launch: Option<Launch>,
    greedy: bool,
    jets: bool,
    hwnd: HWND,
    surface: Surface,
    action: Action,
    start: Instant,
    anchor: (i32, i32),
    position: (i32, i32),
    bounds: [i32; 4],
    visible: bool,
    hover: bool,
    mirror: bool,
    drag: Option<(i32, i32, i32, i32)>,
    trail: Vec<(i32, i32)>,
    pending: Option<Receiver<(usize, Vec<String>)>>,
    result: Option<usize>,
    details: String,
}
impl Pet {
    fn ready(&self) -> bool {
        matches!(self.action, Action::Idle | Action::Blink)
            && self.pending.is_none()
            && self.pull.is_none()
    }
    fn paint(&mut self, t: f32) {
        let pull = self.pull.as_ref().and_then(|p| {
            let (dx, dy) = p.offset();
            (dx.abs().max(dy.abs()) >= 4).then_some((p.eye, dx, dy))
        });
        self.surface.draw(
            Output::Desktop(self.hwnd),
            Frame {
                pos: self.position,
                action: self.action,
                face: Face::during(self.action, pull.is_some()),
                t,
                mirror: self.mirror,
                trail: &self.trail,
                hover: self.hover,
                pull,
                squash: self
                    .launch
                    .filter(|_| self.action == Action::Squash)
                    .map(|launch| launch.settle(t).1),
                drag_halo: self.ready() && self.drag.is_none() && primary_pressed(),
                cursor: cursor(),
                greedy: self.greedy,
                jets: self.jets,
            },
        );
    }
    fn start(&mut self, action: Action) {
        unsafe {
            KillTimer(self.hwnd, EYES);
            let style = GetWindowLongW(self.hwnd, GWL_EXSTYLE);
            if matches!(action, Action::Enter | Action::Leave) {
                SetWindowLongW(self.hwnd, GWL_EXSTYLE, style | WS_EX_TRANSPARENT as i32);
            }
            if action != Action::Blink {
                self.greedy = false;
            }
            self.action = action;
            self.start = Instant::now();
            self.trail.clear();
            if matches!(action, Action::Enter | Action::Leave) {
                self.bounds = area();
                self.visible = true;
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.paint(0.0);
            let interval = if matches!(action, Action::Fly | Action::Squash) {
                16
            } else {
                33
            };
            SetTimer(self.hwnd, FRAME, interval, None);
        }
    }
    fn rest(&mut self) {
        unsafe {
            KillTimer(self.hwnd, FRAME);
            SetWindowLongW(
                self.hwnd,
                GWL_EXSTYLE,
                GetWindowLongW(self.hwnd, GWL_EXSTYLE) & !(WS_EX_TRANSPARENT as i32),
            );
            self.action = Action::Idle;
            self.launch = None;
            self.mirror = false;
            self.trail.clear();
            self.position = self.anchor;
            self.paint(0.0);
            if self.visible {
                SetTimer(self.hwnd, FRAME, 50, None);
                SetTimer(self.hwnd, EYES, 5200, None);
            }
        }
    }
    fn end_drag(&mut self, released: bool) {
        if let Some(pull) = self.pull.take() {
            let offset = pull.offset();
            if released && offset.0.abs().max(offset.1.abs()) >= 4 {
                let size = (self.surface.pet_width, self.surface.pet_height);
                let bounds = area_at((self.position.0 + size.0 / 2, self.position.1 + size.1 / 2));
                let launch = Launch::new(self.position, offset, bounds, size);
                self.position = launch.fly(0.);
                self.anchor = launch.rest();
                self.launch = Some(launch);
                self.start(Action::Fly);
            } else {
                self.rest();
            }
        }
        self.drag = None;
        unsafe {
            if GetCapture() == self.hwnd {
                ReleaseCapture();
            }
        }
    }
    fn tick(&mut self) {
        if !self.visible {
            return;
        }
        if self.action == Action::Idle {
            self.paint(0.0);
            return;
        }
        let seconds = self
            .launch
            .map_or(self.action.seconds(), |launch| launch.duration(self.action));
        let t = (self.start.elapsed().as_secs_f32() / seconds).min(1.0);
        if matches!(self.action, Action::Enter | Action::Leave) {
            let next = orbit(
                t,
                self.anchor,
                self.bounds,
                (self.surface.pet_width, self.surface.pet_height),
            );
            let dx = next.0 - self.position.0;
            if dx.abs() > 4 {
                self.mirror = dx > 0;
            }
            self.position = next;
            if self.trail.len() >= 12 {
                self.trail.remove(0);
            }
            self.trail.push((
                next.0
                    + if self.mirror {
                        0
                    } else {
                        self.surface.pet_width
                    },
                next.1 + self.surface.pet_height * 4 / 5,
            ));
        }
        if let Some(launch) = self.launch {
            match self.action {
                Action::Fly => self.position = launch.fly(t),
                Action::Squash => self.position = launch.settle(t).0,
                _ => {}
            }
        }
        if t < 1.0 {
            self.paint(t);
            return;
        }
        match self.action {
            Action::Fly => self.start(Action::Squash),
            Action::Squash => self.start(Action::Angry),
            Action::Leave => {
                self.visible = false;
                unsafe {
                    ShowWindow(self.hwnd, SW_HIDE);
                }
                self.rest();
            }
            Action::Swallow => {
                self.paint(1.0);
                unsafe {
                    KillTimer(self.hwnd, FRAME);
                }
                self.finish_feed();
            }
            _ => self.rest(),
        }
    }
    fn finish_feed(&mut self) {
        if let Some(n) = self.result.take() {
            if n > 0 {
                self.start(Action::Burst)
            } else {
                self.rest()
            }
        }
    }
    fn feed(&mut self, paths: Vec<PathBuf>) {
        if !self.ready() || paths.is_empty() {
            return;
        }
        if !self.visible {
            self.visible = true;
            unsafe {
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
        }
        self.start(Action::Swallow);
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let hwnd = self.hwnd;
        std::thread::spawn(move || {
            let _ = tx.send(recycle::send(paths));
            unsafe {
                PostMessageW(hwnd, REPORT, 0, 0);
            }
        });
    }
    fn report(&mut self) {
        if let Some((n, failed)) = self.pending.take().and_then(|r| r.recv().ok()) {
            self.details = format!(
                "已回收 {n} 项，未完成 {} 项。\\r\\n{}",
                failed.len(),
                failed.join("\\r\\n")
            )
            .replace("\\r\\n", "\r\n");
            self.result = Some(n);
            if self.start.elapsed().as_secs_f32() >= Action::Swallow.seconds() {
                self.finish_feed();
            }
            if !failed.is_empty() {
                unsafe {
                    let mut tip = tray(self.hwnd);
                    tip.uFlags = NIF_INFO;
                    put(&mut tip.szInfoTitle, "有项目无法回收");
                    put(&mut tip.szInfo, "请从托盘菜单查看上次回收详情。");
                    Shell_NotifyIconW(NIM_MODIFY, &tip);
                }
            }
        }
    }
    fn toggle(&mut self) {
        if self.ready() {
            self.start(if self.visible {
                Action::Leave
            } else {
                Action::Enter
            });
        }
    }
}
thread_local! {static PET:RefCell<Option<Pet>>=const{RefCell::new(None)};}
fn with_pet(f: impl FnOnce(&mut Pet)) {
    PET.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            if let Some(p) = slot.as_mut() {
                f(p);
            }
        }
    });
}
pub(super) fn wear(jets: bool) {
    with_pet(|p| p.jets = jets);
}
fn put(dst: &mut [u16], s: &str) {
    let max = dst.len() - 1;
    for (out, c) in dst.iter_mut().take(max).zip(s.encode_utf16()) {
        *out = c;
    }
}
unsafe fn tray(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = 1;
    n
}
unsafe fn add_tray(hwnd: HWND, icon: HICON) {
    let mut n = tray(hwnd);
    n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    n.uCallbackMessage = TRAY;
    n.hIcon = icon;
    put(&mut n.szTip, "赛博小蜗");
    Shell_NotifyIconW(NIM_ADD, &n);
}
unsafe fn menu(hwnd: HWND) {
    let m = CreatePopupMenu();
    let mut visible = false;
    let mut ready = false;
    let mut details = String::new();
    with_pet(|p| {
        visible = p.visible;
        ready = p.ready();
        details = p.details.clone();
    });
    for (id, label) in [
        (
            1,
            if visible {
                "收起小蜗"
            } else {
                "呼出小蜗"
            },
        ),
        (2, "选择文件送入回收站…"),
        (3, "打开回收站"),
        (4, "上次回收详情"),
        (7, "衣柜…"),
        (5, "检查更新"),
        (6, "退出小蜗"),
    ] {
        let disabled = (!ready && matches!(id, 1 | 2 | 6)) || (id == 4 && details.is_empty());
        AppendMenuW(
            m,
            if disabled { MF_GRAYED } else { MF_STRING },
            id,
            wide(label).as_ptr(),
        );
    }
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        m,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        hwnd,
        ptr::null(),
    );
    DestroyMenu(m);
    match cmd {
        1 => with_pet(|p| p.toggle()),
        2 => {
            let paths = pick(hwnd);
            with_pet(|p| p.feed(paths));
        }
        3 => open_bin(),
        4 => notify(&details),
        7 => {
            let mut current = false;
            with_pet(|p| current = p.jets);
            if let Err(e) = crate::wardrobe::open(hwnd, current) {
                notify(&e);
            }
        }
        5 => update(true),
        6 => {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        _ => {}
    }
}
pub(super) unsafe fn drop_paths(drop: HDROP) -> Vec<PathBuf> {
    let count = DragQueryFileW(drop, u32::MAX, ptr::null_mut(), 0);
    let mut paths = Vec::new();
    for i in 0..count {
        let len = DragQueryFileW(drop, i, ptr::null_mut(), 0);
        let mut name = vec![0u16; len as usize + 1];
        DragQueryFileW(drop, i, name.as_mut_ptr(), len + 1);
        paths.push(OsString::from_wide(&name[..len as usize]).into());
    }
    paths
}

pub(super) fn drag_over(point: Option<(i32, i32)>) -> bool {
    let mut accept = false;
    with_pet(|p| {
        p.greedy = false;
        if let Some((x, y)) = point.filter(|_| p.ready() && p.visible && p.drag.is_none()) {
            let (x, y) = (
                x - p.position.0 + p.surface.pad,
                y - p.position.1 + p.surface.pad,
            );
            p.greedy = p.surface.near_shell(x, y);
            accept = p.surface.shell(x, y);
        }
    });
    accept
}
pub(super) fn drop_feed(point: (i32, i32), paths: Vec<PathBuf>) -> bool {
    let mut accepted = false;
    with_pet(|p| {
        let (x, y) = (
            point.0 - p.position.0 + p.surface.pad,
            point.1 - p.position.1 + p.surface.pad,
        );
        if !paths.is_empty() && p.ready() && p.visible && p.drag.is_none() && p.surface.shell(x, y)
        {
            p.feed(paths);
            accepted = true;
        }
    });
    accepted
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
    match msg {
        WM_TIMER if w == CHECK_RELEASE => update(false),
        WM_TIMER if w == FRAME => with_pet(|p| {
            // A no-activate window may miss button-up outside the visible pixels.
            if (p.pull.is_some() || p.drag.is_some()) && !primary_pressed() {
                p.end_drag(true);
            }
            p.tick();
        }),
        WM_TIMER if w == EYES => with_pet(|p| {
            if p.visible && p.ready() && p.drag.is_none() {
                p.start(Action::Blink);
            }
        }),
        WM_HOTKEY => with_pet(|p| p.toggle()),
        SHOW => with_pet(|p| {
            if !p.visible && p.ready() {
                p.start(Action::Enter);
            }
        }),
        REPORT => with_pet(|p| p.report()),
        TRAY => match l as u32 {
            WM_LBUTTONDBLCLK => with_pet(|p| p.toggle()),
            WM_RBUTTONUP => menu(hwnd),
            _ => {}
        },
        WM_RBUTTONUP => menu(hwnd),
        WM_LBUTTONDBLCLK => with_pet(|p| {
            if p.ready() && p.surface.shell(x, y) {
                open_bin();
            }
        }),
        WM_LBUTTONDOWN => with_pet(|p| {
            if p.ready() && !p.surface.shell(x, y) {
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                if let Some(eye) = p.surface.hit_eye(x, y) {
                    p.rest();
                    p.pull = Some(Pull {
                        eye,
                        start: (pt.x, pt.y),
                    });
                } else {
                    p.drag = Some((pt.x, pt.y, p.anchor.0, p.anchor.1));
                }
                SetCapture(hwnd);
            }
        }),
        WM_MOUSEMOVE => with_pet(|p| {
            if !p.ready() {
                return;
            }
            if let Some((sx, sy, ax, ay)) = p.drag {
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                let [left, top, right, bottom] = area();
                p.anchor = (
                    (ax + pt.x - sx).clamp(left, (right - p.surface.pet_width).max(left)),
                    (ay + pt.y - sy).clamp(top, (bottom - p.surface.pet_height).max(top)),
                );
                p.position = p.anchor;
                p.paint(0.0);
            } else {
                let over = p.surface.shell(x, y);
                if over != p.hover {
                    p.hover = over;
                    p.paint(0.0);
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut track);
                }
            }
        }),
        WM_MOUSELEAVE => with_pet(|p| {
            if p.hover {
                p.hover = false;
                p.paint(0.0);
            }
        }),
        WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE => with_pet(|p| {
            p.end_drag(msg == WM_LBUTTONUP);
        }),
        WM_DROPFILES => {
            let drop = w as HDROP;
            let mut pt = POINT { x: 0, y: 0 };
            DragQueryPoint(drop, &mut pt);
            with_pet(|p| {
                if !p.ready() || !p.surface.shell(pt.x, pt.y) {
                    return;
                }
                p.feed(drop_paths(drop));
            });
            DragFinish(drop);
        }
        WM_CLOSE => {
            let mut busy = false;
            with_pet(|p| busy = p.pending.is_some());
            if !busy {
                DestroyWindow(hwnd);
            }
        }
        WM_DESTROY => {
            crate::file_drop::revoke(hwnd);
            Shell_NotifyIconW(NIM_DELETE, &tray(hwnd));
            UnregisterHotKey(hwnd, 1);
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}
fn initialize_pet(hwnd: HWND) -> Result<(), String> {
    let bounds = area();
    let width = ((bounds[3] - bounds[1]) * 19 / 100).clamp(132, 220);
    let surface = Surface::new(width)?;
    let anchor = (bounds[2] - width - 36, bounds[3] - surface.pet_height - 32);
    PET.with(|cell| {
        *cell.borrow_mut() = Some(Pet {
            hwnd,
            surface,
            action: Action::Idle,
            start: Instant::now(),
            anchor,
            position: anchor,
            bounds,
            visible: false,
            hover: false,
            mirror: false,
            drag: None,
            pull: None,
            launch: None,
            greedy: false,
            jets: crate::wardrobe::load(),
            trail: Vec::with_capacity(12),
            pending: None,
            result: None,
            details: String::new(),
        })
    });
    Ok(())
}
pub fn run() -> Result<(), String> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let lock = CreateMutexW(ptr::null(), 0, wide("Local\\CyberSnail.Rust.2").as_ptr());
        if lock == 0 {
            return Err("无法创建单实例锁".into());
        }
        let existing = GetLastError() == ERROR_ALREADY_EXISTS;
        let class = wide(CLASS);
        if existing {
            for _ in 0..15 {
                let hwnd = FindWindowW(class.as_ptr(), ptr::null());
                if hwnd != 0 {
                    PostMessageW(hwnd, SHOW, 0, 0);
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            CloseHandle(lock);
            return Ok(());
        }
        let instance = GetModuleHandleW(ptr::null());
        let mut wc: WNDCLASSW = zeroed();
        wc.style = CS_DBLCLKS;
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        wc.hCursor = LoadCursorW(0, IDC_ARROW);
        if RegisterClassW(&wc) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class.as_ptr(),
            wide("赛博小蜗").as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            0,
            0,
            instance,
            ptr::null(),
        );
        if hwnd == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        initialize_pet(hwnd)?;
        crate::file_drop::register(hwnd)?;
        let icon_path = std::env::current_exe()
            .unwrap_or_default()
            .with_file_name("Pet.ico");
        let icon = LoadImageW(
            0,
            wide(&icon_path.to_string_lossy()).as_ptr(),
            IMAGE_ICON,
            32,
            32,
            LR_LOADFROMFILE,
        );
        add_tray(
            hwnd,
            if icon != 0 {
                icon
            } else {
                LoadIconW(0, IDI_APPLICATION)
            },
        );
        if RegisterHotKey(hwnd, 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_F10 as u32) == 0 {
            RegisterHotKey(
                hwnd,
                1,
                MOD_CONTROL | MOD_SHIFT | MOD_ALT | MOD_NOREPEAT,
                0x53,
            );
        }

        with_pet(|p| p.start(Action::Enter));
        SetTimer(hwnd, CHECK_RELEASE, 24 * 60 * 60 * 1000, None);
        update(false);
        let mut message: MSG = zeroed();
        while GetMessageW(&mut message, 0, 0, 0) > 0 {
            if crate::wardrobe::handle_key(&message) {
                continue;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        windows::Win32::System::Ole::OleUninitialize();
        PET.with(|c| c.borrow_mut().take());
        if icon != 0 {
            DestroyIcon(icon);
        }
        CloseHandle(lock);
        Ok(())
    }
}

#[cfg(test)]
#[path = "desktop_tests.rs"]
mod tests;
