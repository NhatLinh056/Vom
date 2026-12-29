use crate::live::{Hub, MediaCmd};
use std::{path::{Path, PathBuf}, sync::mpsc};

pub struct Window;
impl Window {
    pub fn new(_: &eframe::CreationContext, _: &Hub) -> Self { Window }
    pub fn place(&mut self, _monitor: usize, _size: egui::Vec2, _hidden: bool) {}
    pub fn cursor(&self, _ppp: f32) -> Option<egui::Pos2> { None }
    pub fn shape(&mut self, _outline: &[egui::Pos2], _ppp: f32) {}
    pub fn drag_out(&self, _: &eframe::Frame, _: &Path) -> bool { false }
}
pub fn single_instance() -> bool { true }
pub fn start(_: &Hub, _: mpsc::Receiver<MediaCmd>) {}
pub fn apps() -> Vec<(String, PathBuf)> { vec![] }
pub fn set_volume(_: f32) {}
pub fn toggle_mute() {}
pub fn set_autostart(_: bool) -> bool { true }
pub fn beep() {}
pub fn protect(b: &[u8]) -> Option<Vec<u8>> { Some(b.to_vec()) }
pub fn unprotect(b: &[u8]) -> Option<Vec<u8>> { Some(b.to_vec()) }
pub fn copy_files(_: &[PathBuf]) -> bool { false }
pub fn snip_ocr(h: &Hub) { h.answer(|| Err("Chỉ chạy trên Windows.".into())) }
pub fn monitors() -> usize { 1 }
pub fn cpu_load(sys: &mut sysinfo::System) -> f32 { sys.refresh_cpu_usage(); sys.global_cpu_usage() }
