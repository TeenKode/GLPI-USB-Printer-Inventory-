@echo off
setlocal EnableExtensions DisableDelayedExpansion
rem Local preflight only. Never send inventory, display credentials or modify registry.
set "ROOT="
set "COUNT=0"
if defined ProgramW6432 call :candidate "%ProgramW6432%\GLPI-Agent"
if defined ProgramFiles call :candidate "%ProgramFiles%\GLPI-Agent"
if defined ProgramFiles(x86) call :candidate "%ProgramFiles(x86)%\GLPI-Agent"
if not "%COUNT%"=="1" (
    echo INJECTOR_PREFLIGHT=FAILED
    echo INJECTOR_CANDIDATES=%COUNT%
    exit /b 2
)
echo INJECTOR_FOUND=YES
rem Check both registry views without printing any configured URL or secret.
set "REG32=NO"
set "REG64=NO"
reg query "HKLM\SOFTWARE\GLPI-Agent" /v server /reg:32 >nul 2>&1
if not errorlevel 1 set "REG32=YES"
reg query "HKLM\SOFTWARE\GLPI-Agent" /v server /reg:64 >nul 2>&1
if not errorlevel 1 set "REG64=YES"
echo SERVER_VALUE_32=%REG32%
echo SERVER_VALUE_64=%REG64%
if "%REG32%%REG64%"=="NONO" (
    echo INJECTOR_PREFLIGHT=NO_REGISTRY_TARGET
    exit /b 2
)
rem --help is local and does not submit inventory. Do not pass --url or --file.
call "%ROOT%\glpi-injector.bat" --help >nul 2>&1
if errorlevel 1 (
    echo INJECTOR_HELP=FAILED
    exit /b 2
)
echo INJECTOR_HELP=OK
echo INJECTOR_PREFLIGHT=OK
echo GLPI_EXPORT=DISABLED
exit /b 0

:candidate
if /i "%~1"=="%ROOT%" exit /b 0
if not exist "%~1\glpi-injector.bat" exit /b 0
set /a COUNT+=1 >nul
if "%COUNT%"=="1" set "ROOT=%~1"
exit /b 0
