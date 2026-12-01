#![cfg_attr(not(test), windows_subsystem = "windows")]
mod desktop;
mod eyes;
mod file_drop;
mod motion;
mod recycle;
mod surface;
mod wardrobe;
fn main() {
    if let Err(error) = desktop::run() {
        desktop::notify(&format!("启动失败：{error}"));
    }
}
