# RTSS Profile Adder

![Python](https://img.shields.io/badge/python-3776AB?style=flat-square&labelColor=1a1b26&logo=python&logoColor=white)
![tkinter](https://img.shields.io/badge/tkinter-3776AB?style=flat-square&labelColor=1a1b26&logo=python&logoColor=white)
![Windows](https://img.shields.io/badge/windows-0078D6?style=flat-square&labelColor=1a1b26&logo=windows&logoColor=white)
![RTSS](https://img.shields.io/badge/rtss-00A4EF?style=flat-square&labelColor=1a1b26&logo=nvidia&logoColor=white)
![License](https://img.shields.io/badge/license-MIT-7aa2f7?style=flat-square&labelColor=1a1b26)

A lightweight Python/tkinter utility to quickly add running programs to **RivaTuner Statistics Server (RTSS)** profiles.

## Features

- **List visible windows** — shows window title + executable name with a Refresh button
- **Grab active window (3s delay)** — click into any game/app; it auto-selects in the list
- **Per-profile settings** — optional FPS limit, Enable Hooking toggle, Detection Level, On-Screen Display (OSD)
- **Writes native RTSS `.cfg` files** — mirrors the exact section/key format RTSS writes itself
- **Self-elevates via UAC** — requests Administrator rights on launch when needed
- **Zero external dependencies** — Python stdlib + tkinter + ctypes only

## Requirements

- Windows 10/11
- Python 3.8+
- RTSS installed (default location: `C:\Program Files (x86)\RivaTuner Statistics Server\`)

## Usage

```bash
# Run directly (will self-elevate via UAC)
python rtss_adder.py

```

1. Click **Refresh list** to populate visible windows
2. Select a program, or click **Grab Active Window (3s delay)** then click into your game
3. Configure FPS limit / Hooking / Detection Level / OSD as needed
4. Click **Add to RTSS** — writes `<app>.exe.cfg` to the RTSS Profiles folder
5. **Restart RTSS (and the game) for changes to take effect**

## Shortcut

A Windows shortcut at `C:\Tools\RTSS Profile Adder.lnk` launches the tool via `pythonw.exe` (no console window). It points to the script in this repo. Update the shortcut's **Target** and **Start in** paths if you move the repo.

## How it works

- Enumerates visible top-level windows via `EnumWindows`
- Resolves each window's process executable via `GetWindowThreadProcessId` + `QueryFullProcessImageNameW`
- Generates a `.cfg` matching RTSS's native format (sections: `[OSD]`, `[Statistics]`, `[Framerate]`, `[Hooking]`, `[Font]`, `[Renderer*]`, `[Info]`)
- Writes to `C:\Program Files (x86)\RivaTuner Statistics Server\Profiles\` (requires Administrator)
- Optionally restarts RTSS via `taskkill /F /IM RTSS.exe` + relaunch

## Self-test mode

```bash
# Headless verification (writes to a temp folder, no UAC)
python rtss_adder.py --selftest --check
```

## RTSS keyboard shortcuts

In RivaTuner Statistics Server (RTSS), both **Ctrl + Add** and **Shift + Add** open a picker of currently running processes instead of Windows File Explorer:

| Shortcut | Dialog title / mode | What it does when you select an app |
|---|---|---|
| `Ctrl + Add` | Running processes / 3D apps list | Creates a standard custom profile for the running `.exe` so you can set an FPS limit, OSD toggle, or detection level. |
| `Shift + Add` | Add exclusion (in supported builds) | Creates a profile with Application detection level set to `None`, stopping RTSS from hooking into or showing an overlay on that running app. |

Note: some RTSS versions use the exact same dialog for both shortcuts.

## License

MIT — free to use, modify, and distribute.
