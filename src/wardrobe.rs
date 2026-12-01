use crate::{
    desktop::{notify, wear, wide},
    motion::Action,
    surface::{Frame, Output, Surface},
};
use std::{
    cell::{Cell, RefCell},
    mem::zeroed,
    path::PathBuf,
    ptr,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

const CLASS: &str = "CyberSnail.Rust.Wardrobe";
const SKIN: isize = 101;
const JETS: isize = 102;
const APPLY: isize = IDOK as isize;
struct Preview {
    surface: Surface,
    jets: bool,
}
thread_local! {static PREVIEW:RefCell<Option<Preview>>=const{RefCell::new(None)};}
thread_local! {static WINDOW:Cell<HWND>=const{Cell::new(0)};}
pub(super) unsafe fn handle_key(message: &MSG) -> bool {
    let hwnd = WINDOW.get();
    hwnd != 0
        && (WM_KEYFIRST..=WM_KEYLAST).contains(&message.message)
        && (message.hwnd == hwnd || IsChild(hwnd, message.hwnd) != 0)
        && IsDialogMessageW(hwnd, message) != 0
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
unsafe fn control(
    parent: HWND,
    class: &str,
    text: &str,
    style: u32,
    rect: [i32; 4],
    id: isize,
) -> HWND {
    let [x, y, w, h] = rect;
    let child = CreateWindowExW(
        0,
        wide(class).as_ptr(),
        wide(text).as_ptr(),
        WS_CHILD | WS_VISIBLE | style,
        x,
        y,
        w,
        h,
        parent,
        id,
        GetModuleHandleW(ptr::null()),
        ptr::null(),
    );
    SendMessageW(
        child,
        WM_SETFONT,
        GetStockObject(DEFAULT_GUI_FONT) as usize,
        1,
    );
    child
}
pub unsafe fn open(owner: HWND, jets: bool) -> Result<(), String> {
    let class = wide(CLASS);
    let existing = WINDOW.get();
    if existing != 0 {
        SetForegroundWindow(existing);
        return Ok(());
    }
    let surface = Surface::new(180)?;
    let instance = GetModuleHandleW(ptr::null());
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = Some(proc);
    wc.hInstance = instance;
    wc.hCursor = LoadCursorW(0, IDC_ARROW);
    wc.hbrBackground = GetSysColorBrush(COLOR_WINDOW);
    wc.lpszClassName = class.as_ptr();
    if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let style = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 300,
        bottom: 330,
    };
    AdjustWindowRectEx(&mut rect, style, 0, WS_EX_TOOLWINDOW);
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        class.as_ptr(),
        wide("赛博小蜗 · 衣柜").as_ptr(),
        style,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        rect.right - rect.left,
        rect.bottom - rect.top,
        owner,
        0,
        instance,
        ptr::null(),
    );
    if hwnd == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    control(hwnd, "STATIC", "皮肤", 0, [18, 19, 45, 25], 0);
    let combo = control(
        hwnd,
        "COMBOBOX",
        "",
        WS_TABSTOP | CBS_DROPDOWNLIST as u32,
        [70, 14, 211, 120],
        SKIN,
    );
    SendMessageW(combo, CB_ADDSTRING, 0, wide("经典小蜗").as_ptr() as isize);
    SendMessageW(combo, CB_SETCURSEL, 0, 0);
    let check = control(
        hwnd,
        "BUTTON",
        "双联喷射器",
        WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        [20, 239, 260, 28],
        JETS,
    );
    SendMessageW(check, BM_SETCHECK, jets as usize, 0);
    control(
        hwnd,
        "BUTTON",
        "应用",
        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        [190, 282, 90, 30],
        APPLY,
    );
    PREVIEW.with(|p| p.replace(Some(Preview { surface, jets })));
    WINDOW.set(hwnd);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    SetFocus(combo);
    Ok(())
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND if w as u16 as isize == JETS => {
            let checked = SendMessageW(l, BM_GETCHECK, 0, 0) == 1;
            PREVIEW.with(|p| {
                if let Some(p) = p.borrow_mut().as_mut() {
                    p.jets = checked;
                }
            });
            InvalidateRect(hwnd, ptr::null(), 1);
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
        WM_PAINT => {
            let mut ps = zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            PREVIEW.with(|p| {
                if let Some(p) = p.borrow_mut().as_mut() {
                    p.surface.draw(
                        Output::Preview(dc, 60, 53),
                        Frame {
                            pos: (0, 0),
                            action: Action::Idle,
                            t: 0.,
                            mirror: false,
                            trail: &[],
                            hover: false,
                            pull: None,
                            wall: crate::motion::Wall::Left,
                            drag_halo: false,
                            cursor: (90, 90),
                            greedy: false,
                            jets: p.jets,
                        },
                    );
                }
            });
            EndPaint(hwnd, &ps);
        }
        WM_COMMAND if w as u16 as i32 == IDCANCEL => {
            DestroyWindow(hwnd);
        }
        WM_DESTROY => {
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
                SendDlgItemMessageW(hwnd, SKIN as i32, CB_GETCURSEL, 0, 0),
                0
            );
            SendDlgItemMessageW(hwnd, JETS as i32, BM_CLICK, 0, 0);
            UpdateWindow(hwnd);
            assert!(PREVIEW.with(|p| p.borrow().as_ref().unwrap().jets));
            assert!(!load());
            SendDlgItemMessageW(hwnd, APPLY as i32, BM_CLICK, 0, 0);
            assert_eq!(WINDOW.get(), 0);
            assert!(load());
            open(0, load()).unwrap();
            let hwnd = WINDOW.get();
            assert_eq!(SendDlgItemMessageW(hwnd, JETS as i32, BM_GETCHECK, 0, 0), 1);
            SendDlgItemMessageW(hwnd, JETS as i32, BM_CLICK, 0, 0);
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
            assert!(load());
        }
        std::fs::remove_file(settings().unwrap()).unwrap();
        std::fs::remove_dir(sandbox.join("CyberSnail")).unwrap();
        std::fs::remove_dir(sandbox).unwrap();
    }
}
