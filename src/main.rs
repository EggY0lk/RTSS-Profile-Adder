#![windows_subsystem = "windows"]

//! RTSS Profile Adder — native Windows GUI port of `rtss_adder.py`.
//!
//! Builds per-app RTSS profiles (`.cfg`) and writes them to the RTSS Profiles
//! folder. The exe embeds a `requireAdministrator` manifest (see `build.rs`),
//! so it always runs elevated; `--selftest --check` stays headless and writes
//! only to %TEMP%.

use native_windows_gui as nwg;
use rtss_profile_adder::build_cfg_text_with_time;
use std::cell::RefCell;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::rc::Rc;
use std::path::PathBuf;
use std::process::Command;

use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, OpenProcess,
};
use windows_sys::Win32::UI::Shell::IsUserAnAdmin;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowTextW, IsWindowVisible, GetWindowThreadProcessId,
    MB_ICONERROR, MB_OK, MessageBoxW,
};

const RTSS_PROFILES: &str = r"C:\Program Files (x86)\RivaTuner Statistics Server\Profiles";
const RTSS_EXE: &str = r"C:\Program Files (x86)\RivaTuner Statistics Server\RTSS.exe";
const PROGRAM_NAME: &str = "RTSS Profile Adder";

struct AppData {
    window: nwg::Window,
    list: nwg::ListView,
    refresh: nwg::Button,
    grab: nwg::Button,
    restart: nwg::Button,
    status: nwg::Label,
    fps: nwg::TextInput,
    hook: nwg::CheckBox,
    detect: nwg::ComboBox<&'static str>,
    osd: nwg::CheckBox,
    add: nwg::Button,
    labels: Vec<nwg::Label>,
    grab_timer: nwg::AnimationTimer,
    grab_left: i32,
    handler: Option<nwg::EventHandler>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let selftest = args.iter().any(|a| a == "--selftest");
    let check = args.iter().any(|a| a == "--check");

    if selftest {
        // Headless verification mode: no UI, writes to a scratch folder under %TEMP%.
        let temp = std::env::var("TEMP").unwrap_or_else(|_| r"C:\Windows\Temp".to_string());
        let profiles = PathBuf::from(temp).join("rtss_adder_selftest");
        let _ = std::fs::create_dir_all(&profiles);
        if check {
            selftest_check(&profiles);
        }
        return;
    }

    // The requireAdministrator manifest elevates on launch. Keep a runtime
    // guard for parity with the Python original.
    if !is_admin() {
        show_error_none("Administrator rights are required. Restart the tool as Administrator.");
        return;
    }

    let data = Rc::new(RefCell::new(AppData {
        window: Default::default(),
        list: Default::default(),
        refresh: Default::default(),
        grab: Default::default(),
        restart: Default::default(),
        status: Default::default(),
        fps: Default::default(),
        hook: Default::default(),
        detect: Default::default(),
        osd: Default::default(),
        add: Default::default(),
        labels: Vec::new(),
        grab_timer: Default::default(),
        grab_left: 0,
        handler: None,
    }));

    nwg::init().expect("failed to init GUI");
    let mut font = nwg::Font::default();
    nwg::Font::builder()
        .family("Segoe UI")
        .size(17)
        .build(&mut font)
        .expect("failed to load font");
    nwg::Font::set_global_default(Some(font));
    build_ui(&mut data.borrow_mut()).expect("failed to build UI");

    let weak = Rc::downgrade(&data);
    let handle_events = move |evt: nwg::Event, _evt_data: nwg::EventData, handle: nwg::ControlHandle| {
        let Some(ui) = weak.upgrade() else { return };
        // Dialogs pump events while a handler still holds the borrow; skip those.
        let Ok(mut d) = ui.try_borrow_mut() else { return };

        match evt {
            nwg::Event::OnButtonClick => {
                if handle == d.refresh.handle {
                    refresh_list(&mut d);
                } else if handle == d.grab.handle {
                    start_grab(&mut d);
                } else if handle == d.restart.handle {
                    do_restart_rtss(&mut d);
                } else if handle == d.add.handle {
                    add_to_rtss(&mut d);
                }
            }
            nwg::Event::OnTimerTick => {
                if handle == d.grab_timer.handle {
                    tick_grab(&mut d);
                }
            }
            nwg::Event::OnWindowClose => {
                if handle == d.window.handle {
                    nwg::stop_thread_dispatch();
                }
            }
            _ => {}
        }
    };

    // Drop the shared borrow before borrow_mut, or it panics at startup.
    let window = data.borrow().window.handle;
    let handler = nwg::full_bind_event_handler(&window, handle_events);
    data.borrow_mut().handler = Some(handler);

    nwg::dispatch_thread_events();
}

fn build_ui(d: &mut AppData) -> Result<(), nwg::NwgError> {
    let mut w = nwg::Window::default();
    nwg::Window::builder()
        .flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::VISIBLE)
        .size((740, 495))
        .position((100, 100))
        .title(PROGRAM_NAME)
        .build(&mut w)?;
    d.window = w;

    let mut y = 10;
    let mut b = nwg::Button::default();
    nwg::Button::builder()
        .text("Refresh list")
        .size((100, 30))
        .position((10, y))
        .parent(&d.window)
        .build(&mut b)?;
    d.refresh = b;

    let mut b = nwg::Button::default();
    nwg::Button::builder()
        .text("Grab Active Window (3s delay)")
        .size((210, 30))
        .position((115, y))
        .parent(&d.window)
        .build(&mut b)?;
    d.grab = b;

    let mut b = nwg::Button::default();
    nwg::Button::builder()
        .text("Restart RTSS")
        .size((100, 30))
        .position((330, y))
        .parent(&d.window)
        .build(&mut b)?;
    d.restart = b;

    let mut s = nwg::Label::default();
    nwg::Label::builder()
        .text("Ready")
        .size((290, 22))
        .position((440, y + 6))
        .parent(&d.window)
        .build(&mut s)?;
    d.status = s;

    y += 42;
    let mut lv = nwg::ListView::default();
    nwg::ListView::builder()
        .size((720, 250))
        .position((10, y))
        .parent(&d.window)
        .list_style(nwg::ListViewStyle::Detailed)
        .build(&mut lv)?;
    lv.insert_column(
        nwg::InsertListViewColumn {
            index: Some(0),
            fmt: None,
            width: Some(460),
            text: Some("Window title".to_string()),
        },
    );
    lv.insert_column(
        nwg::InsertListViewColumn {
            index: Some(1),
            fmt: None,
            width: Some(240),
            text: Some("Executable".to_string()),
        },
    );
    lv.set_headers_enabled(true);
    d.list = lv;

    y += 262;
    let mut ti = nwg::TextInput::default();
    nwg::TextInput::builder()
        .text("")
        .size((100, 24))
        .position((145, y))
        .parent(&d.window)
        .build(&mut ti)?;
    d.fps = ti;

    let mut cb = nwg::CheckBox::default();
    nwg::CheckBox::builder()
        .text("Enable Hooking")
        .size((140, 24))
        .check_state(nwg::CheckBoxState::Checked)
        .position((10, y + 34))
        .parent(&d.window)
        .build(&mut cb)?;
    d.hook = cb;

    let mut co = nwg::ComboBox::default();
    nwg::ComboBox::builder()
        .collection(vec!["None", "Low", "Medium", "High"])
        .selected_index(Some(0))
        .size((110, 24))
        .position((360, y + 34))
        .parent(&d.window)
        .build(&mut co)?;
    d.detect = co;

    let mut cb2 = nwg::CheckBox::default();
    nwg::CheckBox::builder()
        .text("On-Screen Display (OSD)")
        .size((220, 24))
        .position((10, y + 68))
        .parent(&d.window)
        .build(&mut cb2)?;
    d.osd = cb2;

    let mut b2 = nwg::Button::default();
    nwg::Button::builder()
        .text("Add to RTSS")
        .size((150, 32))
        .position((10, y + 102))
        .parent(&d.window)
        .build(&mut b2)?;
    d.add = b2;

    // Labels are destroyed when dropped, so they live in AppData.
    for (text, x, dy, width) in [
        ("FPS limit (optional):", 10, 3, 130),
        ("Leave blank for uncapped (0). Whole number only.", 255, 3, 470),
        ("Detection level:", 255, 37, 100),
        (r"Writes <app>.exe.cfg to C:\Program Files (x86)\RivaTuner Statistics Server\Profiles\", 10, 144, 720),
    ] {
        let mut label = nwg::Label::default();
        nwg::Label::builder()
            .text(text)
            .position((x, y + dy))
            .size((width, 22))
            .parent(&d.window)
            .build(&mut label)?;
        d.labels.push(label);
    }

    refresh_list(d);
    d.status.set_text(&format!("{} window(s) found", count_items(&d.list)));

    Ok(())
}

fn count_items(list: &nwg::ListView) -> usize {
    let mut n = 0;
    while list.item(n, 0, 1).is_some() {
        n += 1;
    }
    n
}

fn refresh_list(d: &mut AppData) {
    while d.list.remove_item(0) {}
    let wins = list_open_windows();
    for (title, exe) in &wins {
        d.list.insert_items_row(None, &[title.as_str(), exe.as_str()]);
    }
    d.status.set_text(&format!("{} window(s) found", wins.len()));
}

fn start_grab(d: &mut AppData) {
    d.grab_left = 3;
    d.grab.set_enabled(false);
    d.status.set_text("Click into the game/app now...");
    d.grab_timer.start();
}

fn tick_grab(d: &mut AppData) {
    if d.grab_left > 0 {
        d.grab.set_text(&format!("Grabbing in {}...", d.grab_left));
        d.grab_left -= 1;
    } else {
        d.grab_timer.stop();
        d.grab.set_text("Grab Active Window (3s delay)");
        d.grab.set_enabled(true);
        do_grab(d);
    }
}

fn do_grab(d: &mut AppData) {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        show_warning(&d.window, "No active window detected.");
        return;
    }
    let mut buf = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), 256) };
    let title = String::from_utf16_lossy(&buf[..len as usize]);
    let Some(exe) = exe_name_for_window(hwnd) else {
        show_warning(
            &d.window,
            &format!("Active window found ('{title}') but its executable could not be read."),
        );
        return;
    };
    let mut found = None;
    for i in 0.. {
        let (Some(c0), Some(c1)) = (d.list.item(i, 0, 256), d.list.item(i, 1, 256)) else {
            break;
        };
        if c0.text == title && c1.text == exe {
            found = Some(i);
            break;
        }
    }
    match found {
        Some(i) => {
            d.list.select_item(i, true);
            d.status.set_text(&format!("Grabbed: {title}  ({exe})"));
        }
        None => {
            show_warning(
                &d.window,
                &format!(
                    "Active window '{title}' ({exe}) is not in the current window list. \
                     Refresh the list and try again, or select it manually."
                ),
            );
        }
    }
}

fn do_restart_rtss(d: &mut AppData) {
    d.restart.set_enabled(false);
    d.status.set_text("Restarting RTSS...");
    if let Some(err) = restart_rtss() {
        d.restart.set_enabled(true);
        d.status.set_text("Ready");
        show_error(&d.window, &err);
    } else {
        d.status.set_text("RTSS restarted — profiles reloaded");
    }
}

fn add_to_rtss(d: &mut AppData) {
    let Some(i) = d.list.selected_item() else {
        show_warning(&d.window, "Select a program from the list first.");
        return;
    };
    let Some(exe_item) = d.list.item(i, 1, 256) else { return };
    let exe = exe_item.text;

    let fps_text = d.fps.text().trim().to_string();
    let fps_limit: i64 = if fps_text.is_empty() {
        0
    } else {
        match fps_text.parse() {
            Ok(v) if v >= 0 => v,
            _ => {
                show_error(&d.window, "FPS limit must be a whole number (or blank).");
                return;
            }
        }
    };

    if !is_admin() {
        show_error(
            &d.window,
            "Administrator rights are required to write to the RTSS Profiles folder. \
             Restart the tool as Administrator.",
        );
        return;
    }

    let _ = std::fs::create_dir_all(RTSS_PROFILES);
    let base = if exe.to_lowercase().ends_with(".exe") {
        exe.clone()
    } else {
        format!("{exe}.exe")
    };
    let cfg_name = format!("{base}.cfg");
    let cfg_path = PathBuf::from(RTSS_PROFILES).join(&cfg_name);

    if cfg_path.exists() {
        let yes = ask_yes_no(
            &d.window,
            &format!("{cfg_name} already exists in the RTSS Profiles folder.\n\nOverwrite it?"),
        );
        if !yes {
            return;
        }
    }

    let detection = d.detect.selection_string().unwrap_or_else(|| "None".to_string());
    let osd_enabled = matches!(d.osd.check_state(), nwg::CheckBoxState::Checked);
    let hook_enabled = matches!(d.hook.check_state(), nwg::CheckBoxState::Checked);

    let now = current_timestamp();
    let text = build_cfg_text_with_time(&exe, fps_limit, hook_enabled, &detection, osd_enabled, &now);

    match std::fs::write(&cfg_path, text) {
        Ok(_) => {
            d.status.set_text(&format!("Added {cfg_name} to RTSS Profiles"));
            show_info(
                &d.window,
                &format!(
                    "Profile written:\n{}\n\n\
                     IMPORTANT: The program/game you added MUST be restarted after RTSS reloads \
                     for the FPS limit and hooking settings to take effect.\n\n\
                     RTSS caches profiles in memory and must be restarted for changes to take effect.",
                    cfg_path.display()
                ),
            );
            if ask_yes_no(&d.window, "Restart RTSS now?") {
                do_restart_rtss(d);
            } else {
                d.status.set_text(&format!("Added {cfg_name} — restart RTSS and the game to apply"));
            }
        }
        Err(err) => {
            show_error(&d.window, &format!("Failed to write {cfg_name}:\n{err}"));
        }
    }
}

// ---------------------------------------------------------------------------
// Win32 helpers (mirror of the Python ctypes layer)
// ---------------------------------------------------------------------------

fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

fn exe_name_for_window(hwnd: *mut std::ffi::c_void) -> Option<String> {
    let mut pid: u32 = 0;
    if unsafe { GetWindowThreadProcessId(hwnd, &mut pid) } == 0 || pid == 0 {
        return None;
    }
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return None;
    }
    let result = unsafe {
        let mut size: u32 = 512;
        let mut buf = [0u16; 512];
        if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size) != 0 {
            Some(String::from_utf16_lossy(&buf[..size as usize]))
        } else {
            None
        }
    };
    unsafe { CloseHandle(h) };
    result.and_then(|full| PathBuf::from(full).file_name()?.to_str().map(|s| s.to_string()))
}

fn list_open_windows() -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let mut cb = EnumCb { found: &mut found };
    unsafe extern "system" fn callback(hwnd: *mut std::ffi::c_void, lparam: isize) -> i32 {
        let cb = &mut *(lparam as *mut EnumCb);
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }
        let mut buf = [0u16; 256];
        if unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), 256) } == 0 {
            return 1;
        }
        let title = String::from_utf16_lossy(&buf[..]);
        let Some(exe) = exe_name_for_window(hwnd) else { return 1 };
        cb.found.push((title, exe));
        1
    }
    unsafe {
        EnumWindows(Some(callback), &mut cb as *mut EnumCb as isize);
    }
    found
}

struct EnumCb<'a> {
    found: &'a mut Vec<(String, String)>,
}

fn restart_rtss() -> Option<String> {
    let _ = Command::new("taskkill")
        .args(["/F", "/IM", "RTSS.exe"])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output();
    match Command::new(RTSS_EXE)
        .creation_flags(0x0000_0008 | 0x0000_0200) // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        .spawn()
    {
        Ok(_) => None,
        Err(err) => Some(format!("Failed to relaunch RTSS: {err}")),
    }
}

fn current_timestamp() -> String {
    let mut st: windows_sys::Win32::Foundation::SYSTEMTIME =
        unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut st) };
    format!(
        "{:02}-{:02}-{}, {:02}:{:02}:{:02}",
        st.wDay, st.wMonth, st.wYear, st.wHour, st.wMinute, st.wSecond
    )
}

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn show_warning(parent: &nwg::Window, text: &str) {
    let _ = nwg::modal_message(
        parent,
        &nwg::MessageParams {
            title: PROGRAM_NAME,
            content: text,
            buttons: nwg::MessageButtons::Ok,
            icons: nwg::MessageIcons::Warning,
        },
    );
}

fn show_error(parent: &nwg::Window, text: &str) {
    let _ = nwg::modal_message(
        parent,
        &nwg::MessageParams {
            title: PROGRAM_NAME,
            content: text,
            buttons: nwg::MessageButtons::Ok,
            icons: nwg::MessageIcons::Error,
        },
    );
}

fn show_info(parent: &nwg::Window, text: &str) {
    let _ = nwg::modal_message(
        parent,
        &nwg::MessageParams {
            title: PROGRAM_NAME,
            content: text,
            buttons: nwg::MessageButtons::Ok,
            icons: nwg::MessageIcons::Info,
        },
    );
}

fn ask_yes_no(parent: &nwg::Window, text: &str) -> bool {
    let r = nwg::modal_message(
        parent,
        &nwg::MessageParams {
            title: PROGRAM_NAME,
            content: text,
            buttons: nwg::MessageButtons::YesNo,
            icons: nwg::MessageIcons::Warning,
        },
    );
    r == nwg::MessageChoice::Yes
}

fn show_error_none(text: &str) {
    // No parent window yet; show a message box owned by the desktop.
    let _ = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide(PROGRAM_NAME).as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}

fn selftest_check(profiles: &std::path::Path) {
    let wins = list_open_windows();
    println!("{} open window(s) found:", wins.len());
    for (title, exe) in wins.iter().take(12) {
        println!("  {:?}  ->  {}", title, exe);
    }
    if let Some((_title, exe)) = wins.first() {
        let base = if exe.to_lowercase().ends_with(".exe") {
            exe.clone()
        } else {
            format!("{exe}.exe")
        };
        let path = profiles.join(format!("{base}.cfg"));
        let text = build_cfg_text_with_time(exe, 60, true, "None", false, &current_timestamp());
        match std::fs::write(&path, text) {
            Err(err) => eprintln!("Failed to write test profile: {err}"),
            Ok(()) => println!("Wrote test profile: {}", path.display()),
        }
    }
}
