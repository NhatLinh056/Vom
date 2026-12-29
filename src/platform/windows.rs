use crate::live::{decode_art, Hub, Media, MediaCmd, Power, Toast};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{path::{Path, PathBuf}, sync::mpsc, thread::sleep, time::{Duration, Instant}};
use windows::{
    core::{w, PCWSTR, PWSTR},
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::{Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status}, Ocr::OcrEngine},
    Storage::Streams::{DataReader, DataWriter},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::*,
        Graphics::Gdi::*,
        Media::Audio::{eConsole, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator},
        Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB},
        System::{Com::*, DataExchange::*, Diagnostics::Debug::MessageBeep, Memory::*, Ole::CF_HDROP, Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS}, Threading::{CreateMutexW, GetCurrentProcessId, GetSystemTimes}},
        UI::{HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI}, Input::KeyboardAndMouse::{RegisterHotKey, MOD_ALT, MOD_NOREPEAT, VK_OEM_3}, Shell::DROPFILES, WindowsAndMessaging::*},
    },
};

type Res<T> = windows::core::Result<T>;

// ---------- the notch window ----------

pub struct Window {
    hwnd: HWND,
    placed: Option<(usize, i32, i32, bool, Instant)>,
    shape: Vec<(i32, i32)>,
    _tray: Option<tray_icon::TrayIcon>,
}

impl Window {
    pub fn new(cc: &eframe::CreationContext, hub: &Hub) -> Self {
        let hwnd = match cc.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => HWND(h.hwnd.get() as _),
            _ => HWND::default(),
        };
        Self { hwnd, placed: None, shape: vec![], _tray: tray(hub) }
    }

    /// Centres the window on the top edge of the chosen screen, or parks it above the screen.
    pub fn place(&mut self, monitor: usize, size: egui::Vec2, hidden: bool) {
        let mons = monitor_list();
        let Some(&(r, scale)) = mons.get(monitor).or(mons.first()) else { return };
        let (w, h) = ((size.x * scale).round() as i32, (size.y * scale).round() as i32);
        let x = r.left + (r.right - r.left - w) / 2;
        let y = if hidden { r.top - h - 40 - (r.bottom - r.top) * 4 } else { r.top };
        let mut now = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut now);
            let right_place = now == RECT { left: x, top: y, right: x + w, bottom: y + h };
            // Other always-on-top windows can climb over the notch, so claim the top spot now and then.
            let stale = self.placed.is_none_or(|p| (p.0, p.1, p.2, p.3) != (monitor, x, y, hidden) || p.4.elapsed() > Duration::from_secs(20));
            if !right_place || stale {
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_NOOWNERZORDER);
                self.placed = Some((monitor, x, y, hidden, Instant::now()));
            }
        }
    }

    /// Where the cursor is right now, in window points, wherever on the screens that may be.
    /// Windows' own "mouse left" message can wait behind a steady stream of repaints.
    pub fn cursor(&self, ppp: f32) -> Option<egui::Pos2> {
        let (mut p, mut r) = (POINT::default(), RECT::default());
        unsafe {
            GetCursorPos(&mut p).ok()?;
            GetWindowRect(self.hwnd, &mut r).ok()?;
        }
        Some(egui::pos2((p.x - r.left) as f32 / ppp, (p.y - r.top) as f32 / ppp))
    }

    /// Cuts the window to the notch outline; clicks outside it reach whatever is underneath.
    pub fn shape(&mut self, outline: &[egui::Pos2], ppp: f32) {
        let pts: Vec<(i32, i32)> = outline.iter().map(|p| ((p.x * ppp).round() as i32, (p.y * ppp).round() as i32)).collect();
        if pts == self.shape {
            return;
        }
        let raw: Vec<POINT> = pts.iter().map(|&(x, y)| POINT { x, y }).collect();
        unsafe {
            let rgn = CreatePolygonRgn(&raw, WINDING);
            // On success the system owns the region.
            if !rgn.is_invalid() && SetWindowRgn(self.hwnd, Some(rgn), true) == 0 {
                let _ = DeleteObject(rgn.into());
            }
        }
        self.shape = pts;
    }

    pub fn drag_out(&self, frame: &eframe::Frame, file: &Path) -> bool {
        let icon = include_bytes!("../../assets/icon.png").to_vec();
        // The drag crate panics where it could return an error; a failed drag must not close the app.
        let go = || drag::start_drag(frame, drag::DragItem::Files(vec![file.to_path_buf()]), drag::Image::Raw(icon), |_, _| {}, drag::Options::default()).is_ok();
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(go)).unwrap_or(false)
    }
}

fn monitor_list() -> Vec<(RECT, f32)> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> windows::core::BOOL {
        let out = &mut *(out.0 as *mut Vec<(RECT, f32, bool)>);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut mi).as_bool() {
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            out.push((mi.rcMonitor, x as f32 / 96.0, mi.dwFlags & 1 != 0));
        }
        true.into()
    }
    let mut v: Vec<(RECT, f32, bool)> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|m| (!m.2, m.0.left, m.0.top));
    v.into_iter().map(|m| (m.0, m.1)).collect()
}

pub fn monitors() -> usize {
    monitor_list().len()
}

fn tray(hub: &Hub) -> Option<tray_icon::TrayIcon> {
    use tray_icon::{menu::{Menu, MenuEvent, MenuItem}, Icon, TrayIconBuilder};
    let img = image::load_from_memory(include_bytes!("../../assets/icon.png")).ok()?.thumbnail(32, 32).to_rgba8();
    let icon = Icon::from_rgba(img.to_vec(), img.width(), img.height()).ok()?;
    let menu = Menu::new();
    let (set, quit) = (MenuItem::new("Cài đặt", true, None), MenuItem::new("Thoát Vòm", true, None));
    menu.append_items(&[&set, &quit]).ok()?;
    let (h, set_id, quit_id) = (hub.clone(), set.id().clone(), quit.id().clone());
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        h.set(|l| {
            l.open_settings |= e.id == set_id;
            l.quit |= e.id == quit_id;
        })
    }));
    TrayIconBuilder::new().with_icon(icon).with_tooltip("Vòm").with_menu(Box::new(menu)).build().ok()
}

pub fn single_instance() -> bool {
    unsafe {
        // The handle is kept open on purpose: it is what marks the app as running.
        let h = CreateMutexW(None, false, w!("Local\\VomNotchSingleInstance"));
        !(h.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS)
    }
}

// ---------- background watchers ----------

pub fn start(hub: &Hub, rx: mpsc::Receiver<MediaCmd>) {
    hub.go(move |h| {
        init_com();
        loop {
            let _ = media_loop(&h, &rx);
            sleep(Duration::from_secs(3));
        }
    });
    hub.go(audio_loop);
    hub.go(slow_loop);
    hub.go(clipboard_loop);
    hub.go(hotkey_loop);
    hub.go(|h| {
        let _ = brightness_loop(&h);
    });
}

fn init_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn media_loop(h: &Hub, rx: &mpsc::Receiver<MediaCmd>) -> Res<()> {
    let mgr = Manager::RequestAsync()?.get()?;
    loop {
        let session = mgr.GetCurrentSession().ok();
        match rx.recv_timeout(Duration::from_millis(600)) {
            Ok(cmd) => {
                if let Some(s) = &session {
                    let _ = match cmd {
                        MediaCmd::Toggle => s.TryTogglePlayPauseAsync().and_then(|o| o.get()),
                        MediaCmd::Next => s.TrySkipNextAsync().and_then(|o| o.get()),
                        MediaCmd::Prev => s.TrySkipPreviousAsync().and_then(|o| o.get()),
                        MediaCmd::Seek(t) => s.TryChangePlaybackPositionAsync((t * 1e7) as i64).and_then(|o| o.get()),
                    };
                    sleep(Duration::from_millis(120));
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => sleep(Duration::from_millis(600)),
            Err(_) => {}
        }
        let read = session.as_ref().and_then(|s| read_session(s).ok()).filter(|(m, _)| !m.title.is_empty());
        let (changed, visible) = {
            let mut l = h.lock();
            let old = l.media.clone();
            let id = |m: &Option<Media>| m.as_ref().map(|m| (m.title.clone(), m.artist.clone()));
            let new = read.as_ref().map(|r| r.0.clone());
            let changed = id(&old) != id(&new);
            if let Some((_, pos)) = &read {
                (l.pos, l.pos_at) = (*pos, Some(Instant::now()));
            }
            if changed {
                l.art = None;
            }
            let visible = old != new;
            l.media = new;
            (changed, visible)
        };
        if visible {
            h.ctx.request_repaint();
        }
        if changed {
            h.song_changed();
            // Players publish the cover a moment after the title.
            let (id, s) = (h.lock().song, session.clone());
            h.go(move |h| {
                init_com();
                for wait in [100, 700, 1500] {
                    sleep(Duration::from_millis(wait));
                    let art = s.as_ref().and_then(|s| thumbnail(s).ok()).and_then(|b| decode_art(&b));
                    if art.is_some() {
                        h.set(|l| if l.song == id { l.art = art });
                        return;
                    }
                }
            });
        }
    }
}

fn read_session(s: &Session) -> Res<(Media, f64)> {
    let p = s.TryGetMediaPropertiesAsync()?.get()?;
    let playing = s.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing;
    let t = s.GetTimelineProperties()?;
    let sec = |x: windows::Foundation::TimeSpan| x.Duration as f64 / 1e7;
    let dur = sec(t.EndTime()?) - sec(t.StartTime()?);
    let mut pos = sec(t.Position()?);
    if playing {
        // Players report a position only now and then, stamped with when it was true.
        let since_1601 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) + 11_644_473_600.0;
        let age = since_1601 - t.LastUpdatedTime()?.UniversalTime as f64 / 1e7;
        if (0.0..36_000.0).contains(&age) {
            pos += age;
        }
    }
    let app = s.SourceAppUserModelId()?.to_string();
    let app = app.rsplit(['!', '\\']).next().unwrap_or("").trim_end_matches(".exe").to_string();
    Ok((Media { title: p.Title()?.to_string(), artist: p.Artist()?.to_string(), app, playing, dur }, pos))
}

fn thumbnail(s: &Session) -> Res<Vec<u8>> {
    let st = s.TryGetMediaPropertiesAsync()?.get()?.Thumbnail()?.OpenReadAsync()?.get()?;
    let n = st.Size()?.min(12 << 20) as u32;
    let r = DataReader::CreateDataReader(&st)?;
    r.LoadAsync(n)?.get()?;
    let mut buf = vec![0; r.UnconsumedBufferLength()? as usize];
    r.ReadBytes(&mut buf)?;
    Ok(buf)
}

fn endpoint() -> Res<(IAudioEndpointVolume, String, String)> {
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let raw = dev.GetId()?;
        let id = raw.to_string().unwrap_or_default();
        CoTaskMemFree(Some(raw.0 as _));
        let name = dev.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string();
        Ok((dev.Activate(CLSCTX_ALL, None)?, id, name))
    }
}

fn audio_loop(h: Hub) {
    init_com();
    let mut cur: Option<(IAudioEndpointVolume, String, String)> = None;
    let mut last: Option<(f32, bool)> = None;
    let mut tick = 0u32;
    loop {
        if tick % 8 == 0 || cur.is_none() {
            let new = endpoint().ok();
            let id = |c: &Option<(IAudioEndpointVolume, String, String)>| c.as_ref().map(|c| c.1.clone());
            if id(&new) != id(&cur) {
                if let (Some(n), true) = (&new, tick > 0) {
                    let name = n.2.clone();
                    h.set(|l| l.toast(Toast::Info { title: "Đang phát ra".into(), detail: name }));
                }
                last = None;
                h.lock().output = new.as_ref().map(|n| n.2.clone()).unwrap_or_default();
            }
            cur = new;
        }
        if let Some((v, ..)) = &cur {
            let now = unsafe { v.GetMasterVolumeLevelScalar().and_then(|l| Ok((l, v.GetMute()?.as_bool()))) };
            match now {
                Ok(n) => {
                    if last.is_some_and(|p| p.1 != n.1 || (p.0 - n.0).abs() > 0.004) {
                        h.set(|l| l.toast(Toast::Volume { level: n.0, muted: n.1 }));
                    }
                    last = Some(n);
                    let mut l = h.lock();
                    (l.volume, l.muted) = n;
                }
                Err(_) => cur = None,
            }
        }
        tick += 1;
        sleep(Duration::from_millis(250));
    }
}

pub fn set_volume(v: f32) {
    init_com_once();
    if let Ok((e, ..)) = endpoint() {
        unsafe {
            let _ = e.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null());
        }
    }
}

pub fn toggle_mute() {
    init_com_once();
    if let Ok((e, ..)) = endpoint() {
        unsafe {
            let m = e.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let _ = e.SetMute(!m, std::ptr::null());
        }
    }
}

/// The UI thread already runs COM its own way; asking again is harmless.
fn init_com_once() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

fn slow_loop(h: Hub) {
    let mut last_power: Option<Power> = None;
    let mut warned = false;
    let mut tick = 0u32;
    loop {
        let full = fullscreen();
        let mut wake = false;
        if tick % 4 == 0 {
            let (mic, cam) = (in_use("microphone"), in_use("webcam"));
            let p = power();
            let mut l = h.lock();
            wake |= l.mic != mic || l.cam != cam || l.power != p;
            (l.mic, l.cam, l.power) = (mic, cam, p);
            if let (Some(a), Some(b)) = (last_power, p) {
                if a.plugged != b.plugged {
                    warned = false;
                    let title = if b.plugged { "Đã cắm sạc" } else { "Đã rút sạc" };
                    l.toast(Toast::Info { title: title.into(), detail: format!("Pin {}%", b.percent) });
                } else if b.plugged {
                    warned = false;
                } else if b.percent <= 15 && !warned {
                    warned = true;
                    l.toast(Toast::Alarm { title: "Pin yếu".into(), detail: format!("Còn {}%, cắm sạc đi", b.percent) });
                }
            }
            last_power = p;
        }
        {
            let mut l = h.lock();
            wake |= l.fullscreen != full;
            l.fullscreen = full;
        }
        if wake {
            h.ctx.request_repaint();
        }
        tick += 1;
        sleep(Duration::from_millis(500));
    }
}

fn power() -> Option<Power> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    (s.BatteryLifePercent <= 100 && s.BatteryFlag & 128 == 0).then_some(Power { percent: s.BatteryLifePercent, plugged: s.ACLineStatus == 1 })
}

fn fullscreen() -> bool {
    unsafe {
        let w = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(w, Some(&mut pid));
        if w.is_invalid() || pid == GetCurrentProcessId() {
            return false;
        }
        let mut name = [0u16; 64];
        let n = GetClassNameW(w, &mut name) as usize;
        // The desktop itself covers the whole screen too.
        if ["Progman", "WorkerW", "#32769", "ForegroundStaging", "MultitaskingViewFrame", "Shell_TrayWnd", "XamlExplorerHostIslandWindow", "Windows.UI.Core.CoreWindow"].contains(&String::from_utf16_lossy(&name[..n]).as_str()) {
            return false;
        }
        let mut r = RECT::default();
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let m = MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST);
        if GetWindowRect(w, &mut r).is_err() || !GetMonitorInfoW(m, &mut mi).as_bool() {
            return false;
        }
        let s = mi.rcMonitor;
        r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom && !IsZoomed(w).as_bool()
    }
}

/// Programs using the microphone or camera, from the record behind Windows' own privacy page.
fn in_use(kind: &str) -> Vec<String> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let base = format!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\{kind}");
    let Ok(root) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(base) else { return vec![] };
    let active = |k: &RegKey| k.get_value::<u64, _>("LastUsedTimeStop").is_ok_and(|v| v == 0) && k.get_value::<u64, _>("LastUsedTimeStart").is_ok_and(|v| v != 0);
    let scan = |k: &RegKey| -> Vec<String> { k.enum_keys().flatten().filter(|n| k.open_subkey(n).is_ok_and(|s| active(&s))).collect() };
    let mut v: Vec<String> = scan(&root).into_iter().map(|n| n.split('_').next().unwrap_or("").rsplit('.').next().unwrap_or("").to_string()).collect();
    if let Ok(np) = root.open_subkey("NonPackaged") {
        v.extend(scan(&np).into_iter().map(|n| n.rsplit('#').next().unwrap_or("").trim_end_matches(".exe").to_string()));
    }
    v
}

fn brightness_loop(h: &Hub) -> Result<(), wmi::WMIError> {
    #[derive(serde::Deserialize)]
    #[serde(rename = "WmiMonitorBrightnessEvent")]
    #[serde(rename_all = "PascalCase")]
    struct Changed {
        brightness: u8,
    }
    let con = wmi::WMIConnection::with_namespace_path("root\\WMI", wmi::COMLibrary::new()?)?;
    for e in con.notification::<Changed>()? {
        let b = e?.brightness as f32 / 100.0;
        h.set(|l| l.toast(Toast::Brightness(b)));
    }
    Ok(())
}

fn hotkey_loop(h: Hub) {
    unsafe {
        let _ = RegisterHotKey(None, 1, MOD_ALT | MOD_NOREPEAT, VK_OEM_3.0 as u32); // Alt+`
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.message == WM_HOTKEY {
                h.set(|l| l.hotkey = true);
            }
        }
    }
}

// ---------- clipboard ----------

fn private_clip() -> bool {
    // Password managers mark what they copy with this format.
    unsafe {
        let f = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        IsClipboardFormatAvailable(f).is_ok()
    }
}

fn clipboard_loop(h: Hub) {
    let mut last = unsafe { GetClipboardSequenceNumber() };
    loop {
        sleep(Duration::from_millis(400));
        let n = unsafe { GetClipboardSequenceNumber() };
        if n == last || !h.lock().watch_clipboard {
            last = n;
            continue;
        }
        last = n;
        // Let the program that is copying finish first.
        sleep(Duration::from_millis(60));
        if private_clip() {
            continue;
        }
        if let Ok(t) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
            h.set(|l| l.add_clip(t));
        }
    }
}

/// Puts files on the clipboard so Ctrl+V in Explorer pastes them.
pub fn copy_files(files: &[PathBuf]) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let mut names: Vec<u16> = vec![];
    for f in files {
        names.extend(f.as_os_str().encode_wide());
        names.push(0);
    }
    names.push(0);
    let head = size_of::<DROPFILES>();
    unsafe {
        let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, head + names.len() * 2) else { return false };
        let p = GlobalLock(mem) as *mut u8;
        if p.is_null() {
            return false;
        }
        (p as *mut DROPFILES).write_unaligned(DROPFILES { pFiles: head as u32, fWide: true.into(), ..Default::default() });
        std::ptr::copy_nonoverlapping(names.as_ptr() as *const u8, p.add(head), names.len() * 2);
        let _ = GlobalUnlock(mem);
        if OpenClipboard(None).is_err() {
            let _ = GlobalFree(Some(mem));
            return false;
        }
        let _ = EmptyClipboard();
        let ok = SetClipboardData(CF_HDROP.0 as u32, Some(HANDLE(mem.0))).is_ok();
        let _ = CloseClipboard();
        if !ok {
            let _ = GlobalFree(Some(mem));
        }
        ok
    }
}

// ---------- screen text (OCR) ----------

/// Opens Windows' own snipping overlay, then reads the text in whatever was snipped. All offline.
pub fn snip_ocr(h: &Hub) {
    h.go(|h| {
        init_com();
        let before = unsafe { GetClipboardSequenceNumber() };
        if open::that_detached("ms-screenclip:").is_err() {
            return h.set(|l| l.toast(Toast::Info { title: "Không mở được công cụ chụp".into(), detail: String::new() }));
        }
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_secs(60) {
            sleep(Duration::from_millis(250));
            if unsafe { GetClipboardSequenceNumber() } == before {
                continue;
            }
            sleep(Duration::from_millis(150));
            let Ok(img) = arboard::Clipboard::new().and_then(|mut c| c.get_image()) else { continue };
            let t = match recognize(img.width, img.height, &img.bytes) {
                Ok(t) if !t.trim().is_empty() => {
                    let ok = arboard::Clipboard::new().and_then(|mut c| c.set_text(t.clone())).is_ok();
                    h.set(|l| l.add_clip(t.clone()));
                    let first = t.lines().next().unwrap_or("").chars().take(40).collect();
                    Toast::Info { title: if ok { "Đã chép chữ".into() } else { "Chữ nằm trong tab Clipboard".into() }, detail: first }
                }
                Ok(_) => Toast::Info { title: "Không thấy chữ nào".into(), detail: String::new() },
                Err(_) => Toast::Info { title: "Windows chưa có gói nhận dạng chữ".into(), detail: String::new() },
            };
            return h.set(|l| l.toast(t));
        }
    });
}

fn recognize(w: usize, h: usize, rgba: &[u8]) -> Res<String> {
    let bgra: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]).collect();
    let dw = DataWriter::new()?;
    dw.WriteBytes(&bgra)?;
    let bmp = SoftwareBitmap::CreateCopyFromBuffer(&dw.DetachBuffer()?, BitmapPixelFormat::Bgra8, w as i32, h as i32)?;
    let res = OcrEngine::TryCreateFromUserProfileLanguages()?.RecognizeAsync(&bmp)?.get()?;
    let lines: Vec<String> = res.Lines()?.into_iter().filter_map(|l| l.Text().ok()).map(|t| t.to_string()).collect();
    Ok(lines.join("\r\n"))
}

// ---------- small things ----------

/// Whole-machine load since the last call. Read straight from the kernel: the performance-counter
/// route is slow to start and breaks on machines whose counters are damaged.
pub fn cpu_load(_: &mut sysinfo::System) -> f32 {
    static LAST: std::sync::Mutex<(u64, u64)> = std::sync::Mutex::new((0, 0));
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err() {
        return 0.0;
    }
    let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    // Kernel time already includes idle time.
    let (idle, total) = (n(idle), n(kernel) + n(user));
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let (di, dt) = (idle.saturating_sub(last.0), total.saturating_sub(last.1));
    let first = last.1 == 0;
    *last = (idle, total);
    if first || dt == 0 { 0.0 } else { (100.0 * (1.0 - di as f32 / dt as f32)).clamp(0.0, 100.0) }
}

pub fn apps() -> Vec<(String, PathBuf)> {
    fn walk(d: &Path, out: &mut Vec<(String, PathBuf)>, depth: u8) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() && depth < 5 {
                walk(&p, out, depth + 1);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                let n = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
                let low = n.to_lowercase();
                if !low.contains("uninstall") && !low.contains("gỡ cài đặt") {
                    out.push((n, p));
                }
            }
        }
    }
    let mut v = vec![];
    for var in ["ProgramData", "APPDATA"] {
        if let Some(d) = std::env::var_os(var) {
            walk(&PathBuf::from(d).join("Microsoft\\Windows\\Start Menu\\Programs"), &mut v, 0);
        }
    }
    v.sort_by_key(|a| a.0.to_lowercase());
    v.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
    v
}

pub fn set_autostart(on: bool) -> bool {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let Ok((k, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run") else { return false };
    if on {
        std::env::current_exe().is_ok_and(|p| k.set_value("Vom", &format!("\"{}\"", p.display())).is_ok())
    } else {
        k.delete_value("Vom").is_ok() || k.get_raw_value("Vom").is_err()
    }
}

pub fn beep() {
    unsafe {
        let _ = MessageBeep(MB_ICONASTERISK);
    }
}

fn crypt(b: &[u8], lock: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if lock {
            CryptProtectData(&input, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        } else {
            CryptUnprotectData(&input, None::<*mut PWSTR>, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}
pub fn protect(b: &[u8]) -> Option<Vec<u8>> {
    crypt(b, true)
}
pub fn unprotect(b: &[u8]) -> Option<Vec<u8>> {
    crypt(b, false)
}
