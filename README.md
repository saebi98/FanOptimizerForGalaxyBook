# FanOptimizerForGalaxyBook

<p align="center">
  <b>삼성 갤럭시북(Samsung Galaxy Book) 및 하이브리드 노트북용 초경량 저소음 · 발열 최적화 유틸리티</b><br/>
  <b>Ultra-lightweight native Rust quiet-mode & thermal optimizer for Samsung Galaxy Book and hybrid laptops</b>
</p>

<p align="center">
  <a href="#-한국어">한국어</a> &nbsp;|&nbsp; <a href="#-english">English</a> &nbsp;|&nbsp;
  <a href="https://github.com/saebi98/FanOptimizerForGalaxyBook/raw/main/releases/FanOptimizerForGalaxyBook_Setup_v1.0.0.exe"><b>⬇ Download Installer v1.0.0 (Windows 64-bit, 3.4 MB)</b></a>
</p>

---

## 🇰🇷 한국어

**FanOptimizerForGalaxyBook**은 Samsung Galaxy Book Ultra / Pro 등 고성능 하이브리드 CPU(Intel Core Ultra) + NVIDIA Optimus 외장 GPU 탑재 노트북에서 **웹 서핑·문서·코딩 등 경량 작업 시 팬소음과 발열을 최소화**하기 위해 제작된 **초경량 Rust 네이티브 Windows 앱**입니다.

### 주요 특징
- **초경량 · 즉시 실행 (~3.3 MB, ~0.1초 진입)**: Python이나 .NET 등 별도 런타임 없이 Windows 10/11 어디서나 단독 실행됩니다.
- **원클릭 5단계 모드 전환 (4종 프리셋 + Custom Mode)**:
  - **초저소음 (경량 작업)**: 최고 전원 효율성 + 터보 부스트 OFF + 수동 냉각(Passive) + 효율 코어 전용 + 1.8GHz 제한 + Intel HWP EPP 90 + dGPU 절전 보호
  - **저소음 (일반·코딩)**: 터보 부스트 OFF + 수동 냉각 + 효율 코어 선호 + 2.2GHz 제한 + EPP 75
  - **균형 (기본)**: 효율적 터보 부스트 + 자동 코어 스케줄링
  - **고성능 (무거운 작업)**: 적극적 터보 부스트 + 성능 코어 선호 + 클럭 제한 해제
  - **사용자 지정 (Custom Mode · `⚙ 설정`)**: 대시보드에서 바로 세부 전원/냉각 프리셋을 편집·저장·즉시 적용
  - **안전 백업 복원**: 최초 실행 시 기존 Windows 전원 설정을 자동 백업하며 **`원래 설정 복원`** 버튼으로 언제든 원복할 수 있습니다.
- **실시간 온도 · 코어별 P/E 및 터보 클럭 모니터링**:
  - Windows 네이티브 `pdh.dll`로 0.1°C ACPI 온도(`TZ00`/`TZ01`) 및 작업 관리자 동일 기준의 코어별 실제 터보 클럭(`GHz`)을 초저부하로 측정합니다.
  - `GetLogicalProcessorInformationEx`로 P/E 코어를 자동 구분하고, `SMBIOS Type 4` 하드웨어 최대 지원 클럭 기준의 **고정 공통 GHz 스케일 바**로 모든 코어를 한눈에 비교합니다.
  - **Samsung Settings EC 모드 (`Fn+F11`)** 상태를 실시간으로 표시하고 원클릭으로 실행할 수 있습니다.
- **비정상 팬 동작 자동 로깅**:
  - `logs/telemetry_YYYY-MM-DD.csv` (UTF-8-BOM, Excel 바로 열기 지원) 및 `logs/events_YYYY-MM-DD.log`에 일별 온도·클럭·상위 프로세스 및 비정상 급발열/고클럭 이벤트를 자동 기록합니다(14일 자동 보관).
- **편의 기능**:
  - **모드별 시스템 트레이 아이콘**: 초록 `U`(초저소음) / 하늘 `Q`(저소음) / 주황 `B`(균형) / 빨강 `P`(고성능) / 보라 `C`(사용자 지정) + 우클릭 즉시 전환
  - **Windows 시작 시 자동 실행 (기본 ON)**: 로그인 시 시스템 트레이로 조용히 자동 실행
  - **한글 / English 실시간 전환**: 상단 드롭다운 및 트레이 메뉴에서 재시작 없이 즉시 언어 전환

### 설치 및 실행
- **Windows 설치 파일 다운로드 (일반 사용자 권장)**:
  👉 **[FanOptimizerForGalaxyBook_Setup_v1.0.0.exe 다운로드 (3.4 MB)](https://github.com/saebi98/FanOptimizerForGalaxyBook/raw/main/releases/FanOptimizerForGalaxyBook_Setup_v1.0.0.exe)**
  - 관리자 권한(UAC) 없이 설치되며, 시작 메뉴 바로가기 및 Windows `앱 및 기능` 제거 프로그램이 자동 등록됩니다.
  - 처음 실행 시 Windows SmartScreen 경고가 뜨면 `추가 정보 → 실행`을 클릭하세요.
- **포터블 실행**: 직접 빌드한 `dist/FanOptimizerForGalaxyBook.exe` 단일 파일을 원하는 폴더에 두고 바로 실행할 수 있습니다.

### 소스에서 직접 빌드
- 사전 준비: Rust (`x86_64-pc-windows-gnullvm` 또는 `msvc`), 선택 사항으로 Inno Setup 6 (설치 파일 생성용)
```powershell
cd FanOptimizerForGalaxyBook
cargo build --release
```
또는 `build_exe.bat`을 실행하면 `dist\FanOptimizerForGalaxyBook.exe`와 `dist\FanOptimizerForGalaxyBook_Setup_v1.0.0.exe`가 함께 생성됩니다.

---

## 🇺🇸 English

**FanOptimizerForGalaxyBook** is an **ultra-lightweight native Rust Windows utility** designed for Samsung Galaxy Book Ultra / Pro and other high-performance hybrid Intel Core Ultra + NVIDIA Optimus laptops to **minimize fan noise and heat during lightweight workloads** (browsing, docs, coding, media).

### Key Features
- **Tiny & Instant Launch (~3.3 MB, ~0.1s startup)**: Single standalone native Windows executable requiring zero Python or .NET runtimes.
- **5 One-Click Power & Quiet Profiles (4 Presets + Custom Mode)**:
  - **Ultra Quiet (Light)**: Best Power Efficiency + Turbo Boost OFF + Passive Cooling + E-Cores Only + 1.8 GHz cap + Intel HWP EPP 90 + dGPU RTD3 Sleep Guard
  - **Quiet (Daily & Code)**: Turbo Boost OFF + Passive Cooling + Prefer E-Cores + 2.2 GHz cap + EPP 75
  - **Balanced (Default)**: Efficient Enabled Turbo Boost + Automatic Core Scheduling
  - **Performance (Heavy)**: Aggressive Turbo Boost + Prefer P-Cores + Uncapped Clocks
  - **Custom Mode (`⚙ Edit`)**: Configure, save, and apply your own preset directly from the Dashboard
  - **Safe Original Backup**: Automatically snapshots your original Windows power settings on first run with a 1-click **Restore Backup** button.
- **Real-Time Thermal & Per-Core P/E Turbo Clock Monitoring**:
  - Uses native `pdh.dll` for near-zero-CPU 0.1°C ACPI thermal zone readings (`TZ00`/`TZ01`) and true live per-core Turbo Boost frequencies (`GHz`, matching Windows Task Manager).
  - Automatically classifies P-cores / E-cores via `GetLogicalProcessorInformationEx` and plots all cores on a **fixed uniform GHz scale** anchored to the PC's hardware maximum clock (`SMBIOS Type 4`).
  - Displays live **Samsung Settings EC Mode** (`Fn+F11`) with a 1-click launch button.
- **Abnormal Fan & Thermal Event Logging**:
  - Automatically records daily `logs/telemetry_YYYY-MM-DD.csv` (UTF-8-BOM for Excel) and `logs/events_YYYY-MM-DD.log` capturing mode switches, top CPU processes, and abnormal temperature/clock spikes (14-day retention).
- **Everyday Convenience**:
  - **Mode-Coded System Tray Icon**: Green `U` (Ultra Quiet) / Cyan `Q` (Quiet) / Amber `B` (Balanced) / Red `P` (Performance) / Purple `C` (Custom) + right-click quick switching
  - **Start with Windows (Default ON)**: Launches silently minimized to the system tray on Windows login
  - **Live Korean / English Switching**: Switch UI language anytime from the header dropdown or tray menu without restarting.

### Installation & Usage
- **Download Windows Installer (Recommended)**:
  👉 **[Download FanOptimizerForGalaxyBook_Setup_v1.0.0.exe (3.4 MB)](https://github.com/saebi98/FanOptimizerForGalaxyBook/raw/main/releases/FanOptimizerForGalaxyBook_Setup_v1.0.0.exe)**
  - Per-user install (no UAC admin prompt required), includes Start Menu shortcuts and a clean Uninstaller in Windows Settings.
  - If Windows SmartScreen appears on first launch, click `More info → Run anyway`.
- **Portable Executable**: You can also run a self-built `dist/FanOptimizerForGalaxyBook.exe` directly from any folder.

### Build from Source
- Prerequisites: Rust (`x86_64-pc-windows-gnullvm` or `msvc`), optional Inno Setup 6 (for building the Setup Installer)
```powershell
cd FanOptimizerForGalaxyBook
cargo build --release
```
Or run `build_exe.bat` to generate both `dist\FanOptimizerForGalaxyBook.exe` and `dist\FanOptimizerForGalaxyBook_Setup_v1.0.0.exe`.
