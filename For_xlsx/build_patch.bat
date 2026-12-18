@echo off
setlocal
chcp 65001 >nul
set "translation_source="
set "scr_args=--scr scr.txt"
set "page_args=--page-breaks page_breaks.txt"
:args
if "%~1"=="" goto :build
if /I "%~1"=="--no-scr" (
    set "scr_args="
) else if /I "%~1"=="--no-page-breaks" (
    set "page_args="
) else (
    if defined translation_source goto :usage
    set "argument=%~1"
    call :set_source
    if errorlevel 1 goto :usage
    set "translation_source=%~f1"
)
shift /1
goto :args

:build
if not defined translation_source set "translation_source=%~dp0h2o_full_ruf"
pushd "%~dp0" || exit /b 1

for %%I in ("%translation_source%") do if /I "%%~xI"==".xlsx" (
    echo Preparing XLSX translation table...
    python ru_f_translate.py "%translation_source%" -o h2o_ruf.xlsx
    if errorlevel 1 goto :failed
    set "translation_source=h2o_ruf.xlsx"
)

echo.
echo [1/2] Patching Ethornell scripts...
python ethornell_tool.py insertlocal h2o_der "%translation_source%" h2o_OUT sjis_ext.bin --wrapper monospace --line-width 50 %scr_args% %page_args%
if errorlevel 1 goto :failed

echo.
echo [2/2] Patching choices...
if exist choices.md (
    python choices_tool.py insert h2o_OUT h2o_OUT choices.md
    if errorlevel 1 goto :failed
) else (
    echo [Notice] choices.md not found, skipping choices patching.
)

echo.
echo Done! All scripts successfully patched.
popd
pause
exit /b 0

:failed
echo Build failed.
popd
pause
exit /b 1

:set_source
if "%argument:~0,2%"=="--" exit /b 1
exit /b 0

:usage
echo Usage: build_patch.bat [table] [--no-scr] [--no-page-breaks]
exit /b 2
