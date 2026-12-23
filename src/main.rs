#![windows_subsystem = "windows"]

//! RTSS Profile Adder: egui port of `rtss_adder.py`. The exe embeds a
//! `requireAdministrator` manifest (see `build.rs`); `--selftest --check`
//! stays headless and writes only to %TEMP%.

use eframe::egui;
use rtss_profile_adder::build_cfg_text_with_time;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Shell::IsUserAnAdmin;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    MessageBoxW, MB_ICONERROR, MB_OK,
};

const RTSS_PROFILES: &str = r"C:\Program Files (x86)\RivaTuner Statistics Server\Profiles";
const RTSS_EXE: &str = r"C:\Program Files (x86)\RivaTuner Statistics Server\RTSS.exe";
const PROGRAM_NAME: &str = "RTSS Profile Adder";
const ACCENT: egui::Color32 = egui::Color32::from_rgb(99, 102, 241);
const LEVELS: [&str; 4] = ["None", "Low", "Medium", "High"];

enum Dialog {
    Message(String),
    Overwrite { path: PathBuf, text: String },
    Restart(PathBuf),
}

struct App {
    windows: Vec<(String, String)>,
    selected: Option<usize>,
    search: String,
    fps: String,
    hook: bool,
    osd: bool,
    detection: &'static str,
    status: String,
    grab_at: Option<Instant>,
    dialog: Option<Dialog>,
    dark: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        load_fonts(&cc.egui_ctx);
        let dark = cc.storage.and_then(|s| s.get_string("theme")).as_deref() != Some("light");
        apply_theme(&cc.egui_ctx, dark);
        let mut app = Self {
            windows: Vec::new(),
            selected: None,
            search: String::new(),
            fps: String::new(),
            hook: true,
            osd: false,
            detection: LEVELS[0],
            status: String::new(),
            grab_at: None,
            dialog: None,
            dark,
        };
        app.refresh();
        app
    }

    fn refresh(&mut self) {
        self.windows = list_open_windows();
        self.selected = None;
        self.status = format!("{} window(s) found", self.windows.len());
    }

    fn tick_grab(&mut self, ctx: &egui::Context) {
        let Some(at) = self.grab_at else { return };
        if Instant::now() < at {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        self.grab_at = None;
        let hwnd = unsafe { GetForegroundWindow() };
        let mut buf = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), 256) };
        let title = String::from_utf16_lossy(&buf[..len as usize]);
        let exe = exe_name_for_window(hwnd);
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        let Some(exe) = exe else {
            self.dialog = Some(Dialog::Message("Could not read the active window.".into()));
            return;
        };
        self.search.clear();
        self.refresh();
        self.selected = self.windows.iter().position(|(t, e)| *t == title && *e == exe);
        self.status = match self.selected {
            Some(_) => format!("Grabbed {exe}"),
            None => format!("'{title}' ({exe}) is not in the list"),
        };
    }

    fn add(&mut self) {
        let Some((_, exe)) = self.selected.and_then(|i| self.windows.get(i)) else {
            self.dialog = Some(Dialog::Message("Select a program from the list first.".into()));
            return;
        };
        let fps = self.fps.trim();
        let limit = match if fps.is_empty() { Ok(0) } else { fps.parse::<i64>() } {
            Ok(v) if v >= 0 => v,
            _ => {
                self.dialog = Some(Dialog::Message(
                    "FPS limit must be a whole number (or blank).".into(),
                ));
                return;
            }
        };
        let base = if exe.to_lowercase().ends_with(".exe") {
            exe.clone()
        } else {
            format!("{exe}.exe")
        };
        let path = PathBuf::from(RTSS_PROFILES).join(format!("{base}.cfg"));
        let text = build_cfg_text_with_time(
            exe,
            limit,
            self.hook,
            self.detection,
            self.osd,
            &current_timestamp(),
        );
        if path.exists() {
            self.dialog = Some(Dialog::Overwrite { path, text });
        } else {
            self.write(path, text);
        }
    }

    fn write(&mut self, path: PathBuf, text: String) {
        let _ = std::fs::create_dir_all(RTSS_PROFILES);
        match std::fs::write(&path, text) {
            Ok(()) => {
                self.status = "Profile added. Restart RTSS and the game to apply.".into();
                self.dialog = Some(Dialog::Restart(path));
            }
            Err(err) => {
                self.dialog = Some(Dialog::Message(format!(
                    "Failed to write {}:\n{err}",
                    path.display()
                )));
            }
        }
    }

    fn restart(&mut self) {
        match restart_rtss() {
            Some(err) => self.dialog = Some(Dialog::Message(err)),
            None => self.status = "RTSS restarted, profiles reloaded".into(),
        }
    }

    fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog.take() else { return };
        let (message, yes) = match &dialog {
            Dialog::Message(m) => (m.clone(), None),
            Dialog::Overwrite { path, .. } => (
                format!("{} already exists.\n\nOverwrite it?", path.display()),
                Some("Overwrite"),
            ),
            Dialog::Restart(path) => (
                format!(
                    "Profile written:\n{}\n\nRestart RTSS now? The game must also be restarted.",
                    path.display()
                ),
                Some("Restart RTSS"),
            ),
        };
        // None = still open, Some(true) = confirmed, Some(false) = dismissed
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::new("dialog")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(message);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if let Some(yes) = yes {
                    if ui.add(primary(yes)).clicked() {
                        answer = Some(true);
                    }
                }
                if ui.button(if yes.is_some() { "Cancel" } else { "OK" }).clicked() {
                    answer = Some(false);
                }
            });
        });
        if modal.should_close() {
            answer = Some(false);
        }
        match (answer, dialog) {
            (None, dialog) => self.dialog = Some(dialog),
            (Some(true), Dialog::Overwrite { path, text }) => self.write(path, text),
            (Some(true), Dialog::Restart(_)) => self.restart(),
            _ => {}
        }
    }
}

impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let theme = if self.dark { "dark" } else { "light" };
        storage.set_string("theme", theme.to_string());
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick_grab(ctx);

        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.heading(PROGRAM_NAME);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.dark { "Light mode" } else { "Dark mode" };
                    if ui.button(label).clicked() {
                        self.dark = !self.dark;
                        apply_theme(ctx, self.dark);
                    }
                });
            });
            ui.add_space(8.0);
        });

        egui::TopBottomPanel::bottom("settings").show(ctx, |ui| {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label("FPS limit");
                ui.add(
                    egui::TextEdit::singleline(&mut self.fps)
                        .hint_text("uncapped")
                        .desired_width(80.0),
                );
                ui.add_space(16.0);
                ui.label("Detection level");
                egui::ComboBox::from_id_salt("detection")
                    .selected_text(self.detection)
                    .show_ui(ui, |ui| {
                        for level in LEVELS {
                            ui.selectable_value(&mut self.detection, level, level);
                        }
                    });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.hook, "Enable hooking");
                ui.add_space(16.0);
                ui.checkbox(&mut self.osd, "On-screen display (OSD)");
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(primary("Add to RTSS")).clicked() {
                    self.add();
                }
                if ui.button("Restart RTSS").clicked() {
                    self.restart();
                }
                ui.weak(&self.status);
            });
            ui.add_space(10.0);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Search windows")
                        .desired_width(300.0),
                );
                if ui.button("Refresh").clicked() {
                    self.refresh();
                }
                let grab = match self.grab_at {
                    Some(at) => format!(
                        "Grabbing in {}...",
                        at.saturating_duration_since(Instant::now()).as_secs() + 1
                    ),
                    None => "Grab active window (3s)".to_string(),
                };
                if ui
                    .add_enabled(self.grab_at.is_none(), egui::Button::new(grab))
                    .clicked()
                {
                    self.grab_at = Some(Instant::now() + Duration::from_secs(3));
                    self.status = "Click into the game or app now".into();
                }
            });
            ui.add_space(8.0);
            let query = self.search.to_lowercase();
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    for (i, (title, exe)) in self.windows.iter().enumerate() {
                        if !title.to_lowercase().contains(&query)
                            && !exe.to_lowercase().contains(&query)
                        {
                            continue;
                        }
                        let row = format!("{exe}   |   {title}");
                        let button = egui::Button::new(row)
                            .selected(self.selected == Some(i))
                            .frame(self.selected == Some(i))
                            .truncate()
                            .min_size(egui::vec2(ui.available_width(), 28.0));
                        if ui.add(button).clicked() {
                            self.selected = Some(i);
                        }
                    }
                });
        });

        self.show_dialog(ctx);
    }
}

fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(text).color(egui::Color32::WHITE).strong()).fill(ACCENT)
}

fn apply_theme(ctx: &egui::Context, dark: bool) {
    ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.all_styles_mut(|style| {
        style.spacing.button_padding = egui::vec2(14.0, 6.0);
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.visuals.selection.bg_fill = ACCENT;
        style.visuals.selection.stroke.color = egui::Color32::WHITE;
        for w in [
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
        ] {
            w.corner_radius = egui::CornerRadius::same(8);
        }
    });
}

/// Segoe UI, with CJK fallbacks so non-Latin window titles render.
fn load_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut fallback = 1;
    for (file, primary) in [("segoeui.ttf", true), ("msyh.ttc", false), ("msgothic.ttc", false)] {
        let Ok(bytes) = std::fs::read(format!(r"C:\Windows\Fonts\{file}")) else {
            continue;
        };
        fonts
            .font_data
            .insert(file.to_string(), egui::FontData::from_owned(bytes).into());
        let family = fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default();
        if primary {
            family.insert(0, file.to_string());
        } else {
            family.insert(fallback.min(family.len()), file.to_string());
            fallback += 1;
        }
    }
    ctx.set_fonts(fonts);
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

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([760.0, 560.0])
            .with_min_inner_size([620.0, 420.0]),
        ..Default::default()
    };
    if let Err(err) = eframe::run_native(
        PROGRAM_NAME,
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    ) {
        show_error_none(&format!("Failed to start: {err}"));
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
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), 256) };
        if len == 0 {
            return 1;
        }
        let title = String::from_utf16_lossy(&buf[..len as usize]);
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
