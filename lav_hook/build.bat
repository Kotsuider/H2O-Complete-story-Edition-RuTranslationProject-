@echo off
chcp 65001 >nul
cd /d "%~dp0"

set PATH=C:\msys64\mingw32\bin;%PATH%
gcc.exe -O2 -shared -s -Wall -Wextra -o "..\bgi_lav_hook.dll" bgi_lav_hook.c -lole32 -lstrmiids -luuid
if %ERRORLEVEL% equ 0 (
    echo [OK] Built ..\bgi_lav_hook.dll
) else (
    echo [ERROR] Build failed
)
