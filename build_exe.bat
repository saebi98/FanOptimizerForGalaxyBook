@echo off
cd /d "%~dp0"
cargo build --release
if errorlevel 1 (
    echo Build failed!
    pause
    exit /b 1
)
if not exist "dist" mkdir dist
copy /Y "target\release\FanOptimizerForGalaxyBook.exe" "dist\FanOptimizerForGalaxyBook.exe" >nul
echo Built: %~dp0dist\FanOptimizerForGalaxyBook.exe

set "ISCC="
if exist "%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe" set "ISCC=%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"
if exist "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" set "ISCC=C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
if defined ISCC (
    "%ISCC%" "installer\FanOptimizerForGalaxyBook.iss"
) else (
    echo Inno Setup 6 not found; skipped installer build.
)
pause
