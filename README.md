# RTSS Profile Adder

![Rust](https://img.shields.io/badge/rust-3776AB?style=for-the-badge&labelColor=1a1b26&logo=rust&logoColor=white)
![native-windows-gui](https://img.shields.io/badge/native--windows--gui-3776AB?style=for-the-badge&labelColor=1a1b26)
![windows-sys](https://img.shields.io/badge/windows--sys-3776AB?style=for-the-badge&labelColor=1a1b26)
![Windows](https://img.shields.io/badge/windows-0078D6?style=for-the-badge&labelColor=1a1b26&logo=windows&logoColor=white)
![RTSS](https://img.shields.io/badge/rtss-00A4EF?style=for-the-badge&labelColor=1a1b26&logo=nvidia&logoColor=white)
![License](https://img.shields.io/badge/license-MIT-7aa2f7?style=for-the-badge&labelColor=1a1b26)

A lightweight Windows GUI utility to quickly add running programs to **RivaTuner Statistics Server (RTSS)** profiles. Ported to Rust (`native-windows-gui` + `windows-sys`); builds a standalone `rtss-profile-adder.exe` with an embedded `requireAdministrator` manifest and no console window.

## Features

- **List visible windows** — shows window title + executable name with a Refresh button
- **Grab active window (3s delay)** — click into any game/app; it auto-selects in the list
- **Per-profile settings** — optional FPS limit, Enable Hooking toggle, Detection Level, On-Screen Display (OSD)
- **Writes native RTSS `.cfg` files** — mirrors the exact section/key format RTSS writes itself (byte-for-byte compatible with the original Python `build_cfg_text`, CRLF line endings)
- **Self-elevates via UAC** — `requireAdministrator` manifest embedded in the exe
- **No console window** — `#![windows_subsystem = "windows"]`
- **Headless self-test** — `--selftest --check` writes only to `%TEMP%`

The original Python script (`rtss_adder.py`) is preserved in the repo and was not deleted.

## Requirements

- Windows 10/11
- RTSS installed (default location: `C:\Program Files (x86)\RivaTuner Statistics Server\`)
- To build from source: Rust toolchain (cargo/rustc)

## Download

Prebuilt `rtss-profile-adder.exe` releases are attached to each GitHub Release tag (e.g. `v0.1.0`, `v0.1.1`, `v0.1.2`). Download the latest exe from the **Releases** page — no need to build from source.

> **Microsoft Defender SmartScreen warning:** Because the exe is unsigned (no code-signing certificate), Windows Defender SmartScreen may show "Windows protected your PC" the first time you run it. Click **More info** → **Run anyway** to launch it. The exe is open source; you can inspect `src/main.rs` and build it yourself with `cargo build --release` to verify.

## Build

```bash
cargo build --release
```

Produces `target/release/rtss-profile-adder.exe`. The exe embeds a `requireAdministrator` manifest (via `build.rs` + `rc.exe`), so it elevates on launch; test binaries run unelevated under `cargo test` thanks to `__COMPAT_LAYER = RunAsInvoker` in `.cargo/config.toml`.

## Usage

```bash
# Run the built executable (self-elevates via UAC)
target\release\rtss-profile-adder.exe
```

1. Click **Refresh list** to populate visible windows
2. Select a program, or click **Grab Active Window (3s delay)** then click into your game
3. Configure FPS limit / Hooking / Detection Level / OSD as needed
4. Click **Add to RTSS** — writes `<app>.exe.cfg` to the RTSS Profiles folder
5. **Restart RTSS (and the game) for changes to take effect**

## Shortcut

Create a Windows shortcut to `target\release\rtss-profile-adder.exe` (or wherever you place the exe). The embedded manifest requests Administrator rights, and the GUI subsystem means no console window appears.

## How it works

- Enumerates visible top-level windows via `EnumWindows` (windows-sys)
- Resolves each window's process executable via `GetWindowThreadProcessId` + `QueryFullProcessImageNameW`
- Generates a `.cfg` matching RTSS's native format (sections: `[OSD]`, `[Statistics]`, `[Framerate]`, `[Hooking]`, `[Font]`, `[Renderer*]`, `[Info]`)
- Writes to `C:\Program Files (x86)\RivaTuner Statistics Server\Profiles\` (requires Administrator)
- Optionally restarts RTSS via `taskkill /F /IM RTSS.exe` + relaunch

## Self-test mode

```bash
# Headless verification (writes to a temp folder under %TEMP%, no UAC, no Python needed)
target\release\rtss-profile-adder.exe --selftest --check

# or from source
cargo run -- --selftest --check
```

The `.cfg` output is compared against 32 recorded fixtures (every FPS × hooking × detection × OSD combination) in `tests/fixtures/` via `cargo test`, so the Rust port stays byte-for-byte compatible with the Python original without running Python at test time.

## RTSS keyboard shortcuts

In RivaTuner Statistics Server (RTSS), both **Ctrl + Add** and **Shift + Add** open a picker of currently running processes instead of Windows File Explorer:

| Shortcut | Dialog title / mode | What it does when you select an app |
|---|---|---|
| `Ctrl + Add` | Running processes / 3D apps list | Creates a standard custom profile for the running `.exe` so you can set an FPS limit, OSD toggle, or detection level. |
| `Shift + Add` | Add exclusion (in supported builds) | Creates a profile with Application detection level set to `None`, stopping RTSS from hooking into or showing an overlay on that running app. |

Note: some RTSS versions use the exact same dialog for both shortcuts.

## License

MIT — free to use, modify, and distribute.

This project was developed with AI assistance.
