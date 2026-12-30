use crate::live::{AudioCmd, Hub, MediaCmd};
use std::{path::{Path, PathBuf}, sync::mpsc};

pub type Handle = ();

pub struct Window {
    pub whole: bool,
    pub pacer: crate::core::clock::Pacer,
    pub spent: std::time::Duration,
}
impl Window {
    pub fn new(_: Handle, _: &Hub) -> Self { Window { whole: false, pacer: Default::default(), spent: Default::default() } }
    pub fn place(&mut self, _monitor: usize, _size: egui::Vec2, _hidden: bool) {}
    pub fn next_frame(&mut self, _every: u32, _last: std::time::Instant, _flowing: bool) -> Option<(f64, f64)> { None }
    pub fn touched(&self) -> bool { false }
    pub fn about(&self) -> String { String::new() }
    pub fn cursor(&self, _ppp: f32) -> Option<egui::Pos2> { None }
    pub fn shape(&mut self, _outline: &[egui::Pos2], _bay: Option<egui::Rect>, _ppp: f32) {}
    pub fn drag_out(&self, _: &Path) -> bool { false }
}
pub fn single_instance() -> bool { true }
pub fn start(_: &Hub, _: mpsc::Receiver<MediaCmd>, _: mpsc::Receiver<AudioCmd>) {}
pub fn set_autostart(_: bool) -> bool { true }
pub fn beep() {}
pub fn show_file(_: &Path) {}
pub fn installed() -> Option<bool> { None }
pub fn protect(b: &[u8]) -> Option<Vec<u8>> { Some(b.to_vec()) }
pub fn unprotect(b: &[u8]) -> Option<Vec<u8>> { Some(b.to_vec()) }
pub fn copy_files(_: &[PathBuf]) -> bool { false }
pub fn copy_text(_: &str) -> bool { false }
pub fn clipboard_text() -> Option<String> { None }
pub fn memory() -> (f64, f64) { (0.0, 0.0) }
pub fn fullscreen() -> bool { false }
pub fn monitors() -> usize { 1 }
