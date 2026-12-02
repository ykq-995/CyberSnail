use super::*;
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::POINTL,
        System::{Com::IDataObject, Ole::*, SystemServices::MODIFIERKEYS_FLAGS},
        UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName},
    },
};

// Exercise the production handlers on a private layered HWND. The test never
// registers a hotkey or tray icon, moves the system cursor, or recycles a file.
#[test]
fn layered_window_gestures_and_file_hover() {
    unsafe {
        let instance = GetModuleHandleW(ptr::null());
        let class = wide("CyberSnail.Test.Gestures");
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        assert_ne!(RegisterClassW(&wc), 0);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            ptr::null(),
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
        assert_ne!(hwnd, 0);
        initialize_pet(hwnd).unwrap();
        crate::file_drop::register(hwnd).unwrap();
        let mut eye = 0;
        with_pet(|p| {
            p.visible = true;
            let (x, y) = (
                p.surface.pad + p.surface.pet_width * 64 / 400,
                p.surface.pad + p.surface.pet_height * 61 / 387,
            );
            eye = (y << 16 | x) as isize;
            p.rest();
        });
        SendMessageW(hwnd, WM_LBUTTONDOWN, 0, eye);
        with_pet(|p| {
            let pull = p.pull.as_mut().unwrap();
            assert_eq!(pull.eye, 0);
            pull.start.0 -= 710;
            p.tick();
            let mut r = zeroed();
            GetWindowRect(hwnd, &mut r);
            assert!(r.right - r.left >= 700);
        });
        SendMessageW(hwnd, WM_LBUTTONUP, 0, eye);
        with_pet(|p| {
            assert!(p.action == Action::Fly);
            assert_eq!(p.launch.unwrap().settle(0.).1 .0, crate::motion::Wall::Left);
            for next in [Action::Squash, Action::Angry, Action::Idle] {
                if p.action == Action::Angry {
                    p.start = Instant::now() - Duration::from_millis(1500);
                    p.tick();
                    assert!(p.action == Action::Angry);
                }
                p.start = Instant::now() - Duration::from_secs(3);
                p.tick();
                assert!(p.action == next);
            }
            assert_eq!(p.anchor, p.position);
        });
        SendMessageW(hwnd, WM_LBUTTONDOWN, 0, eye);
        SendMessageW(hwnd, WM_CAPTURECHANGED, 0, 0);
        with_pet(|p| assert!(p.pull.is_none() && p.action == Action::Idle));
        ReleaseCapture();

        let path = wide(&std::env::current_exe().unwrap().to_string_lossy());
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None).unwrap();
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject).unwrap();
        assert_eq!(
            crate::file_drop::read_paths(&data).unwrap(),
            [std::env::current_exe().unwrap()]
        );
        let mut near = POINTL::default();
        let mut shell = POINTL::default();
        with_pet(|p| {
            near.x = p.anchor.0 + p.surface.pet_width / 5;
            near.y = p.anchor.1 + p.surface.pet_height * 57 / 100;
            shell = POINTL {
                x: p.anchor.0 + p.surface.pet_width * 64 / 100,
                y: near.y,
            };
        });
        let target = crate::file_drop::target();
        let keys = MODIFIERKEYS_FLAGS(1);
        let mut effect = DROPEFFECT_COPY;
        target.DragEnter(&data, keys, near, &mut effect).unwrap();
        assert_eq!(effect, DROPEFFECT_NONE);
        with_pet(|p| assert!(p.greedy && p.pending.is_none()));
        effect = DROPEFFECT_COPY;
        target.DragOver(keys, shell, &mut effect).unwrap();
        assert_eq!(effect, DROPEFFECT_COPY);
        target.DragLeave().unwrap();
        with_pet(|p| assert!(!p.greedy && p.pending.is_none()));
        effect = DROPEFFECT_COPY;
        target.DragEnter(&data, keys, shell, &mut effect).unwrap();
        effect = DROPEFFECT_COPY;
        target.Drop(&data, keys, near, &mut effect).unwrap();
        assert_eq!(effect, DROPEFFECT_NONE);
        with_pet(|p| assert!(!p.greedy && p.pending.is_none()));
        with_pet(|p| {
            p.start(Action::Swallow);
            p.result = Some(1);
            p.finish_feed();
            assert!(p.action == Action::Burst);
            p.start(Action::Swallow);
            p.result = Some(0);
            p.finish_feed();
            assert!(p.action == Action::Idle);
        });
        drop(target);
        drop(data);
        drop(item);
        DestroyWindow(hwnd);
        OleUninitialize();
        PET.with(|c| c.replace(None));
        UnregisterClassW(class.as_ptr(), instance);
    }
}
