use crate::core::clock::{Beat, Clock, Pacer, Report};
use crate::live::{decode_art, AudioCmd, Hub, Media, MediaCmd, Power, Toast};
use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use std::{path::{Path, PathBuf}, sync::mpsc, thread::sleep, time::{Duration, Instant}};
use windows::{
    core::{implement, w, GUID, PCWSTR, PWSTR},
    Foundation::TypedEventHandler,
    Media::{Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status}},
    Storage::Streams::DataReader,
    Win32::{
        Devices::FunctionDiscovery::{PKEY_Device_ContainerId, PKEY_Device_FriendlyName},
        Foundation::*,
        Graphics::{Dwm::{DwmFlush, DwmGetCompositionTimingInfo, DWM_TIMING_INFO}, Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput}, Gdi::*},
        Media::Audio::{eConsole, eRender, Endpoints::{IAudioEndpointVolume, IAudioMeterInformation, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl}, EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, DEVICE_STATE, AUDIO_VOLUME_NOTIFICATION_DATA},
        Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB},
        System::{LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32}, Com::{StructuredStorage::PROPVARIANT, *}, Variant::{VT_CLSID, VT_LPWSTR}, DataExchange::*, Diagnostics::Debug::MessageBeep, Memory::*, Ole::{CF_HDROP, CF_UNICODETEXT}, Power::{GetSystemPowerStatus, PowerSettingRegisterNotification, DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, POWERBROADCAST_SETTING, SYSTEM_POWER_STATUS}, ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX, PROCESS_MEMORY_COUNTERS_EX2}, Performance::{QueryPerformanceCounter, QueryPerformanceFrequency}, StationsAndDesktops::{CloseDesktop, OpenInputDesktop, DESKTOP_READOBJECTS}, SystemServices::{GUID_ACDC_POWER_SOURCE, GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS}, Threading::{CreateMutexW, GetCurrentProcess, GetCurrentProcessId, GetCurrentThread, ProcessPowerThrottling, SetProcessInformation, SetProcessWorkingSetSize, SetThreadPriority, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE, THREAD_PRIORITY_ABOVE_NORMAL}},
        UI::{HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI}, Input::KeyboardAndMouse::{RegisterHotKey, MOD_ALT, MOD_NOREPEAT, VK_OEM_3}, Shell::{SHQueryUserNotificationState, DROPFILES, QUNS_RUNNING_D3D_FULL_SCREEN}, WindowsAndMessaging::*},
    },
};

use std::sync::atomic::Ordering;

type Res<T> = windows::core::Result<T>;

// ---------- the notch window ----------

pub type Handle = HWND;

/// The window for a program that only takes a handle through this trait.
struct Held(HWND);

impl HasWindowHandle for Held {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let h = std::num::NonZeroIsize::new(self.0 .0 as isize).ok_or(HandleError::Unavailable)?;
        // The window lives as long as the app does.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(h))) })
    }
}

pub struct Window {
    hwnd: HWND,
    placed: Option<(usize, i32, i32, bool, Instant)>,
    shape: Vec<(i32, i32)>,
    _tray: Option<tray_icon::TrayIcon>,
    /// For measuring: leave the window uncut, and time spent on its outline and place.
    pub whole: bool,
    pub spent: Duration,
    pub pacer: Pacer,
    tick: Option<Tick>,
    /// Waits in a row that ended before a refresh could have come.
    soon: u32,
    /// The screen the notch is on, for its vertical blank.
    output: Option<(HMONITOR, IDXGIOutput)>,
}

/// `DCompositionWaitForCompositorClock`, looked up by name because Windows 10 lacks it.
type Tick = unsafe extern "system" fn(u32, *const HANDLE, u32) -> u32;

fn compositor_clock() -> Option<Tick> {
    unsafe {
        let dll = LoadLibraryExW(w!("dcomp.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        GetProcAddress(dll, windows::core::s!("DCompositionWaitForCompositorClock")).map(|f| std::mem::transmute(f))
    }
}

static NOTCH: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Counts only the part of the window that is cut out, and not when something else lies on top.
fn cursor_on(hwnd: HWND) -> bool {
    let mut p = POINT::default();
    unsafe { !hwnd.is_invalid() && GetCursorPos(&mut p).is_ok() && WindowFromPoint(p) == hwnd }
}

/// The notch is never the window in use, so Windows 11 may run it on slow cores with coarse timers.
/// Little is drawn, but it has to be on time.
fn smooth() {
    let p = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, StateMask: 0 };
    unsafe {
        let _ = SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, &p as *const _ as _, size_of_val(&p) as u32);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
}

/// Hands memory that isn't being used back to Windows. Fetching it again takes a moment, so only for
/// when nothing will be drawn for a while.
pub fn trim() {
    unsafe {
        // First what the allocator holds on to without using it.
        // HEAP_OPTIMIZE_RESOURCES_INFORMATION: its version, 1, and no flags.
        let all = [1u32, 0];
        let _ = HeapSetInformation(None, HeapOptimizeResources, Some(&all as *const _ as _), size_of_val(&all));
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// Whether the notch really is on the screen: `r`, in window points, should be mostly black with bright words.
/// Reads only the pixels the notch itself covers, and keeps nothing. Nothing when the screen can't be judged:
/// it is locked, or Windows is asking for a password.
pub fn seen(hwnd: HWND, r: egui::Rect, ppp: f32) -> Option<bool> {
    unsafe {
        let _ = CloseDesktop(OpenInputDesktop(Default::default(), false, DESKTOP_READOBJECTS).ok()?);
        let mut at = RECT::default();
        GetWindowRect(hwnd, &mut at).ok()?;
        let (w, h) = ((r.width() * ppp) as i32, (r.height() * ppp) as i32);
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = std::ptr::null_mut();
        let mut found = None;
        if let Ok(bmp) = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut px, None, 0) {
            let old = SelectObject(mem, bmp.into());
            if BitBlt(mem, 0, 0, w, h, Some(screen), at.left + (r.left() * ppp) as i32, at.top + (r.top() * ppp) as i32, SRCCOPY).is_ok() && !px.is_null() {
                let _ = GdiFlush();
                let all = std::slice::from_raw_parts(px as *const [u8; 4], (w * h) as usize);
                let dark = all.iter().filter(|p| p[..3].iter().all(|&c| c < 24)).count();
                let bright = all.iter().filter(|p| p[..3].iter().any(|&c| c > 150)).count();
                found = Some(dark * 2 > all.len() && bright * 300 > all.len());
            }
            SelectObject(mem, old);
            let _ = DeleteObject(bmp.into());
        }
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        found
    }
}

/// Megabytes in use: in RAM right now, and set aside for this program alone.
pub fn memory() -> (f64, f64) {
    let mb = |x: usize| x as f64 / 1048576.0;
    unsafe {
        // The figure Task Manager shows; Windows older than 22H2 doesn't tell it.
        let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, m.cb).as_bool() && m.PrivateWorkingSetSize > 0 {
            return (mb(m.PrivateWorkingSetSize), mb(m.PrivateUsage));
        }
        let mut m = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
        let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, m.cb);
        (mb(m.WorkingSetSize), mb(m.PrivateUsage))
    }
}

fn output_of(on: HMONITOR) -> Option<IDXGIOutput> {
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        (0..).map_while(|i| f.EnumAdapters1(i).ok()).flat_map(|a| (0..).map_while(move |i| a.EnumOutputs(i).ok())).find(|o| o.GetDesc().is_ok_and(|d| d.Monitor == on))
    }
}

impl Window {
    pub fn new(hwnd: Handle, hub: &Hub) -> Self {
        smooth();
        NOTCH.store(hwnd.0 as isize, Ordering::Relaxed);
        Self { hwnd, placed: None, shape: vec![], _tray: tray(hub), whole: false, spent: Duration::ZERO, pacer: Pacer::default(), tick: compositor_clock(), output: None, soon: 0 }
    }

    /// Centres the window on the top edge of the chosen screen, or parks it above the screen.
    pub fn place(&mut self, monitor: usize, size: egui::Vec2, hidden: bool) {
        let mons = screens();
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

    /// One refresh, waited for in the way that has proved steadiest. False when that way doesn't work here.
    fn beat(&mut self) -> bool {
        unsafe {
            match self.pacer.beat() {
                // 0 is the clock's tick when no other handles are waited on; anything else is a timeout or a failure.
                Beat::Compositor => self.tick.is_some_and(|f| f(0, std::ptr::null(), 50) == 0),
                Beat::Blank => {
                    let on = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTOPRIMARY);
                    if self.output.as_ref().is_none_or(|o| o.0 != on) {
                        self.output = output_of(on).map(|o| (on, o));
                    }
                    let ok = self.output.as_ref().is_some_and(|o| o.1.WaitForVBlank().is_ok());
                    if !ok {
                        self.output = None;
                    }
                    ok
                }
                Beat::Flush => DwmFlush().is_ok(),
            }
        }
    }

    /// Waits for the screen to be `every` refreshes further on. Gives how long ago that refresh was and
    /// the time between two, in seconds, so motion can be drawn for the exact moment.
    /// `flowing` when the last frame asked for this one right away, so its timing says something about the wait.
    pub fn next_frame(&mut self, every: u32, last: Instant, flowing: bool) -> Option<(f64, f64)> {
        let mut waited = true;
        for _ in 0..every {
            waited &= self.beat();
        }
        unsafe {
            let mut t = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
            let (mut now, mut hz) = (0i64, 0i64);
            let timed = DwmGetCompositionTimingInfo(HWND::default(), &mut t).is_ok() && QueryPerformanceFrequency(&mut hz).is_ok() && hz > 0;
            let period = Some(t.qpcRefreshPeriod as f64 / hz.max(1) as f64).filter(|p| timed && (0.002..0.05).contains(p));
            if !waited {
                self.pacer.broken();
            } else if let (true, 1, Some(p)) = (flowing, every, period) {
                self.pacer.frame(last.elapsed().as_secs_f64(), p);
            }
            // With the screen off or no compositor the wait returns at once; don't spin.
            // Once can be a late frame catching up with the next refresh; twice running is no wait at all.
            let one = period.unwrap_or(1.0 / 60.0);
            if !waited || last.elapsed().as_secs_f64() < one * (every as f64 - 0.7) {
                self.soon += 1;
                if !waited || self.soon > 1 {
                    sleep(Duration::from_secs_f64(one * every as f64).saturating_sub(last.elapsed()));
                    waited = false;
                }
            } else {
                self.soon = 0;
            }
            let period = period.filter(|_| waited)?;
            QueryPerformanceCounter(&mut now).ok()?;
            Some((crate::core::clock::since_refresh((now - t.qpcVBlank as i64) as f64 / hz as f64, period), period))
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

    /// Whether the cursor is on the notch itself, by asking rather than waiting to be told.
    pub fn touched(&self) -> bool {
        cursor_on(self.hwnd)
    }

    /// Cuts the window to the notch outline; clicks outside it reach whatever is underneath.
    /// `bay` is added to it as a piece of its own: one line round both would cross itself, which Wine at least
    /// answers by leaving the window cut as it was.
    pub fn shape(&mut self, outline: &[egui::Pos2], bay: Option<egui::Rect>, ppp: f32) {
        let began = Instant::now();
        let all = [egui::pos2(0.0, 0.0), egui::pos2(540.0, 0.0), egui::pos2(540.0, 340.0), egui::pos2(0.0, 340.0)];
        let outline = if self.whole { &all[..] } else { outline };
        let px = |p: egui::Pos2| ((p.x * ppp).round() as i32, (p.y * ppp).round() as i32);
        let bay = bay.filter(|_| !self.whole).map(|b| [px(b.min), px(b.max)]);
        let pts: Vec<(i32, i32)> = outline.iter().map(|p| px(*p)).chain(bay.into_iter().flatten()).collect();
        if pts == self.shape {
            return;
        }
        let raw: Vec<POINT> = pts[..outline.len()].iter().map(|&(x, y)| POINT { x, y }).collect();
        unsafe {
            let rgn = CreatePolygonRgn(&raw, WINDING);
            if let Some([a, b]) = bay {
                let more = CreateRectRgn(a.0, a.1, b.0, b.1);
                CombineRgn(Some(rgn), Some(rgn), Some(more), RGN_OR);
                let _ = DeleteObject(more.into());
            }
            // On success the system owns the region. No repaint is asked for: a fresh frame follows anyway.
            if !rgn.is_invalid() && SetWindowRgn(self.hwnd, Some(rgn), false) == 0 {
                let _ = DeleteObject(rgn.into());
            }
        }
        self.shape = pts;
        self.spent += began.elapsed();
    }

    /// The machine as far as drawing goes: graphics driver, screens, power.
    pub fn about(&self) -> String {
        let mut s = format!("vom {}\n", env!("CARGO_PKG_VERSION"));
        for i in 0..8 {
            let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            unsafe {
                if !EnumDisplayDevicesW(None, i, &mut d, 0).as_bool() {
                    break;
                }
                let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
                if EnumDisplaySettingsW(PCWSTR(d.DeviceName.as_ptr()), ENUM_CURRENT_SETTINGS, &mut m).as_bool() {
                    let end = d.DeviceString.iter().position(|c| *c == 0).unwrap_or(0);
                    s += &format!("screen {} {}x{} {} Hz\n", String::from_utf16_lossy(&d.DeviceString[..end]), m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency);
                }
            }
        }
        let mut p = SYSTEM_POWER_STATUS::default();
        let _ = unsafe { GetSystemPowerStatus(&mut p) };
        s + &format!("scales {:?}\nplugged {} saver {}\ncores {}\n", screens().iter().map(|x| x.1).collect::<Vec<_>>(), p.ACLineStatus, p.SystemStatusFlag, std::thread::available_parallelism().map_or(0, |n| n.get()))
    }

    pub fn drag_out(&self, file: &Path) -> bool {
        let icon = include_bytes!("../../assets/icon.png").to_vec();
        // The drag crate panics where it could return an error; a failed drag must not close the app.
        let go = || drag::start_drag(&Held(self.hwnd), drag::DragItem::Files(vec![file.to_path_buf()]), drag::Image::Raw(icon), |_, _| {}, drag::Options::default()).is_ok();
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(go)).unwrap_or(false)
    }
}

static SCREENS: std::sync::Mutex<Vec<(RECT, f32)>> = std::sync::Mutex::new(vec![]);

/// The screens as last looked at. Asking Windows takes long enough to drop a frame, so `slow_loop` does it.
fn screens() -> Vec<(RECT, f32)> {
    let mut s = SCREENS.lock().unwrap_or_else(|e| e.into_inner());
    if s.is_empty() {
        *s = monitor_list();
    }
    s.clone()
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
    screens().len()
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

/// True once this is the only Vòm. One already running, such as an older version, is asked to close.
pub fn single_instance() -> bool {
    for turn in 0..50 {
        unsafe {
            // The handle is kept open on purpose: it is what marks the app as running.
            let h = CreateMutexW(None, false, w!("Local\\VomNotchSingleInstance"));
            let Ok(h) = h else { return true };
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return true;
            }
            let _ = CloseHandle(h);
            if turn % 10 == 0 {
                if let Ok(old) = FindWindowW(w!("Window Class"), w!("Vòm")) {
                    let _ = PostMessageW(Some(old), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
        sleep(Duration::from_millis(100));
    }
    false
}

// ---------- background watchers ----------

pub fn start(hub: &Hub, rx: mpsc::Receiver<MediaCmd>, audio: mpsc::Receiver<AudioCmd>) {
    hub.go(move |h| {
        init_com();
        loop {
            let _ = media_loop(&h, &rx);
            sleep(Duration::from_secs(3));
        }
    });
    hub.go(move |h| audio_loop(h, audio));
    hub.go(slow_loop);
    hub.go(hotkey_loop);
    hub.go(|h| loop {
        let _ = super::files::watch(&h);
        sleep(Duration::from_secs(60));
    });
    watch_power(hub);
    hub.go(|h| {
        // Machines without a built-in screen have nothing to say here, so ask again only now and then.
        loop {
            let _ = brightness_loop(&h);
            sleep(Duration::from_secs(120));
        }
    });
}

fn init_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

/// How loud the default output is this instant, whatever is playing on it.
#[derive(Default)]
struct Ear(Option<(IAudioMeterInformation, Instant)>);

impl Ear {
    fn peak(&mut self) -> Option<f32> {
        // The default output can change, so it is looked up again now and then.
        if self.0.as_ref().is_none_or(|e| e.1.elapsed() > Duration::from_secs(5)) {
            let find = || unsafe {
                let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                e.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None)
            };
            self.0 = find().ok().map(|m: IAudioMeterInformation| (m, Instant::now()));
        }
        unsafe { self.0.as_ref()?.0.GetPeakValue().ok() }
    }
}

/// A look has been asked for and not yet taken: news in between needs no second one.
static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn ask(tx: &mpsc::Sender<MediaCmd>) -> Res<()> {
    if !ASKED.swap(true, Ordering::Relaxed) {
        let _ = tx.send(MediaCmd::Look);
    }
    Ok(())
}

/// Has Windows say when the player, its song or its state changes, instead of asking over and over.
struct Watch {
    session: Session,
    on: [i64; 3],
}

impl Watch {
    fn new(session: &Session, tx: &mpsc::Sender<MediaCmd>) -> Res<Self> {
        let (a, b, c) = (tx.clone(), tx.clone(), tx.clone());
        Ok(Self {
            on: [
                session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| ask(&a)))?,
                session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| ask(&b)))?,
                session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| ask(&c)))?,
            ],
            session: session.clone(),
        })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.on[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.on[1]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.on[2]);
    }
}

fn media_loop(h: &Hub, rx: &mpsc::Receiver<MediaCmd>) -> Res<()> {
    let mgr = Manager::RequestAsync()?.get()?;
    let (mut clock, start) = (Clock::default(), Instant::now());
    let (mut misses, mut ear) = (0, Ear::default());
    let tx = h.media_tx.clone();
    let swapped = mgr.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| ask(&tx))).is_ok();
    let mut watch: Option<(String, Watch)> = None;
    loop {
        let session = mgr.GetCurrentSession().ok();
        let id = session.as_ref().and_then(|s| s.SourceAppUserModelId().ok()).map(|s| s.to_string());
        if watch.as_ref().map(|w| &w.0) != id.as_ref() {
            watch = session.as_ref().zip(id).and_then(|(s, id)| Some((id, Watch::new(s, &h.media_tx).ok()?)));
        }
        // Looking is a call into another program, so it is done rarely once Windows reports changes by
        // itself. A song about to start is listened for closely.
        let told = swapped && (watch.is_some() || session.is_none());
        let every = if h.lock().counted && clock.listening() { 200 } else if told { 2000 } else { 600 };
        match rx.recv_timeout(Duration::from_millis(every)) {
            // Changes come in bursts; one look covers them all.
            Ok(MediaCmd::Look) => {
                sleep(Duration::from_millis(40));
                ASKED.store(false, Ordering::Relaxed);
            }
            Ok(cmd) => {
                if let Some(s) = &session {
                    let _ = match cmd {
                        MediaCmd::Look => Ok(false),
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
        // One failed look isn't the end of the song; starting over would lose the count and the lyrics.
        misses = if read.is_some() { 0 } else { misses + 1 };
        if (1..3).contains(&misses) && h.lock().media.is_some() {
            continue;
        }
        // With the sound off there is nothing to hear, and the song goes on all the same.
        let silent = { let l = h.lock(); l.muted || l.volume_known && l.volume < 0.01 };
        let peak = if silent || read.as_ref().is_none_or(|r| r.1.dur > 0.0) { None } else { ear.peak() };
        let (changed, visible, recut) = {
            let mut l = h.lock();
            let old = l.media.clone();
            let id = |m: &Option<Media>| m.as_ref().map(|m| (m.title.clone(), m.artist.clone()));
            let new = read.as_ref().map(|r| r.0.clone());
            let changed = id(&old) != id(&new);
            (l.counted, l.held) = (false, false);
            if let Some((m, r)) = &read {
                let told = clock.step(changed, m.playing, *r, start.elapsed().as_secs_f64());
                (l.pos, l.counted) = (if changed { told.0 } else { l.settle(told.0) }, told.1);
                if l.counted {
                    l.held = clock.waits(changed, m.playing, peak, start.elapsed().as_secs_f64());
                    if l.held {
                        l.pos = 0.0;
                    }
                }
                l.pos_at = Some(Instant::now());
            }
            if changed {
                l.art = None;
            }
            let visible = old != new;
            l.media = new;
            (changed, visible, !changed && l.other_cut())
        };
        if visible {
            h.ctx.request_repaint();
        }
        if recut {
            h.find_lyrics();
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

fn read_session(s: &Session) -> Res<(Media, Report)> {
    let p = s.TryGetMediaPropertiesAsync()?.get()?;
    let info = s.GetPlaybackInfo()?;
    let playing = info.PlaybackStatus()? == Status::Playing;
    let t = s.GetTimelineProperties()?;
    let sec = |x: windows::Foundation::TimeSpan| x.Duration as f64 / 1e7;
    let dur = sec(t.EndTime()?) - sec(t.StartTime()?);
    // Players report a position only now and then, stamped with when it was true.
    let since_1601 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) + 11_644_473_600.0;
    let age = since_1601 - t.LastUpdatedTime()?.UniversalTime as f64 / 1e7;
    let report = Report { pos: sec(t.Position()?), dur, age: (-2.0..36_000.0).contains(&age).then_some(age.max(0.0)) };
    let app = crate::live::app_name(&s.SourceAppUserModelId()?.to_string());
    Ok((Media { title: p.Title()?.to_string(), artist: p.Artist()?.to_string().trim_end_matches(" - Topic").to_string(), album: p.AlbumTitle().map(|a| a.to_string()).unwrap_or_default(), app, playing, dur, can_seek: dur > 0.0 && info.Controls().and_then(|c| c.IsPlaybackPositionEnabled()).unwrap_or(false) }, report))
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

/// Marks volume changes made from the notch, so their echo isn't mistaken for the volume keys.
const OURS: GUID = GUID::from_u128(0x7d0c1f5e_36b4_4d0a_9a51_60c1d2a4e87b);

/// Windows calls this the moment the volume changes, whoever changed it.
#[implement(IAudioEndpointVolumeCallback)]
struct Listener(Hub);

impl IAudioEndpointVolumeCallback_Impl for Listener_Impl {
    fn OnNotify(&self, n: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Res<()> {
        if let Some(n) = unsafe { n.as_ref() } {
            let (level, muted, ours) = (n.fMasterVolume, n.bMuted.as_bool(), n.guidEventContext == OURS);
            if self.0.lock().heard_volume(level, muted, ours) {
                self.0.ctx.request_repaint();
            }
        }
        Ok(())
    }
}

/// Hears at once when headphones are plugged in or a speaker connects.
#[implement(IMMNotificationClient)]
struct Plugs(mpsc::Sender<AudioCmd>);

impl IMMNotificationClient_Impl for Plugs_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Res<()> { Ok(()) }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Res<()> { Ok(()) }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Res<()> { Ok(()) }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Res<()> {
        if flow == eRender && role == eConsole {
            let _ = self.0.send(AudioCmd::Moved);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Res<()> { Ok(()) }
}

struct Output {
    id: String,
    vol: IAudioEndpointVolume,
    ear: IAudioEndpointVolumeCallback,
}

impl Drop for Output {
    fn drop(&mut self) {
        unsafe {
            let _ = self.vol.UnregisterControlChangeNotify(&self.ear);
        }
    }
}

/// The text in a property, or nothing if it holds something else.
fn text(p: &PROPVARIANT) -> String {
    unsafe {
        let v = &p.Anonymous.Anonymous;
        if v.vt == VT_LPWSTR { v.Anonymous.pwszVal.to_string().unwrap_or_default() } else { String::new() }
    }
}

/// Opens the default output if it isn't the one already open.
fn output(en: &IMMDeviceEnumerator, h: &Hub, cur: Option<&Output>) -> Res<Option<(Output, String)>> {
    unsafe {
        let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let raw = dev.GetId()?;
        let id = raw.to_string().unwrap_or_default();
        CoTaskMemFree(Some(raw.0 as _));
        if cur.is_some_and(|c| c.id == id) {
            return Ok(None);
        }
        let store = dev.OpenPropertyStore(STGM_READ)?;
        let name = text(&store.GetValue(&PKEY_Device_FriendlyName)?);
        h.lock().output_in = store.GetValue(&PKEY_Device_ContainerId).ok().and_then(|p| {
            let v = &p.Anonymous.Anonymous;
            (v.vt == VT_CLSID && !v.Anonymous.puuid.is_null()).then(|| (*v.Anonymous.puuid).to_u128())
        });
        let vol: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None)?;
        let ear: IAudioEndpointVolumeCallback = Listener(h.clone()).into();
        let _ = vol.RegisterControlChangeNotify(&ear);
        Ok(Some((Output { id, vol, ear }, name)))
    }
}

/// Owns the volume. Everything slow about it happens here, never while the notch is drawing.
fn audio_loop(h: Hub, rx: mpsc::Receiver<AudioCmd>) {
    init_com();
    let en: IMMDeviceEnumerator = loop {
        match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
            Ok(e) => break e,
            Err(_) => sleep(Duration::from_secs(5)),
        }
    };
    let mut cur: Option<Output> = None;
    let plugs: IMMNotificationClient = Plugs(h.audio_tx.clone()).into();
    let _ = unsafe { en.RegisterEndpointNotificationCallback(&plugs) };
    let (mut checked, mut sent): (Option<Instant>, Option<Instant>) = (None, None);
    let mut started = false;
    loop {
        if checked.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            match output(&en, &h, cur.as_ref()) {
                Ok(Some((new, name))) => {
                    let mut l = h.lock();
                    if std::mem::replace(&mut started, true) {
                        l.toast(Toast::Info { title: "Đang phát ra".into(), detail: name.clone() });
                    }
                    (l.output, l.volume_known) = (name, false);
                    drop(l);
                    cur = Some(new);
                    h.ctx.request_repaint();
                }
                Ok(None) => {}
                Err(_) => cur = None,
            }
            checked = Some(Instant::now());
            // Windows says so when the volume changes; this look is for the start and for drivers that don't.
            if let Some(c) = &cur {
                if let Ok((level, muted)) = unsafe { c.vol.GetMasterVolumeLevelScalar().and_then(|l| Ok((l, c.vol.GetMute()?.as_bool()))) } {
                    let ours = sent.is_some_and(|t| t.elapsed() < Duration::from_millis(600));
                    if h.lock().heard_volume(level, muted, ours) {
                        h.ctx.request_repaint();
                    }
                }
            }
        }
        let (mut level, mut flips, mut moved) = (None, 0, false);
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(first) => {
                // A drag sends more than an output can follow; only where it is now matters.
                for c in std::iter::once(first).chain(rx.try_iter()) {
                    match c {
                        AudioCmd::Volume(v) => level = Some(v),
                        AudioCmd::FlipMute => flips += 1,
                        AudioCmd::Moved => moved = true,
                    }
                }
                if moved {
                    // Bluetooth headphones switch twice in a row; name only where it ends up.
                    sleep(Duration::from_millis(120));
                    checked = None;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Err(_) => continue,
        }
        let Some(c) = &cur else { continue };
        sent = Some(Instant::now());
        unsafe {
            let muted = c.vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            if let Some(v) = level {
                let _ = c.vol.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), &OURS);
                if muted && v > 0.0 && flips == 0 {
                    let _ = c.vol.SetMute(false, &OURS);
                }
            }
            if flips % 2 == 1 {
                let _ = c.vol.SetMute(!muted, &OURS);
            }
        }
    }
}

fn slow_loop(h: Hub) {
    let mut last_power: Option<Power> = None;
    let mut warned = false;
    let mut tick = 0u32;
    let (tx, nudge) = mpsc::channel();
    let _ = CHARGER.set(tx);
    let mut was_on = false;
    let mut ears = super::headset::Watch::default();
    loop {
        let full = fullscreen();
        let now = monitor_list();
        if !now.is_empty() {
            *SCREENS.lock().unwrap_or_else(|e| e.into_inner()) = now;
        }
        // Mouse messages can go missing around a change of outline; this makes sure the notch still opens.
        let on = cursor_on(HWND(NOTCH.load(Ordering::Relaxed) as _));
        let mut wake = on != was_on;
        was_on = on;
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
        let (device, output) = { let l = h.lock(); (l.output_in, l.output.clone()) };
        if let Some(n) = ears.step(device.map(GUID::from_u128), &output) {
            use super::headset::News::*;
            let mut l = h.lock();
            let was = l.headset;
            match n {
                Level(b) => l.headset = b,
                Connected(b) => {
                    l.headset = Some(b);
                    l.toast(Toast::Info { title: format!("Pin tai nghe {b}%"), detail: output });
                }
                Low(b) => {
                    l.headset = Some(b);
                    l.toast(Toast::Alarm { title: "Pin tai nghe yếu".into(), detail: format!("Còn {b}%, sạc đi nhé") });
                }
            }
            wake |= l.headset != was;
        }
        if wake {
            h.ctx.request_repaint();
        }
        tick += 1;
        if nudge.recv_timeout(Duration::from_millis(500)).is_ok() {
            tick = 0;
        }
    }
}

/// Wakes `slow_loop` when the charger goes in or out.
static CHARGER: std::sync::OnceLock<mpsc::Sender<()>> = std::sync::OnceLock::new();

fn power() -> Option<Power> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    (s.BatteryLifePercent <= 100 && s.BatteryFlag & 128 == 0).then_some(Power { percent: s.BatteryLifePercent, plugged: s.ACLineStatus == 1 })
}

pub fn fullscreen() -> bool {
    unsafe {
        // Games that take the whole screen for themselves say so.
        if SHQueryUserNotificationState().is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN) {
            return true;
        }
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
        r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom
            // An ordinary maximized window can reach every edge too, but it keeps its title bar.
            && (!IsZoomed(w).as_bool() || GetWindowLongW(w, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0)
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

/// Power management hears of brightness sooner than the monitor's own event below, but not on every machine.
fn watch_power(hub: &Hub) {
    unsafe extern "system" fn told(hub: *const core::ffi::c_void, kind: u32, data: *const core::ffi::c_void) -> u32 {
        if kind == PBT_POWERSETTINGCHANGE && !hub.is_null() && !data.is_null() {
            let (h, s) = (&*(hub as *const Hub), &*(data as *const POWERBROADCAST_SETTING));
            if s.PowerSetting == GUID_ACDC_POWER_SOURCE {
                let _ = CHARGER.get().map(|c| c.send(()));
            }
            if s.PowerSetting == GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS && s.DataLength >= 4 {
                let b = (s.Data.as_ptr() as *const u32).read_unaligned();
                if b <= 100 && h.lock().seen_brightness(b as f32 / 100.0, true) {
                    h.ctx.request_repaint();
                }
            }
        }
        0
    }
    // Both live as long as the app.
    let hub = Box::leak(Box::new(hub.clone()));
    let to = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(told), Context: hub as *const Hub as *mut _ }));
    for what in [GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS, GUID_ACDC_POWER_SOURCE] {
        let mut handle = std::ptr::null_mut();
        unsafe {
            let _ = PowerSettingRegisterNotification(&what, DEVICE_NOTIFY_CALLBACK, HANDLE(to as *mut _ as _), &mut handle);
        }
    }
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
        if h.lock().seen_brightness(b, false) {
            h.ctx.request_repaint();
        }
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

/// Puts text on the clipboard.
pub fn copy_text(s: &str) -> bool {
    let text: Vec<u16> = s.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    unsafe {
        let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2) else { return false };
        let p = GlobalLock(mem) as *mut u16;
        if p.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(text.as_ptr(), p, text.len());
        let _ = GlobalUnlock(mem);
        // Another program may be holding the clipboard for a moment.
        let open = (0..10).any(|i| OpenClipboard(None).is_ok() || { std::thread::sleep(std::time::Duration::from_millis(5 * i)); false });
        let ok = open && {
            let _ = EmptyClipboard();
            let ok = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(mem.0))).is_ok();
            let _ = CloseClipboard();
            ok
        };
        if !ok {
            let _ = GlobalFree(Some(mem));
        }
        ok
    }
}

/// Text on the clipboard, if that is what is there.
pub fn clipboard_text() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|h| {
            let mem = HGLOBAL(h.0);
            let p = GlobalLock(mem) as *const u16;
            if p.is_null() {
                return None;
            }
            // Never past the block, and never more than a link could need.
            let max = (GlobalSize(mem) / 2).min(4096);
            let s = std::slice::from_raw_parts(p, max);
            let t = s.iter().position(|c| *c == 0).map(|n| String::from_utf16_lossy(&s[..n]));
            let _ = GlobalUnlock(mem);
            t
        });
        let _ = CloseClipboard();
        text
    }
}

// ---------- small things ----------

pub fn set_autostart(on: bool) -> bool {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let Ok((k, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run") else { return false };
    if on {
        std::env::current_exe().is_ok_and(|p| k.set_value("Vom", &format!("\"{}\"", p.display())).is_ok())
    } else {
        k.delete_value("Vom").is_ok() || k.get_raw_value("Vom").is_err()
    }
}

pub use super::files::show as show_file;

/// Whether this copy starts with Windows, for a copy that was put here by the installer. The installer
/// asks about that too, and keeps the version shown in Windows' list of apps, which updates have to follow.
pub fn installed() -> Option<bool> {
    use winreg::{enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE}, RegKey};
    let me = std::env::current_exe().ok()?;
    let me = me.to_string_lossy();
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let k = user.open_subkey_with_flags("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Vom", KEY_READ | KEY_SET_VALUE).ok()?;
    let dir: String = k.get_value("InstallLocation").ok()?;
    if !me.to_lowercase().starts_with(&dir.to_lowercase()) {
        return None;
    }
    let _ = k.set_value("DisplayVersion", &env!("CARGO_PKG_VERSION"));
    let run: String = user.open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run").and_then(|r| r.get_value("Vom")).unwrap_or_default();
    Some(run.trim_matches('"').eq_ignore_ascii_case(&me))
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
