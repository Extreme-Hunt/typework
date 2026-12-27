//! Everything that asks something of Windows: typing, the start and stop key, and the window in front.
//! Based on Clickwork.

use crate::{
    log, model,
    run::{Front, Stroke, World},
};
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering::Relaxed},
    mpsc,
};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM,
        LRESULT, RECT, WPARAM,
    },
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect},
    Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
        TOKEN_QUERY, TokenIntegrityLevel,
    },
    System::SystemInformation::{GetLocalTime, GetTickCount, GetTickCount64},
    System::Threading::{
        CreateMutexW, GetCurrentThread, OpenProcess, OpenProcessToken,
        PROCESS_QUERY_LIMITED_INFORMATION, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
    },
    UI::{
        Input::{KeyboardAndMouse::*, RAWINPUTDEVICE, RIDEV_REMOVE, RegisterRawInputDevices},
        WindowsAndMessaging::*,
    },
};
use windows::core::{HSTRING, Result, w};

// Typing

/// Returns false if Windows took nothing, as on the lock screen.
pub fn send(stroke: Stroke) -> bool {
    let inputs: Vec<INPUT> = match stroke {
        Stroke::Enter => {
            let enter = |flags| input(VK_RETURN, 0x1C, flags);
            vec![enter(KEYBD_EVENT_FLAGS(0)), enter(KEYEVENTF_KEYUP)]
        }
        // As Unicode, so that it doesn't depend on the keyboard layout. An emoji is two of these.
        Stroke::Letter(letter) => letter
            .encode_utf16(&mut [0; 2])
            .iter()
            .flat_map(|&unit| {
                [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP]
                    .map(|flags| input(VIRTUAL_KEY(0), unit, flags))
            })
            .collect(),
    };
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) != 0 }
}

fn input(key: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    let ki = KEYBDINPUT { wVk: key, wScan: scan, dwFlags: flags, ..Default::default() };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0.into()) < 0 }
}

/// Also if it was pressed and let go since the last look, because a tap on a touchpad is that short.
fn was_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0.into()) != 0 }
}

fn modifier_is_down() -> bool {
    [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(is_down)
}

// The window in front

/// Remembers the last window it looked at, because looking it up for every letter is slow.
#[derive(Default)]
pub struct Eyes {
    last: Option<(isize, Front)>,
    /// The last window in front that isn't a part of Windows.
    open: Option<HWND>,
    /// When that was minimized or closed.
    gone: Option<Instant>,
}

/// How long Windows can take to bring another window to the front.
const SWITCH: Duration = Duration::from_millis(500);

fn is_on_screen(window: HWND) -> bool {
    unsafe { IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() }
}

/// Whether someone used the mouse, the keyboard or the screen in the last second.
fn input_is_recent() -> bool {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        GetLastInputInfo(&mut last).as_bool() && GetTickCount().wrapping_sub(last.dwTime) < 1000
    }
}

impl Eyes {
    pub fn look(&mut self, target: Option<isize>) -> World {
        let window = unsafe { GetForegroundWindow() };
        let id = window.0 as isize;
        let front = match self.last {
            Some((last, front)) if last == id => front,
            _ => {
                let front = judge(window);
                self.last = Some((id, front));
                front
            }
        };
        if self.open.is_some_and(|open| !is_on_screen(open)) {
            self.open = None;
            self.gone = Some(Instant::now());
        }
        let own = process_of(window) == std::process::id();
        if (own || front != Front::Nothing) && is_on_screen(window) {
            self.open = Some(window);
        }
        World {
            front,
            target_exists: target
                .is_none_or(|target| unsafe { IsWindow(Some(HWND(target as _))).as_bool() }),
            modifier: modifier_is_down(),
            input: input_is_recent(),
            gone: self.gone.is_some_and(|gone| gone.elapsed() < SWITCH),
            // Asks for all three, because asking also forgets.
            mouse_button: [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].map(was_down).contains(&true),
        }
    }
}

/// Parts of Windows that someone clicks on the way to a window.
const SHELL: [&str; 9] = [
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Progman",
    "WorkerW",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "ForegroundStaging",
    "TopLevelWindowForOverflowXamlIsland",
    // Start and Search. Apps from the Store have another one.
    "Windows.UI.Core.CoreWindow",
];

fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

fn judge(window: HWND) -> Front {
    let process = process_of(window);
    if process == 0 || process == std::process::id() {
        return Front::Nothing;
    }
    let mut name = [0; 64];
    let length = unsafe { GetClassNameW(window, &mut name) }.max(0) as usize;
    if SHELL.contains(&String::from_utf16_lossy(&name[..length]).as_str()) {
        return Front::Nothing;
    }
    let id = window.0 as isize;
    if outranks(rights(process), rights(std::process::id()).unwrap_or(NORMAL)) {
        Front::Admin(id)
    } else {
        Front::Window(id)
    }
}

/// The rights of a program that wasn't started as administrator, and of one that was.
const NORMAL: u32 = 0x2000;
const ADMIN: u32 = 0x3000;

/// How much a program may do. Windows keeps input away from programs that may do more than the sender.
fn rights(process: u32) -> Option<u32> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let mut token = HANDLE::default();
        let opened = OpenProcessToken(handle, TOKEN_QUERY, &mut token);
        let _ = CloseHandle(handle);
        opened.ok()?;
        // Room for the label and the identifier that it points to, which is 12 bytes. In whole
        // words, because the label has to be aligned.
        let mut label = [0_u64; 8];
        let mut length = 0;
        let result = GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(label.as_mut_ptr().cast()),
            size_of_val(&label) as u32,
            &mut length,
        );
        let _ = CloseHandle(token);
        result.ok()?;
        let sid = (*label.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        let last = u32::from(*GetSidSubAuthorityCount(sid)).checked_sub(1)?;
        Some(*GetSidSubAuthority(sid, last))
    }
}

/// Whether a program may do more than we may. One that doesn't say so does, unless we are the
/// administrator: then it can be a normal program of another account.
fn outranks(theirs: Option<u32>, own: u32) -> bool {
    theirs.map_or(own < ADMIN, |theirs| theirs > own)
}

// The start and stop key

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The start and stop key.
    Pressed,
    /// The key that someone chose.
    Chosen(u16),
    /// They chose a key that is needed for typing.
    Refused,
    Canceled,
}

type OnEvent = Box<dyn Fn(Event) + Send + Sync>;

static ON_EVENT: OnceLock<OnEvent> = OnceLock::new();
static KEY: AtomicU16 = AtomicU16::new(0);
/// Until when a new key can be chosen, in milliseconds since Windows started.
static CHOOSING: AtomicU64 = AtomicU64::new(0);
static RUNNING: AtomicBool = AtomicBool::new(false);
/// The key that is down and that other programs didn't get, so they don't get its release either.
static KEPT: AtomicU16 = AtomicU16::new(0);
/// When it last went down or repeated.
static KEPT_AT: AtomicU64 = AtomicU64::new(0);

/// How long someone can take to choose a key.
const CHOICE: u64 = 10_000;
/// Longer than the longest delay before Windows repeats a held key.
const REPEAT: u64 = 1100;
/// Windows drops a hook that answered too slowly a few times, and doesn't say so. That can happen while the
/// PC is very busy. So it is renewed this often, in milliseconds. `RegisterHotKey` is no way around it,
/// because Windows keeps F12 for itself there.
const RENEW: u32 = 10_000;

fn milliseconds() -> u64 {
    unsafe { GetTickCount64() }
}

pub fn set_key(key: u16) {
    KEY.store(key, Relaxed);
}

/// The next key is reported as `Chosen`, and no other program gets it. This ends by itself after a while,
/// and when someone uses another window. The window can't see to that, because it doesn't draw while it is
/// minimized.
pub fn choose_key(on: bool) {
    CHOOSING.store(if on { milliseconds() + CHOICE } else { 0 }, Relaxed);
}

pub fn is_choosing() -> bool {
    milliseconds() < CHOOSING.load(Relaxed)
}

/// How long until `is_choosing` ends by itself.
pub fn choosing_left() -> Duration {
    Duration::from_millis(CHOOSING.load(Relaxed).saturating_sub(milliseconds()))
}

/// During a run the key also counts together with Ctrl, Alt, Shift or the Windows key, so that it
/// always stops. Otherwise a combination such as Ctrl+F12 stays available to other programs.
pub fn set_running(on: bool) {
    RUNNING.store(on, Relaxed);
}

/// Starts to listen, on a thread of its own, because Windows drops hooks that answer slowly.
/// `on_event` is called on that thread and has to return at once. Call this only once.
pub fn listen(on_event: impl Fn(Event) + Send + Sync + 'static) -> Result<()> {
    let _ = ON_EVENT.set(Box::new(on_event));
    let (sender, ready) = mpsc::channel();
    std::thread::spawn(move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let hook = || SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), None, 0);
        let mut current = match hook() {
            Ok(hook) => hook,
            Err(error) => {
                let _ = sender.send(Err(error));
                return;
            }
        };
        let _ = sender.send(Ok(()));
        SetTimer(None, 0, RENEW, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if message.message == WM_TIMER {
                match hook() {
                    Ok(new) => {
                        // Fails if Windows had dropped it.
                        let _ = UnhookWindowsHookEx(current);
                        current = new;
                    }
                    Err(error) => {
                        log::write(&format!("The start and stop key may not work: {error}"))
                    }
                }
            }
        }
    });
    ready.recv().unwrap_or_else(|_| Err(windows::Win32::Foundation::E_FAIL.into()))
}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let (keep, event) = answer(info.vkCode as u16, down, own_window_in_front());
        if let (Some(event), Some(on_event)) = (event, ON_EVENT.get()) {
            on_event(event);
        }
        if keep {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn own_window_in_front() -> bool {
    process_of(unsafe { GetForegroundWindow() }) == std::process::id()
}

/// Whether to keep a key from other programs, and what it means to us. `own` is whether our window is in
/// front.
fn answer(key: u16, down: bool, own: bool) -> (bool, Option<Event>) {
    if !down {
        return (KEPT.compare_exchange(key, 0, Relaxed, Relaxed).is_ok(), None);
    }
    // A key that is held repeats itself, which is still one press. After a while without that, its release
    // was missed, as happens on the lock screen.
    let now = milliseconds();
    if KEPT.load(Relaxed) == key && now - KEPT_AT.swap(now, Relaxed) < REPEAT {
        return (true, None);
    }
    let _ = KEPT.compare_exchange(key, 0, Relaxed, Relaxed);
    if !own {
        choose_key(false);
    }
    let modifier = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        .chain([VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU])
        .any(|modifier| modifier.0 == key);
    // Letters that we type ourselves arrive here as well.
    if modifier || key == VK_PACKET.0 {
        return (false, None);
    }
    let event = if is_choosing() {
        if model::can_start(key) {
            choose_key(false);
            Event::Chosen(key)
        } else if key == VK_ESCAPE.0 {
            choose_key(false);
            Event::Canceled
        } else {
            Event::Refused
        }
    } else if key == KEY.load(Relaxed) && (RUNNING.load(Relaxed) || !modifier_is_down()) {
        Event::Pressed
    } else {
        return (false, None);
    };
    KEPT.store(key, Relaxed);
    KEPT_AT.store(now, Relaxed);
    (true, Some(event))
}

/// The name of a key on the current keyboard layout.
pub fn key_name(key: u16) -> String {
    match key {
        0x13 => return "Pause".into(),
        0x2C => return "Print Screen".into(),
        0x70..=0x87 => return format!("F{}", key - 0x70 + 1),
        _ => {}
    }
    let scan = unsafe { MapVirtualKeyW(key.into(), MAPVK_VK_TO_VSC_EX) };
    let extended = scan & 0xE000 != 0 || key == VK_INSERT.0;
    let mut name = [0; 64];
    let code = ((scan & 0xFF) << 16 | u32::from(extended) << 24) as i32;
    match unsafe { GetKeyNameTextW(code, &mut name) } {
        length if length > 0 => String::from_utf16_lossy(&name[..length as usize]),
        _ => format!("Key {key}"),
    }
}

/// The window library asks Windows for raw input, which it doesn't need. With that, Windows skips our
/// own hook while our window is in front. Call this when the window is made.
pub fn hear_own_window() {
    const GENERIC: u16 = 1;
    let remove = |usage| RAWINPUTDEVICE {
        usUsagePage: GENERIC,
        usUsage: usage,
        dwFlags: RIDEV_REMOVE,
        hwndTarget: HWND::default(),
    };
    let (mouse, keyboard) = (remove(2), remove(6));
    let size = size_of::<RAWINPUTDEVICE>() as u32;
    // Without this the Start button still works.
    if let Err(error) = unsafe { RegisterRawInputDevices(&[mouse, keyboard], size) } {
        log::write(&format!("Keys in our own window may be missed: {error}"));
    }
}

// The program itself

/// Returns false if Typework is open already, because two would share the key and the settings. That
/// window then comes to the front.
pub fn is_first(title: &str) -> bool {
    match other_copy(title) {
        None => return true,
        Some(true) => {}
        Some(false) => {
            alert("Typework is open already, as administrator. Close that one first.");
            return false;
        }
    }
    unsafe {
        if let Ok(window) = FindWindowW(w!("Window Class"), &HSTRING::from(title)) {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(window);
        }
        false
    }
}

/// Whether another copy is open, and if so, whether we may use its mutex.
fn other_copy(title: &str) -> Option<bool> {
    let mutex = unsafe { CreateMutexW(None, false, &HSTRING::from(format!("Local\\{title}"))) };
    // Windows lets go of it when the program ends.
    match mutex {
        Err(error) if error.code() == ERROR_ACCESS_DENIED.to_hresult() => Some(false),
        Ok(_) if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS => Some(true),
        _ => None,
    }
}

/// The part of the screen that the taskbar leaves free, of the screen with most of this area. Both are
/// left, top, right and bottom, in pixels.
pub fn free_area([left, top, right, bottom]: [i32; 4]) -> Option<[i32; 4]> {
    let area = RECT { left, top, right, bottom };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let screen = unsafe { MonitorFromRect(&area, MONITOR_DEFAULTTONEAREST) };
    unsafe { GetMonitorInfoW(screen, &mut info) }.ok().ok()?;
    let free = info.rcWork;
    Some([free.left, free.top, free.right, free.bottom])
}

/// The date and time here, such as 2026-12-31 23:59:59.
pub fn local_time() -> String {
    let t = unsafe { GetLocalTime() };
    let (date, time) = ((t.wYear, t.wMonth, t.wDay), (t.wHour, t.wMinute, t.wSecond));
    format!("{}-{:02}-{:02} {:02}:{:02}:{:02}", date.0, date.1, date.2, time.0, time.1, time.2)
}

/// Shows an error without a window of our own, and waits until it is closed.
pub fn alert(text: &str) {
    let style = MB_ICONERROR | MB_SETFOREGROUND;
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Typework"), style) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Security::{
        ACL_REVISION, InitializeAcl, InitializeSecurityDescriptor, PSECURITY_DESCRIPTOR,
        SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SetSecurityDescriptorDacl,
    };

    #[test]
    fn rights_are_compared() {
        assert!(rights(std::process::id()).is_some_and(|rights| rights >= NORMAL));
        assert!(outranks(Some(ADMIN), NORMAL) && outranks(None, NORMAL));
        assert!(!outranks(Some(NORMAL), NORMAL) && !outranks(Some(NORMAL), ADMIN));
        assert!(!outranks(None, ADMIN));
    }

    #[test]
    fn keys_have_names() {
        assert_eq!(key_name(0x7B), "F12");
        assert_eq!(key_name(0x87), "F24");
        for key in (0..=0xFF).filter(|&key| model::can_start(key)) {
            assert!(!key_name(key).is_empty(), "{key:#x}");
        }
    }

    /// One test, because the keys are shared by the whole program.
    #[test]
    fn keys_are_kept_or_passed_on() {
        const F8: u16 = 0x77;
        const F9: u16 = 0x78;
        const A: u16 = 0x41;
        set_key(F8);
        set_running(true); // so that a key that someone holds now doesn't matter
        assert_eq!(answer(A, true, true), (false, None));
        assert_eq!(answer(A, false, true), (false, None));
        assert_eq!(answer(F8, true, true), (true, Some(Event::Pressed)));
        assert_eq!(answer(F8, true, true), (true, None), "it repeats");
        assert_eq!(answer(F8, false, true), (true, None));
        assert_eq!(answer(F8, true, true), (true, Some(Event::Pressed)));
        assert_eq!(answer(F8, false, true), (true, None));

        choose_key(true);
        assert_eq!(answer(VK_LSHIFT.0, true, true), (false, None));
        assert_eq!(answer(A, true, true), (true, Some(Event::Refused)));
        assert_eq!(answer(A, false, true), (true, None));
        assert_eq!(answer(F9, true, true), (true, Some(Event::Chosen(F9))));
        assert_eq!(answer(F9, false, true), (true, None));
        assert_eq!(answer(F9, true, true), (false, None), "it is not set yet");
        choose_key(true);
        assert_eq!(answer(VK_ESCAPE.0, true, true), (true, Some(Event::Canceled)));
        assert_eq!(answer(VK_ESCAPE.0, false, true), (true, None));
        assert_eq!(answer(VK_ESCAPE.0, true, true), (false, None));

        // Another window is in front, so the keys are for that one.
        choose_key(true);
        assert_eq!(answer(A, true, false), (false, None));
        assert!(!is_choosing());
        CHOOSING.store(milliseconds() - 1, Relaxed);
        assert_eq!(answer(A, true, true), (false, None), "it took too long");

        // The release was missed, and then the key is pressed again.
        assert_eq!(answer(F8, true, true), (true, Some(Event::Pressed)));
        KEPT_AT.store(milliseconds() - REPEAT, Relaxed);
        assert_eq!(answer(F8, true, true), (true, Some(Event::Pressed)));
        assert_eq!(answer(F8, false, true), (true, None));

        // The same, but now it is for another program, which also needs the release.
        assert_eq!(answer(F8, true, true), (true, Some(Event::Pressed)));
        KEPT_AT.store(milliseconds() - REPEAT, Relaxed);
        set_key(F9);
        assert_eq!(answer(F8, true, true), (false, None));
        assert_eq!(answer(F8, false, true), (false, None));
        set_running(false);
    }

    #[test]
    fn a_copy_with_other_rights_is_noticed() {
        assert_eq!(other_copy("Typework unit test 1"), None);
        assert_eq!(other_copy("Typework unit test 1"), Some(true));
        // A mutex that nobody may open, such as that of a copy that runs as administrator.
        let name = HSTRING::from("Local\\Typework unit test 2");
        let mut list = [0_u32; 2];
        let mut rights = SECURITY_DESCRIPTOR::default();
        let own = PSECURITY_DESCRIPTOR((&raw mut rights).cast());
        unsafe {
            InitializeAcl(list.as_mut_ptr().cast(), 8, ACL_REVISION).unwrap();
            InitializeSecurityDescriptor(own, 1).unwrap();
            SetSecurityDescriptorDacl(own, true, Some(list.as_ptr().cast()), false).unwrap();
            let attributes = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: own.0,
                ..Default::default()
            };
            CreateMutexW(Some(&attributes), false, &name).unwrap();
        }
        assert_eq!(other_copy("Typework unit test 2"), Some(false));
    }
}
