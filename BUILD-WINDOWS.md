# Luxify for Windows

An `.exe` can only be built on Windows (or on GitHub's Windows servers). Two ways:

## What your users get
One file, **`Luxify-Setup.exe`**. They double-click it, press Next, and Luxify is installed with a Start menu entry. Uninstall is in Windows Settings > Apps.

## Making that file
## A) On your own Windows PC (about 20 minutes, mostly downloads)
1. Unzip this project, open the `windows` folder and double-click **`build-windows.bat`**. It installs MSYS2 and Inno Setup for you (via winget) and builds everything.
4. When it finishes you get, in the `dist` folder:
   - `Luxify-windows-portable.zip` : unzip anywhere, run `Luxify\bin\luxify.exe`
   - `Luxify-Setup.exe` : **the one file to share**
2. If anything fails, send me `luxify-windows-build.log` (next to the .bat's parent folder).

## B) Without installing anything: GitHub builds it for you
1. Create a free GitHub repository and upload this project (keep the `.github` folder).
2. Open the **Actions** tab, choose **Windows build**, press **Run workflow**.
3. When it is green, open the run and download the **Luxify-windows** artifact: it contains `Luxify-Setup.exe`, the portable ZIP and the build log.
4. To give people a download link: create a tag like `v1.0.0` on GitHub. The action then publishes `Luxify-Setup.exe` on the repository's **Releases** page, and you share that link.

## Notes
- Discord Rich Presence, global shortcuts, themes, lyrics, Audius matching and the visualizer work on Windows.
- The YouTube player is **not** in the Windows build yet (it needs WebView2 instead of WebKitGTK), so YouTube-imported songs show as unplayable there.
- Settings live in `%APPDATA%\Luxify`, the library and log in `%LOCALAPPDATA%\Luxify`.
- Windows SmartScreen may warn about an unsigned installer ("More info" > "Run anyway"). Signing needs a paid certificate.
- `luxify --play-pause` etc. work on Windows too (the control channel is a loopback port, 127.0.0.1:47631).
