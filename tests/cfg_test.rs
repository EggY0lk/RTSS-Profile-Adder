//! Characterisation tests for `build_cfg_text`.
//!
//! Expected outputs are recorded from the Python original (`rtss_adder.py`)
//! with the clock pinned to `23-12-2026, 13:00:00` and stored as
//! `tests/fixtures/cfg_*.cfg`. These tests run without Python.

use rtss_profile_adder::build_cfg_text_with_time;
use std::path::Path;

const TIMESTAMP: &str = "23-12-2026, 13:00:00";

#[test]
fn fixtures_match_python_original() {
    let fps_values = [("0", 0i64), ("60", 60)];
    let hooks = [("hook", true), ("nohook", false)];
    let detections = [("None", "None"), ("Low", "Low"), ("Medium", "Medium"), ("High", "High")];
    let osds = [("osd", true), ("noosd", false)];

    let fixtures_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures");

    for (fps_name, fps_limit) in fps_values {
        for (hook_name, enable_hooking) in hooks {
            for (det_name, detection_level) in detections {
                for (osd_name, osd_enabled) in osds {
                    let out = build_cfg_text_with_time(
                        "game.exe",
                        fps_limit,
                        enable_hooking,
                        detection_level,
                        osd_enabled,
                        TIMESTAMP,
                    );
                    let fixture_path = fixtures_dir.join(format!(
                        "cfg_{fps_name}_{hook_name}_{det_name}_{osd_name}.cfg"
                    ));
                    let expected = std::fs::read(&fixture_path).unwrap_or_else(|e| {
                        panic!(
                            "missing fixture {fixture_path:?}: {e}\n \
                             regenerate with: python3 gen_fixtures.py"
                        )
                    });
                    assert_eq!(
                        out.into_bytes(),
                        expected,
                        "fixture mismatch: cfg_{fps_name}_{hook_name}_{det_name}_{osd_name}.cfg"
                    );
                }
            }
        }
    }
}
