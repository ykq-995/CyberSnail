use crate::desktop::{drag_over, drop_feed, drop_paths};
use std::cell::Cell;
use windows::{
    core::{implement, Result},
    Win32::{
        Foundation::{HWND, POINTL},
        System::{Com::*, Ole::*, SystemServices::MODIFIERKEYS_FLAGS},
    },
};

fn files() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
        ..Default::default()
    }
}
pub(super) unsafe fn read_paths(data: &IDataObject) -> Result<Vec<std::path::PathBuf>> {
    let mut medium = data.GetData(&files())?;
    let paths = if medium.tymed == TYMED_HGLOBAL.0 as u32 {
        drop_paths(medium.u.hGlobal.0 as isize)
    } else {
        Vec::new()
    };
    ReleaseStgMedium(&mut medium);
    Ok(paths)
}
#[implement(IDropTarget)]
struct Target {
    files: Cell<bool>,
}
impl Target_Impl {
    fn over(&self, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            let allowed = (*effect).0 & DROPEFFECT_COPY.0 != 0 && self.files.get();
            let shell = drag_over(allowed.then_some((pt.x, pt.y)));
            *effect = if shell {
                DROPEFFECT_COPY
            } else {
                DROPEFFECT_NONE
            };
        }
        Ok(())
    }
}
#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Option<&IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.files
            .set(data.is_some_and(|d| unsafe { d.QueryGetData(&files()).is_ok() }));
        self.over(pt, effect)
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.over(pt, effect)
    }
    fn DragLeave(&self) -> Result<()> {
        self.files.set(false);
        drag_over(None);
        Ok(())
    }
    fn Drop(
        &self,
        data: Option<&IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.over(pt, effect)?;
        self.DragLeave()?;
        unsafe {
            if *effect == DROPEFFECT_COPY {
                *effect = DROPEFFECT_NONE;
                if let Some(data) = data {
                    if drop_feed((pt.x, pt.y), read_paths(data)?) {
                        *effect = DROPEFFECT_COPY;
                    }
                }
            }
        }
        Ok(())
    }
}
pub(super) fn target() -> IDropTarget {
    Target {
        files: Cell::new(false),
    }
    .into()
}
pub unsafe fn register(hwnd: isize) -> std::result::Result<(), String> {
    OleInitialize(None).map_err(|e| e.to_string())?;
    let target = target();
    RegisterDragDrop(HWND(hwnd as _), &target).map_err(|e| {
        OleUninitialize();
        e.to_string()
    })
}
pub unsafe fn revoke(hwnd: isize) {
    let _ = RevokeDragDrop(HWND(hwnd as _));
}
