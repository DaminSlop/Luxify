@echo off
rem One double-click: installs the build tools if needed, builds Luxify, and makes dist\Luxify-Setup.exe
rem (the single file your users run to install Luxify).
cd /d "%~dp0.."
if not exist C:\msys64\usr\bin\bash.exe (
  echo Installing MSYS2 ...
  winget install --id MSYS2.MSYS2 -e --silent --accept-package-agreements --accept-source-agreements
)
if not exist "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" if not exist "%ProgramFiles%\Inno Setup 6\ISCC.exe" if not exist "%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe" (
  echo Installing Inno Setup ...
  winget install --id JRSoftware.InnoSetup -e --silent --accept-package-agreements --accept-source-agreements
)
if not exist C:\msys64\usr\bin\bash.exe (
  echo MSYS2 could not be installed automatically. Install it from https://www.msys2.org and run this again.
  pause
  exit /b 1
)
set MSYSTEM=UCRT64
set CHERE_INVOKING=1
C:\msys64\usr\bin\bash.exe -lc "./windows/build-windows.sh"
echo.
if exist dist\Luxify-Setup.exe (echo DONE: dist\Luxify-Setup.exe is the file to give to people.) else (echo The installer was not made. Send me luxify-windows-build.log)
pause
