# FanOptimizerForGalaxyBook

삼성 갤럭시북(Samsung Galaxy Book Ultra / Pro 등 고성능 하이브리드 CPU + NVIDIA Optimus 노트북)에서 경량 작업 시 **팬소음과 발열을 최소화**하고, 실시간 온도·코어별 P/E 클럭·비정상 팬 동작을 모니터링·로깅하는 **초경량 Rust 네이티브 Windows 앱**입니다.

A lightweight (~3.3 MB, instant-launch, zero-runtime) native Rust Windows utility for minimizing fan noise on Samsung Galaxy Book and hybrid Intel/NVIDIA laptops, featuring real-time ACPI thermal & per-core Turbo GHz monitoring, 5 quiet/performance modes (including editable Custom Mode), bilingual Korean/English UI, and automatic abnormal fan event logging.

## 주요 기능 / Key Features
1. **초경량 네이티브 단일 실행 파일 (`FanOptimizerForGalaxyBook.exe`, ~3.3 MB)**
   - Python / .NET 등 별도 런타임 설치 없이 Windows 10/11에서 ~0.1초 만에 즉시 실행
2. **원클릭 5단계 모드 전환 (4 Presets + Custom Mode)**
   - **초저소음 (Ultra Quiet)**: 최고 전원 효율성 + 터보 부스트 OFF + 수동 냉각 + 효율 코어 전용 + 1.8GHz 제한 + Intel HWP EPP 90 + dGPU 절전 보호
   - **저소음 (Quiet)**: 터보 부스트 OFF + 수동 냉각 + 효율 코어 선호 + 2.2GHz 제한 + EPP 75
   - **균형 (Balanced)**: 효율적 터보 부스트 + 자동 코어 스케줄링
   - **고성능 (Performance)**: 적극적 터보 부스트 + 성능 코어 선호 + 클럭 제한 해제
   - **사용자 지정 (Custom Mode · `⚙ 설정`)**: 대시보드에서 바로 세부 전원/냉각 프리셋 편집·저장·적용
   - 최초 실행 시 기존 Windows 전원 설정을 자동 백업하며 **`원래 설정 복원`**으로 언제든 원복 가능
3. **실시간 온도·코어별 P/E 및 터보 클럭 모니터링**
   - Windows 네이티브 `pdh.dll`로 0.1°C ACPI 온도(`TZ00`/`TZ01`) 및 작업 관리자 동일 기준의 코어별 실제 터보 클럭(`GHz`) 측정
   - `GetLogicalProcessorInformationEx` 기반 P/E 코어 자동 구분 및 **모든 코어 공통 GHz 스케일 바** 표시
   - Samsung Settings EC 모드(`Fn+F11`) 실시간 연동 표시
4. **비정상 팬 동작 자동 로깅 & 편의 기능**
   - `logs/telemetry_YYYY-MM-DD.csv` (UTF-8-BOM, Excel 호환) & `logs/events_YYYY-MM-DD.log` (급발열·고클럭·터보 이탈 및 상위 프로세스 자동 기록, 14일 보관)
   - 모드별 색상 + 문자(`U/Q/B/P/C`) 시스템 트레이 아이콘 & `✓` 체크 메뉴
   - Windows 시작 시 트레이 자동 실행 (기본 ON), 한글/영문 실시간 전환

## 빌드 방법 / How to Build
```powershell
cd C:\Users\saebi\Data\Github\FanOptimizerForGalaxyBook
cargo build --release
```
또는 `build_exe.bat` 실행 → `dist\FanOptimizerForGalaxyBook.exe` 생성.
