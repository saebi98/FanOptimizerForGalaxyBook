# Fan Optimizer For Galaxy Book

<p align="center">
  <b>Ultra-lightweight native Rust quiet-mode & thermal optimizer for Samsung Galaxy Book and hybrid Windows laptops</b>
</p>

<p align="center">
  <a href="https://github.com/saebi98/FanOptimizerForGalaxyBook/raw/main/releases/FanOptimizerForGalaxyBook_Setup_v1.0.0.exe"><b>⬇ Download Windows Installer v1.0.0 (64-bit, ~3.4 MB)</b></a>
</p>

---

**Fan Optimizer For Galaxy Book** is a fast, zero-runtime native Rust utility built for Samsung Galaxy Book Ultra / Pro and other high-performance hybrid Intel Core Ultra + NVIDIA Optimus laptops to **minimize fan noise and heat during lightweight workloads** (browsing, documents, coding, media playback).

## Key Features
- **Tiny & Instant Launch (~3.3 MB, ~0.1s startup)**: Single standalone native Windows executable requiring no Python or .NET runtime.
- **5 One-Click Power & Quiet Modes (4 Presets + Custom Mode)**:
  - **Ultra Quiet (Light)**: Best Power Efficiency + Turbo Boost OFF + Passive Cooling + E-Cores Only + 1.8 GHz cap + Intel HWP EPP 90 + dGPU RTD3 Sleep Guard
  - **Quiet (Daily & Code)**: Turbo Boost OFF + Passive Cooling + Prefer E-Cores + 2.2 GHz cap + EPP 75
  - **Balanced (Default)**: Efficient Enabled Turbo Boost + Automatic Core Scheduling
  - **Performance (Heavy)**: Aggressive Turbo Boost + Prefer P-Cores + Uncapped Clocks
  - **Custom Mode (`⚙ Edit`)**: Configure, save, and apply your own quiet/power preset directly from the Dashboard
  - **Safe Original Backup**: Automatically snapshots your original Windows power settings on first run with a 1-click **Restore Backup** button.
- **Real-Time Thermal & Per-Core P/E Turbo Clock Monitoring**:
  - Uses native `pdh.dll` for near-zero-CPU 0.1°C ACPI thermal readings (`TZ00`/`TZ01`) and true live per-core Turbo Boost frequencies (`GHz`, matching Windows Task Manager).
  - Automatically classifies P-cores / E-cores via `GetLogicalProcessorInformationEx` and plots all cores on a **fixed uniform GHz scale** read at runtime from the PC's hardware maximum clock (`SMBIOS Type 4`).
  - Displays live **Samsung Settings EC Mode** (`Fn+F11`) with a 1-click launch button.
- **Abnormal Fan & Thermal Event Logging**:
  - Automatically writes daily `logs/telemetry_YYYY-MM-DD.csv` (UTF-8-BOM for Excel) and `logs/events_YYYY-MM-DD.log` capturing mode switches, top CPU processes, and abnormal heat/clock spikes (14-day retention).
  - When installed under `C:\Program Files\FanOptimizerForGalaxyBook`, configuration and logs are stored automatically in `%LOCALAPPDATA%\FanOptimizerForGalaxyBook`.
- **Everyday Convenience**:
  - **Mode-Coded Fan-Speed Tray Icon**: Visual speed-gauge arc and fan blades colored by active mode (Emerald / Cyan / Amber / Red / Light Green), paired with a fixed neutral gray taskbar icon for high visibility on both dark and light taskbars.
  - **Start with Windows (Default ON)**: Launches silently minimized to the system tray on Windows login.

## Installation
- **Windows Installer (Recommended — All Users)**:
  👉 **[Download FanOptimizerForGalaxyBook_Setup_v1.0.0.exe](https://github.com/saebi98/FanOptimizerForGalaxyBook/raw/main/releases/FanOptimizerForGalaxyBook_Setup_v1.0.0.exe)**
  - Installs cleanly for all users under `C:\Program Files\FanOptimizerForGalaxyBook` with Start Menu shortcuts and a clean Uninstaller in Windows Settings.
  - If Windows SmartScreen appears on first launch, click `More info → Run anyway`.
- **Portable Executable**: You can also build and run `dist/FanOptimizerForGalaxyBook.exe` directly from any writable folder.

## Build from Source
- Prerequisites: Rust (`x86_64-pc-windows-gnullvm` or `msvc`), optional Inno Setup 6 (for building the Setup Installer)
```powershell
git clone https://github.com/saebi98/FanOptimizerForGalaxyBook.git
cd FanOptimizerForGalaxyBook
cargo build --release
```
Or run `build_exe.bat` to build both `dist\FanOptimizerForGalaxyBook.exe` and `dist\FanOptimizerForGalaxyBook_Setup_v1.0.0.exe`.
