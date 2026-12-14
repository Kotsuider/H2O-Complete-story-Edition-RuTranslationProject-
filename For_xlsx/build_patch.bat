@echo off
setlocal
chcp 65001 >nul
set "translation_source=%~dp0h2o_full_ruf"
if not "%~1"=="" set "translation_source=%~f1"
pushd "%~dp0" || exit /b 1

for %%I in ("%translation_source%") do if /I "%%~xI"==".xlsx" (
    echo Preparing XLSX translation table...
    python ru_f_translate.py "%translation_source%" -o h2o_ruf.xlsx
    if errorlevel 1 goto :failed
    set "translation_source=h2o_ruf.xlsx"
)

echo.
echo [1/2] Patching Ethornell scripts...
python ethornell_tool.py insertlocal h2o_der "%translation_source%" h2o_OUT sjis_ext.bin --wrapper monospace --line-width 50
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