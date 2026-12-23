//! RTSS profile `.cfg` text builder.
//!
//! Mirrors the exact section/key format RivaTuner Statistics Server (RTSS)
//! writes for per-app profiles. Byte-for-byte compatible with the original
//! Python `rtss_adder.py::build_cfg_text` (CRLF line endings, trailing CRLF).
//!
//! The timestamp is taken from the system clock (local time), formatted as
//! `DD-MM-YYYY, HH:MM:SS`, exactly like the Python original. Call
//! [`build_cfg_text_with_time`] when a fixed timestamp is needed, e.g. in
//! tests that must be deterministic without running Python.

use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

/// Build the RTSS profile `.cfg` content for one executable.
///
/// The timestamp is taken from the system clock (local time).
pub fn build_cfg_text(
    exe_name: &str,
    fps_limit: i64,
    enable_hooking: bool,
    detection_level: &str,
    osd_enabled: bool,
) -> String {
    let now = current_timestamp();
    build_cfg_text_with_time(
        exe_name,
        fps_limit,
        enable_hooking,
        detection_level,
        osd_enabled,
        &now,
    )
}

/// Build the `.cfg` content using an explicit `timestamp` string.
///
/// This is what tests use to pin the clock so the output is stable and can be
/// compared against fixtures recorded from the Python original without
// compared against fixtures recorded from the Python original without
// running Python at test time.
pub fn build_cfg_text_with_time(
    _exe_name: &str,
    fps_limit: i64,
    enable_hooking: bool,
    detection_level: &str,
    osd_enabled: bool,
    timestamp: &str,
) -> String {
    let mut lines: Vec<String> = Vec::new();

    macro_rules! section {
        ($name:expr) => {
            lines.push($name.to_string());
        };
    }
    macro_rules! item {
        ($key:expr, $value:expr) => {
            lines.push(format!("{}={}", $key, $value));
        };
    }

    let detection = match detection_level {
        "None" => 3,
        "Low" => 2,
        "Medium" => 1,
        "High" => 0,
        _ => 3,
    };

    section!("[OSD]");
    item!("EnableOSD", if osd_enabled { "1" } else { "0" });
    item!("EnableBgnd", "1");
    item!("EnableFill", "1");
    item!("EnableStat", "0");
    item!("BaseColor", "00FF8000");
    item!("BgndColor", "00000000");
    item!("FillColor", "80000000");
    item!("PositionX", "1");
    item!("PositionY", "1");
    item!("ZoomRatio", "2");
    item!("CoordinateSpace", "0");
    item!("EnableFrameColorBar", "0");
    item!("FrameColorBarMode", "0");
    item!("RefreshPeriod", "500");
    item!("IntegerFramerate", "1");
    item!("MaximumFrametime", "0");
    item!("EnableFrametimeHistory", "0");
    item!("FrametimeHistoryWidth", "-32");
    item!("FrametimeHistoryHeight", "-4");
    item!("FrametimeHistoryStyle", "0");
    item!("ScaleToFit", "0");

    section!("[Statistics]");
    item!("FramerateAveragingInterval", "1000");
    item!("PeakFramerateCalc", "0");
    item!("PercentileCalc", "0");
    item!("FrametimeCalc", "0");
    item!("PercentileBuffer", "0");

    section!("[Framerate]");
    item!("Limit", fps_limit.to_string());
    item!("LimitDenominator", "1");
    item!("LimitTime", "0");
    item!("LimitTimeDenominator", "1");
    item!("SyncDisplay", "0");
    item!("SyncScanline0", "0");
    item!("SyncScanline1", "0");
    item!("SyncPeriods", "0");
    item!("SyncLimiter", "0");
    item!("PassiveWait", "1");
    item!("ReflexSleep", "0");
    item!("ReflexSetLatencyMarker", "1");

    section!("[Hooking]");
    item!("EnableHooking", if enable_hooking { "1" } else { "0" });
    item!("AppDetectionLevel", detection.to_string());
    item!("EnableFloatingInjectionAddress", "0");
    item!("EnableDynamicOffsetDetection", "0");
    item!("HookLoadLibrary", "1");
    item!("HookDirectDraw", "1");
    item!("HookDirect3D8", "1");
    item!("HookDirect3D9", "1");
    item!("HookDirect3DSwapChain9Present", "1");
    item!("HookDXGI", "1");
    item!("HookDirect3D12", "1");
    item!("HookOpenGL", "1");
    item!("HookVulkan", "1");
    item!("InjectionDelay", "15000");
    item!("UseDetours", "0");

    section!("[Font]");
    item!("Height", "-9");
    item!("Weight", "400");
    item!("Face", "Unispace");
    item!("Load", "");

    for renderer in [
        "Direct3D8",
        "Direct3D9",
        "Direct3D10",
        "Direct3D11",
        "Direct3D12",
        "OpenGL",
        "Vulkan",
    ] {
        section!(&format!("[Renderer{renderer}]"));
        item!("Implementation", "2");
    }

    section!("[Info]");
    item!("Timestamp", timestamp);

    lines.join("\r\n") + "\r\n"
}

/// Local time formatted `DD-MM-YYYY, HH:MM:SS`, matching Python's
/// `datetime.now().strftime("%d-%m-%Y, %H:%M:%S")`.
fn current_timestamp() -> String {
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut st) };
    format!(
        "{:02}-{:02}-{}, {:02}:{:02}:{:02}",
        st.wDay, st.wMonth, st.wYear, st.wHour, st.wMinute, st.wSecond
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crlf_and_trailing_crlf() {
        let out = build_cfg_text_with_time("game.exe", 60, true, "None", false, "23-12-2026, 13:00:00");
        assert!(out.ends_with("\r\n"));
        // Every line separator is CRLF: stripping all CRLF must leave no lone LF.
        let stripped = out.replace("\r\n", "");
        assert!(!stripped.contains("\n"), "lone LF found");
        assert_eq!(out.matches("\r\n").count(), out.lines().count());
    }

    #[test]
    fn default_values() {
        let out = build_cfg_text_with_time("game.exe", 0, false, "None", false, "23-12-2026, 13:00:00");
        assert!(out.contains("Limit=0"));
        assert!(out.contains("EnableHooking=0"));
        assert!(out.contains("EnableOSD=0"));
        assert!(out.contains("AppDetectionLevel=3"));
    }

    #[test]
    fn detection_mapping() {
        for (lvl, expected) in [("None", "3"), ("Low", "2"), ("Medium", "1"), ("High", "0")] {
            let out = build_cfg_text_with_time("x.exe", 0, false, lvl, false, "t");
            assert!(out.contains(&format!("AppDetectionLevel={expected}")), "level {lvl}");
        }
        // Unknown level falls back to "None" => 3, matching Python's .get(..., 3).
        let out = build_cfg_text_with_time("x.exe", 0, false, "Bob", false, "t");
        assert!(out.contains("AppDetectionLevel=3"));
    }

    #[test]
    fn section_order_is_stable() {
        let out = build_cfg_text_with_time("x.exe", 0, false, "None", false, "t");
        let sections: Vec<&str> = out
            .lines()
            .filter(|l| l.starts_with('[') && l.ends_with(']'))
            .collect();
        assert_eq!(
            sections,
            vec![
                "[OSD]",
                "[Statistics]",
                "[Framerate]",
                "[Hooking]",
                "[Font]",
                "[RendererDirect3D8]",
                "[RendererDirect3D9]",
                "[RendererDirect3D10]",
                "[RendererDirect3D11]",
                "[RendererDirect3D12]",
                "[RendererOpenGL]",
                "[RendererVulkan]",
                "[Info]",
            ]
        );
    }
}
