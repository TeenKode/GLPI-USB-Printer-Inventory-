@echo off
setlocal EnableExtensions DisableDelayedExpansion
rem Default is read-only; native import requires explicit --inject-glpi URL.
set "MODE=--managed-collect"
if /i "%~1"=="--inject-glpi" goto inject_mode
if not "%~2"=="" goto invalid_mode
if "%~1"=="" goto select_platform
if /i not "%~1"=="--preview-glpi" goto invalid_mode
set "MODE=--preview-glpi"
goto select_platform
:inject_mode
if "%~2"=="" goto invalid_mode
if not "%~3"=="" goto invalid_mode
set "MODE=--inject-glpi"
:select_platform
set "BUILD="
set "PRODUCT="
for /f "tokens=3" %%B in ('reg query "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion" /v CurrentBuildNumber 2^>nul') do set "BUILD=%%B"
for /f "tokens=3" %%P in ('reg query "HKLM\SYSTEM\CurrentControlSet\Control\ProductOptions" /v ProductType 2^>nul') do set "PRODUCT=%%P"
if /i not "%PRODUCT%"=="WinNT" goto unsupported
if not defined BUILD goto unsupported
rem Limit accepted build to 4-6 decimal digits before numeric comparison.
echo(%BUILD%|findstr /r /x "[0-9][0-9][0-9][0-9][0-9]*" >nul
if errorlevel 1 goto unsupported
if not "%BUILD:~6%"=="" goto unsupported
set "FAMILY="
if "%BUILD%"=="7601" set "FAMILY=windows7"
if %BUILD% GEQ 10240 set "FAMILY=windows10-11"
if not defined FAMILY goto unsupported
set "CPU=%PROCESSOR_ARCHITECTURE%"
if defined PROCESSOR_ARCHITEW6432 set "CPU=%PROCESSOR_ARCHITEW6432%"
set "ARCH="
if /i "%CPU%"=="AMD64" set "ARCH=x64"
if /i "%CPU%"=="x86" set "ARCH=x86"
if not defined ARCH goto unsupported
set "EXE=%~dp0collector-%FAMILY%-%ARCH%.exe"
if not exist "%EXE%" (
    >&2 echo ERROR=Missing collector for selected Windows family and architecture
    exit /b 2
)
if "%MODE%"=="--inject-glpi" goto send
"%EXE%" %MODE%
exit /b %ERRORLEVEL%
:send
"%EXE%" --inject-glpi "%~2"
exit /b %ERRORLEVEL%

:unsupported
>&2 echo ERROR=Unsupported Windows version or processor architecture
exit /b 2

:invalid_mode
>&2 echo ERROR=Unsupported Deploy mode
exit /b 2
