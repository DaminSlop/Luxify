@echo off
set "DEST=%LOCALAPPDATA%\Programs\Luxify"
taskkill /im luxify.exe /f >nul 2>&1
if exist "%DEST%" rmdir /s /q "%DEST%"
del "%APPDATA%\Microsoft\Windows\Start Menu\Programs\Luxify.lnk" >nul 2>&1
echo Luxify was removed. Your library and settings are kept in %LOCALAPPDATA%\Luxify and %APPDATA%\Luxify; delete those folders to remove them too.
pause
