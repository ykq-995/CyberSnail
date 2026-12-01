use std::{
    collections::HashSet,
    ffi::OsStr,
    os::windows::ffi::OsStrExt,
    path::{Component, Path, PathBuf},
};
use windows::{
    core::PCWSTR,
    Win32::{System::Com::*, UI::Shell::*},
};
use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;

fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(Some(0)).collect()
}

fn recycle_one(path: &Path, bin: &IShellItem) -> Result<(), String> {
    let raw = wide(path.as_os_str());
    unsafe {
        let item: IShellItem =
            SHCreateItemFromParsingName(PCWSTR(raw.as_ptr()), None).map_err(|e| e.to_string())?;
        let parent = item.GetParent().map_err(|e| e.to_string())?;
        let transfer: ITransferSource = parent
            .BindToHandler(None, &BHID_Transfer)
            .map_err(|e| e.to_string())?;
        let _receipt = transfer
            .RecycleItem(&item, bin, 0)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn process(paths: Vec<PathBuf>, bin: &IShellItem) -> (usize, Vec<String>) {
    let mut inputs = paths;
    inputs.sort_by_key(|p| p.components().count());
    let mut seen = HashSet::new();
    let mut directories = Vec::<String>::new();
    let mut failed = Vec::new();
    let mut count = 0;
    for path in inputs {
        let key = path.to_string_lossy().to_lowercase();
        if !seen.insert(key.clone()) || directories.iter().any(|d| key.starts_with(d)) {
            continue;
        }
        let mut parts = path.components();
        let drive = match parts.next() {
            Some(Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_)) => {
                p.as_os_str()
            }
            _ => {
                failed.push(format!("{}：仅支持本机固定磁盘", path.display()));
                continue;
            }
        };
        let root = PathBuf::from(drive).join(r"\");
        if !path.is_absolute()
            || path.parent().is_none()
            || path.components().any(|p| p == Component::ParentDir)
            || unsafe { GetDriveTypeW(wide(root.as_os_str()).as_ptr()) } != 3
        {
            failed.push(format!("{}：路径不受支持", path.display()));
            continue;
        }
        let is_dir = path.is_dir();
        match recycle_one(&path, bin) {
            Ok(()) => {
                count += 1;
                if is_dir {
                    directories.push(format!("{key}\\"));
                }
            }
            Err(e) => failed.push(format!("{}：{e}", path.display())),
        }
    }
    (count, failed)
}

pub fn send(paths: Vec<PathBuf>) -> (usize, Vec<String>) {
    unsafe {
        if let Err(e) = CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() {
            return (0, vec![e.to_string()]);
        }
        let result = match SHGetKnownFolderItem::<_, IShellItem>(
            &FOLDERID_RecycleBinFolder,
            KNOWN_FOLDER_FLAG(0),
            None,
        ) {
            Ok(bin) => process(paths, &bin),
            Err(e) => (0, vec![e.to_string()]),
        };
        CoUninitialize();
        result
    }
}
