@echo off
setlocal
title Installing Luxify
cd /d "%~dp0"
echo ============================================================
echo  Luxify installer for Windows
echo  This downloads the build tools once and builds Luxify on your
echo  PC (about 20-30 minutes the first time). Keep this window open.
echo ============================================================
echo.
where winget >nul 2>&1
if errorlevel 1 (
  echo Windows Package Manager (winget) was not found. Update "App Installer" in the Microsoft Store, then run this again.
  pause & exit /b 1
)
if not exist C:\msys64\usr\bin\bash.exe (
  echo [1/4] Installing MSYS2 ...
  winget install --id MSYS2.MSYS2 -e --silent --accept-package-agreements --accept-source-agreements
)
if not exist C:\msys64\usr\bin\bash.exe (
  echo MSYS2 could not be installed. Install it from https://www.msys2.org and run this again.
  pause & exit /b 1
)
echo [2/4] Building Luxify ...
set MSYSTEM=UCRT64
set CHERE_INVOKING=1
set LUXIFY_NO_INSTALLER=1
C:\msys64\usr\bin\bash.exe -lc "./windows/build-windows.sh"
if not exist "dist\windows\Luxify\bin\luxify.exe" (
  echo.
  echo The build failed. Send the file luxify-windows-build.log to the developer.
  pause & exit /b 1
)
echo [3/4] Installing ...
set "DEST=%LOCALAPPDATA%\Programs\Luxify"
if exist "%DEST%" rmdir /s /q "%DEST%"
xcopy /e /i /y /q "dist\windows\Luxify" "%DEST%" >nul
copy /y "Uninstall-Luxify.bat" "%DEST%\Uninstall-Luxify.bat" >nul
echo [4/4] Adding Luxify to the Start menu ...
powershell -NoProfile -ExecutionPolicy Bypass -Command "$s=(New-Object -ComObject WScript.Shell).CreateShortcut([Environment]::GetFolderPath('Programs')+'\Luxify.lnk'); $s.TargetPath='%DEST%\bin\luxify.exe'; $s.WorkingDirectory='%DEST%\bin'; $s.Save()"
echo.
echo Done! Open the Start menu and search for "Luxify".
start "" "%DEST%\bin\luxify.exe"
pause
