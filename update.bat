@echo off
setlocal enabledelayedexpansion
cd /d "%~dp0"

where cargo >nul 2>&1
if !errorlevel! neq 0 (
    if exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
        set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
    )
)

echo ==================================================
echo  Bacode Studio - Test, Release Build and EXE Update
echo ==================================================

if not exist ".build-tools" mkdir ".build-tools"
set "PATH=%~dp0.build-tools;%PATH%"
if not exist ".build-tools\dlltool-wrap.exe" (
    echo [0/5] Compiling .build-tools\dlltool-wrap.exe...
    rustc -O "scripts\dlltool-wrap.rs" -o ".build-tools\dlltool-wrap.exe"
    if !errorlevel! neq 0 (
        echo [ERROR] Failed to compile scripts\dlltool-wrap.rs
        exit /b 1
    )
)
".build-tools\dlltool-wrap.exe" --init
if !errorlevel! neq 0 (
    echo [ERROR] Failed to initialize llvm-dlltool.exe via dlltool-wrap
    exit /b 1
)
if exist "%USERPROFILE%\.cargo\bin" (
    copy /Y ".build-tools\dlltool-wrap.exe" "%USERPROFILE%\.cargo\bin\dlltool-wrap.exe" >nul
    if exist ".build-tools\llvm-dlltool.exe" (
        if not exist "%USERPROFILE%\.cargo\bin\llvm-dlltool.exe" (
            copy /Y ".build-tools\llvm-dlltool.exe" "%USERPROFILE%\.cargo\bin\llvm-dlltool.exe" >nul
        )
    )
)
if not exist ".build-tools\gcc-lld-wrap.exe" (
    echo [0/5] Compiling .build-tools\gcc-lld-wrap.exe...
    rustc -O "scripts\gcc-lld-wrap.rs" -o ".build-tools\gcc-lld-wrap.exe"
    if !errorlevel! neq 0 (
        echo [ERROR] Failed to compile scripts\gcc-lld-wrap.rs
        exit /b 1
    )
)

echo [1/5] Running unit tests (cargo test)...
cargo test
if !errorlevel! neq 0 (
    echo [ERROR] cargo test failed with code !errorlevel!! Aborting update.
    exit /b 1
)

echo.
echo [2/5] Building release executable (cargo build --release)...
cargo build --release
if !errorlevel! neq 0 (
    echo [ERROR] cargo build --release failed with code !errorlevel!! Aborting update.
    exit /b 1
)

set "SRC_EXE=target\x86_64-pc-windows-gnu\release\bacode-studio.exe"
if not exist "%SRC_EXE%" (
    echo [ERROR] Release binary not found at %SRC_EXE%
    exit /b 1
)

echo.
echo [3/5] Closing any running bacode-studio.exe...
tasklist /FI "IMAGENAME eq bacode-studio.exe" 2>nul | find /I "bacode-studio.exe" >nul
if !errorlevel! equ 0 (
    taskkill /IM bacode-studio.exe /F >nul 2>&1
    timeout /t 1 /nobreak >nul
)

echo.
echo [4/5] Updating root and dist executables...
if not exist "dist" mkdir "dist"
copy /Y "%SRC_EXE%" "bacode-studio.exe" >nul
if !errorlevel! neq 0 (
    echo [ERROR] Failed to copy to bacode-studio.exe
    exit /b 1
)
copy /Y "%SRC_EXE%" "dist\bacode-studio.exe" >nul
if !errorlevel! neq 0 (
    echo [ERROR] Failed to copy to dist\bacode-studio.exe
    exit /b 1
)
if exist "WebView2Loader.dll" (
    copy /Y "WebView2Loader.dll" "dist\WebView2Loader.dll" >nul
)
if exist "assets\logos" (
    if not exist "dist\assets\logos" mkdir "dist\assets\logos"
    xcopy /Y /Q "assets\logos\*.svg" "dist\assets\logos\" >nul
)
if exist "assets\fonts" (
    if not exist "dist\assets\fonts" mkdir "dist\assets\fonts"
    xcopy /Y /Q "assets\fonts\*.*" "dist\assets\fonts\" >nul
)
if exist "context-menu.bat" (
    copy /Y "context-menu.bat" "dist\context-menu.bat" >nul
)

echo.
echo [5/5] Running self-test on updated bacode-studio.exe...
.\bacode-studio.exe --self-test
if !errorlevel! neq 0 (
    echo [ERROR] bacode-studio.exe --self-test failed with code !errorlevel!!
    exit /b 1
)

echo.
echo ==================================================
echo  UPDATE COMPLETE: bacode-studio.exe + dist\ ready
echo ==================================================
if /I "%~1"=="--pause" pause
exit /b 0
