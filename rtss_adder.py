#!/usr/bin/env python3
r"""
RTSS Profile Adder
------------------
Quickly add running programs to RivaTuner Statistics Server (RTSS).

Features
- Lists all visible open windows (window title + .exe name) with Refresh.
- "Grab Active Window (3s delay)" — click into a game/app; it gets selected.
- Optional FPS limit and Enable Hooking toggle before adding.
- Writes <app>.exe.cfg to C:\Program Files (x86)\RivaTuner Statistics Server\Profiles\
  using the exact section/key format RTSS writes itself.
- Self-elevates via UAC on launch when not already Administrator.

Zero external dependencies: Python stdlib + tkinter + ctypes only.
"""

import ctypes
import ctypes.wintypes as w
import os
import subprocess
import sys
import tkinter as tk
from tkinter import ttk, messagebox
from datetime import datetime

RTSS_PROFILES = r"C:\Program Files (x86)\RivaTuner Statistics Server\Profiles"
RTSS_EXE = r"C:\Program Files (x86)\RivaTuner Statistics Server\RTSS.exe"

user32 = ctypes.windll.user32
kernel32 = ctypes.windll.kernel32

PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
WNDENUMPROC = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)


def is_admin():
    try:
        return ctypes.windll.shell32.IsUserAnAdmin() != 0
    except Exception:
        return False


def ensure_admin():
    """Re-launch this script elevated via UAC if not already Administrator."""
    if is_admin():
        return True
    script = os.path.abspath(__file__)
    ctypes.windll.shell32.ShellExecuteW(
        None, "runas", sys.executable, f'"{script}"', None, 1
    )
    return False


def exe_name_for_window(hwnd):
    pid = w.DWORD()
    if user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid)) == 0 or pid.value == 0:
        return None
    h = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid.value)
    if not h:
        return None
    try:
        size = w.DWORD(512)
        buf = ctypes.create_unicode_buffer(512)
        if kernel32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(size)):
            return os.path.basename(buf.value)
    finally:
        kernel32.CloseHandle(h)
    return None


def list_open_windows():
    found = []

    @WNDENUMPROC
    def callback(hwnd, _lparam):
        if not user32.IsWindowVisible(hwnd):
            return True
        buf = ctypes.create_unicode_buffer(256)
        if user32.GetWindowTextW(hwnd, buf, 256) == 0:
            return True
        exe = exe_name_for_window(hwnd)
        if not exe:
            return True
        found.append((hwnd, buf.value, exe))
        return True

    user32.EnumWindows(callback, 0)
    return found


def build_cfg_text(exe_name, fps_limit, enable_hooking, detection_level="None", osd_enabled=False):
    """RTSS profile .cfg content mirroring the format RTSS writes itself."""
    now = datetime.now().strftime("%d-%m-%Y, %H:%M:%S")
    lines = []

    def section(name):
        lines.append(name)

    def item(key, value):
        lines.append(f"{key}={value}")

    section("[OSD]")
    item("EnableOSD", "1" if osd_enabled else "0")
    item("EnableBgnd", "1")
    item("EnableFill", "1")
    item("EnableStat", "0")
    item("BaseColor", "00FF8000")
    item("BgndColor", "00000000")
    item("FillColor", "80000000")
    item("PositionX", "1")
    item("PositionY", "1")
    item("ZoomRatio", "2")
    item("CoordinateSpace", "0")
    item("EnableFrameColorBar", "0")
    item("FrameColorBarMode", "0")
    item("RefreshPeriod", "500")
    item("IntegerFramerate", "1")
    item("MaximumFrametime", "0")
    item("EnableFrametimeHistory", "0")
    item("FrametimeHistoryWidth", "-32")
    item("FrametimeHistoryHeight", "-4")
    item("FrametimeHistoryStyle", "0")
    item("ScaleToFit", "0")

    section("[Statistics]")
    item("FramerateAveragingInterval", "1000")
    item("PeakFramerateCalc", "0")
    item("PercentileCalc", "0")
    item("FrametimeCalc", "0")
    item("PercentileBuffer", "0")

    section("[Framerate]")
    item("Limit", str(fps_limit if fps_limit is not None else 0))
    item("LimitDenominator", "1")
    item("LimitTime", "0")
    item("LimitTimeDenominator", "1")
    item("SyncDisplay", "0")
    item("SyncScanline0", "0")
    item("SyncScanline1", "0")
    item("SyncPeriods", "0")
    item("SyncLimiter", "0")
    item("PassiveWait", "1")
    item("ReflexSleep", "0")
    item("ReflexSetLatencyMarker", "1")

    section("[Hooking]")
    item("EnableHooking", "1" if enable_hooking else "0")
    item("AppDetectionLevel", str({"None": 3, "Low": 2, "Medium": 1, "High": 0}.get(detection_level, 3)))
    item("EnableFloatingInjectionAddress", "0")
    item("EnableDynamicOffsetDetection", "0")
    item("HookLoadLibrary", "1")
    item("HookDirectDraw", "1")
    item("HookDirect3D8", "1")
    item("HookDirect3D9", "1")
    item("HookDirect3DSwapChain9Present", "1")
    item("HookDXGI", "1")
    item("HookDirect3D12", "1")
    item("HookOpenGL", "1")
    item("HookVulkan", "1")
    item("InjectionDelay", "15000")
    item("UseDetours", "0")

    section("[Font]")
    item("Height", "-9")
    item("Weight", "400")
    item("Face", "Unispace")
    item("Load", "")

    for renderer in ("Direct3D8", "Direct3D9", "Direct3D10", "Direct3D11",
                     "Direct3D12", "OpenGL", "Vulkan"):
        section(f"[Renderer{renderer}]")
        item("Implementation", "2")

    section("[Info]")
    item("Timestamp", now)

    return "\r\n".join(lines) + "\r\n"


def restart_rtss():
    """Terminate RTSS.exe and relaunch it so profile changes take effect.

    RTSS caches profiles in memory at startup and must be restarted for
    new/edited .cfg files to be picked up. The game must also be restarted
    after RTSS reloads profiles.
    """
    try:
        subprocess.run(
            ["taskkill", "/F", "/IM", "RTSS.exe"],
            capture_output=True, creationflags=subprocess.CREATE_NO_WINDOW,
        )
    except Exception:
        pass
    try:
        subprocess.Popen(
            [RTSS_EXE], creationflags=subprocess.DETACHED_PROCESS | subprocess.CREATE_NEW_PROCESS_GROUP,
            close_fds=True,
        )
    except Exception as err:
        return f"Failed to relaunch RTSS: {err}"
    return None


class RTSSAdder(tk.Tk):
    def __init__(self):
        super().__init__()
        self.title("RTSS Profile Adder")
        self.geometry("740x560")
        self.minsize(640, 420)

        self.windows = []
        self.grab_after = None
        self.grab_left = 0

        self._build_ui()
        self.refresh_list()

    def _build_ui(self):
        bar = ttk.Frame(self)
        bar.pack(fill=tk.X, padx=10, pady=8)

        ttk.Button(bar, text="Refresh list", command=self.refresh_list).pack(side=tk.LEFT)

        self.grab_btn = ttk.Button(
            bar, text="Grab Active Window (3s delay)", command=self.start_grab
        )
        self.grab_btn.pack(side=tk.LEFT, padx=8)

        self.restart_btn = ttk.Button(
            bar, text="Restart RTSS", command=self.do_restart_rtss
        )
        self.restart_btn.pack(side=tk.LEFT, padx=8)

        self.status = tk.StringVar(value="Ready")
        ttk.Label(bar, textvariable=self.status).pack(side=tk.RIGHT)

        wrap = ttk.Frame(self)
        wrap.pack(fill=tk.BOTH, expand=True, padx=10, pady=(0, 8))

        self.tree = ttk.Treeview(
            wrap, columns=("title", "exe"), show="headings", selectmode="browse"
        )
        self.tree.heading("title", text="Window title")
        self.tree.heading("exe", text="Executable")
        self.tree.column("title", width=460, minwidth=200)
        self.tree.column("exe", width=240, minwidth=150)

        scroll = ttk.Scrollbar(wrap, orient=tk.VERTICAL, command=self.tree.yview)
        self.tree.configure(yscrollcommand=scroll.set)
        self.tree.pack(side=tk.LEFT, fill=tk.BOTH, expand=True)
        scroll.pack(side=tk.RIGHT, fill=tk.Y)

        opt = ttk.LabelFrame(self, text="RTSS profile settings")
        opt.pack(fill=tk.X, padx=10, pady=(0, 8))

        ttk.Label(opt, text="FPS limit (optional):").grid(
            row=0, column=0, padx=8, pady=6, sticky=tk.W
        )
        self.fps_var = tk.StringVar()
        ttk.Entry(opt, textvariable=self.fps_var, width=10).grid(
            row=0, column=1, padx=8, pady=6, sticky=tk.W
        )
        ttk.Label(
            opt, text="Leave blank for uncapped (0). Whole number only."
        ).grid(row=0, column=2, padx=8, pady=6, sticky=tk.W)

        self.hook_var = tk.IntVar(value=1)
        ttk.Checkbutton(
            opt, text="Enable Hooking", variable=self.hook_var
        ).grid(row=1, column=0, padx=8, pady=6, sticky=tk.W)

        ttk.Label(opt, text="Detection Level:").grid(
            row=1, column=1, padx=8, pady=6, sticky=tk.E
        )
        self.detection_var = tk.StringVar(value="None")
        ttk.OptionMenu(
            opt, self.detection_var, "None", "None", "Low", "Medium", "High"
        ).grid(row=1, column=2, padx=8, pady=6, sticky=tk.W)

        self.osd_var = tk.IntVar(value=0)
        ttk.Checkbutton(
            opt, text="On-Screen Display (OSD)", variable=self.osd_var
        ).grid(row=2, column=0, padx=8, pady=6, sticky=tk.W)

        ttk.Button(opt, text="Add to RTSS", command=self.add_to_rtss).grid(
            row=2, column=1, padx=8, pady=6, sticky=tk.W
        )
        ttk.Label(
            opt,
            text="Writes <app>.exe.cfg to C:\\Program Files (x86)\\RivaTuner Statistics Server\\Profiles\\",
        ).grid(row=3, column=0, columnspan=3, padx=8, pady=6, sticky=tk.W)

        opt.columnconfigure(2, weight=1)

    def refresh_list(self):
        self.tree.delete(*self.tree.get_children())
        self.windows = list_open_windows()
        for _hwnd, title, exe in self.windows:
            self.tree.insert("", tk.END, values=(title, exe))
        self.status.set(f"{len(self.windows)} window(s) found")

    def start_grab(self):
        if self.grab_after is not None:
            self.after_cancel(self.grab_after)
        self.grab_left = 3
        self.grab_btn.state(["disabled"])
        self.status.set("Click into the game/app now...")
        self.tick_grab()

    def tick_grab(self):
        if self.grab_left > 0:
            self.grab_btn.config(text=f"Grabbing in {self.grab_left}...")
            self.grab_left -= 1
            self.grab_after = self.after(1000, self.tick_grab)
        else:
            self.grab_after = None
            self.grab_btn.config(text="Grab Active Window (3s delay)")
            self.grab_btn.state(["!disabled"])
            self.do_grab()

    def do_grab(self):
        hwnd = user32.GetForegroundWindow()
        if not hwnd:
            messagebox.showwarning("RTSS Profile Adder", "No active window detected.")
            return
        buf = ctypes.create_unicode_buffer(256)
        user32.GetWindowTextW(hwnd, buf, 256)
        title = buf.value
        exe = exe_name_for_window(hwnd)
        if not exe:
            messagebox.showwarning(
                "RTSS Profile Adder",
                f"Active window found ('{title}') but its executable could not be read.",
            )
            return
        for iid in self.tree.get_children():
            vals = self.tree.item(iid)["values"]
            if vals[0] == title and vals[1] == exe:
                self.tree.selection_set(iid)
                self.tree.see(iid)
                self.focus_force()
                self.status.set(f"Grabbed: {title}  ({exe})")
                return
        messagebox.showwarning(
            "RTSS Profile Adder",
            f"Active window '{title}' ({exe}) is not in the current window list. "
            "Refresh the list and try again, or select it manually.",
        )

    def do_restart_rtss(self):
        self.restart_btn.state(["disabled"])
        self.status.set("Restarting RTSS...")
        err = restart_rtss()
        if err:
            self.restart_btn.state(["!disabled"])
            self.status.set("Ready")
            messagebox.showerror("RTSS Profile Adder", err)
        else:
            self.status.set("RTSS restarted — profiles reloaded")

    def add_to_rtss(self):
        sel = self.tree.selection()
        if not sel:
            messagebox.showwarning(
                "RTSS Profile Adder", "Select a program from the list first."
            )
            return
        title, exe = self.tree.item(sel[0])["values"]

        fps_text = self.fps_var.get().strip()
        if fps_text == "":
            fps_limit = 0
        else:
            try:
                fps_limit = int(fps_text)
            except ValueError:
                messagebox.showerror(
                    "RTSS Profile Adder",
                    "FPS limit must be a whole number (or blank).",
                )
                return
            if fps_limit < 0:
                messagebox.showerror(
                    "RTSS Profile Adder", "FPS limit must be 0 or greater."
                )
                return

        if not is_admin():
            messagebox.showerror(
                "RTSS Profile Adder",
                "Administrator rights are required to write to the RTSS Profiles folder. "
                "Restart the tool as Administrator.",
            )
            return

        os.makedirs(RTSS_PROFILES, exist_ok=True)
        base = exe if exe.lower().endswith(".exe") else exe + ".exe"
        cfg_name = base + ".cfg"
        cfg_path = os.path.join(RTSS_PROFILES, cfg_name)

        if os.path.exists(cfg_path):
            if not messagebox.askyesno(
                "RTSS Profile Adder",
                f"{cfg_name} already exists in the RTSS Profiles folder.\n\nOverwrite it?",
            ):
                return

        try:
            text = build_cfg_text(exe, fps_limit, bool(self.hook_var.get()), self.detection_var.get(), bool(self.osd_var.get()))
            with open(cfg_path, "w", encoding="utf-8", newline="") as f:
                f.write(text)
        except OSError as err:
            messagebox.showerror(
                "RTSS Profile Adder", f"Failed to write {cfg_name}:\n{err}"
            )
            return

        self.status.set(f"Added {cfg_name} to RTSS Profiles")
        
        # Show explicit notice that the program must be restarted
        messagebox.showinfo(
            "RTSS Profile Adder",
            f"Profile written:\n{cfg_path}\n\n"
            "IMPORTANT: The program/game you added MUST be restarted after RTSS reloads "
            "for the FPS limit and hooking settings to take effect.\n\n"
            "RTSS caches profiles in memory and must be restarted for changes to take effect."
        )
        
        restart = messagebox.askyesno(
            "RTSS Profile Adder",
            "Restart RTSS now?",
        )
        if restart:
            self.do_restart_rtss()
        else:
            self.status.set(f"Added {cfg_name} — restart RTSS and the game to apply")


def main():
    selftest = "--selftest" in sys.argv
    if selftest:
        # Headless verification mode: no UAC elevation, writes to a scratch folder.
        RTSS_PROFILES = os.path.join(
            os.environ.get("TEMP", r"C:\Windows\Temp"), "rtss_adder_selftest"
        )
        os.makedirs(RTSS_PROFILES, exist_ok=True)
    else:
        if not ensure_admin():
            return

    if "--check" in sys.argv and selftest:
        wins = list_open_windows()
        print(f"{len(wins)} open window(s) found:")
        for _hwnd, title, exe in wins[:12]:
            print(f"  {title!r}  ->  {exe}")
        if wins:
            _hwnd, title, exe = wins[0]
            base = exe if exe.lower().endswith(".exe") else exe + ".exe"
            path = os.path.join(RTSS_PROFILES, base + ".cfg")
            with open(path, "w", encoding="utf-8", newline="") as f:
                f.write(build_cfg_text(exe, 60, True))
            print(f"Wrote test profile: {path}")
        return

    app = RTSSAdder()
    app.mainloop()


if __name__ == "__main__":
    main()
