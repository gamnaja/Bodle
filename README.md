# Bodle — a simple video and music player

[한국어](README.ko.md)

Bodle is a small Windows player for videos and music. Drop a file on it, or set it as your default app, and it plays.

![Bodle](docs/screenshot-en.png)

- **Plays almost anything**: MKV, MP4, AVI, WebM, MP3, FLAC and more, through the [mpv](https://mpv.io) engine.
- **Subtitles**: picks up subtitles next to the video, adds a subtitle file in two clicks, and can reload a garbled Korean subtitle as CP949. Subtitle and audio timing can be nudged earlier or later.
- **Remembers where you stopped**, and keeps a playlist of the files you drop.
- **Korean / English**: follows your Windows language; you can change it from the right-click menu.

## Download

### [⬇ Download Bodle-win-x64.zip](https://github.com/gamnaja/Bodle/releases/latest/download/Bodle-win-x64.zip)

Works on Windows 10 and 11 (64-bit).

> The green **Code → Download ZIP** button on this page gives you the source code, not the app. You don't need it to use Bodle.

## Install

1. Unzip the downloaded file (right-click → **Extract All**).
2. Run `Bodle.exe` from the extracted folder.
   The app is not code-signed, so Windows SmartScreen may say "Windows protected your PC". Click **More info → Run anyway**.
3. In the install window, check the folder and the shortcut boxes, then click **Install**.
   The default folder, `C:\Program Files\Bodle`, needs administrator approval. A folder you own, such as one in your user folder, installs without it.

After that, start Bodle from the desktop or the Start menu. You can delete the downloaded zip and folder.

## Using it

- Drag a video or music file onto the window, or click **Open file**.
- Right-click the video for the menu: next/previous file, speed, screenshot (F12, saved to `Pictures\Bodle`), mute, window size, full screen, playlist and language.
- The **Subs** and **Audio** buttons on the bar pick tracks, add subtitle or audio files and adjust timing.

### Make Bodle your default player

Right-click in Bodle and choose **Default app settings…**, or open **Settings → Apps → Default apps**, find Bodle, and set it for the file types you want. Windows asks you to make this choice yourself; apps can't change it for you.

### What won't play

Copy-protected (DRM) media, such as purchased streaming videos or protected Blu-ray discs, can't be played.

## Uninstall

Open **Settings → Apps → Installed apps**, find Bodle and choose **Uninstall**.
Bodle asks whether to delete your settings and playback history too (`%LOCALAPPDATA%\Bodle`). Screenshots in `Pictures\Bodle` are always kept.

## For advanced users

### Check the download

Each release has a `SHA256SUMS.txt`. In PowerShell, in the folder with the zip, run this and compare the result with that file:

```powershell
Get-FileHash .\Bodle-win-x64.zip
```

### Build from source

Needs [Rust](https://rustup.rs) (stable, MSVC toolchain). No other crates are used.

```powershell
.\fetch-engine.ps1   # downloads the pinned libmpv build into vendor\ and checks its hash
.\build.ps1          # dist\: Bodle.exe, libmpv-2.dll, LICENSE, NOTICE.txt
.\test.ps1           # tests
.\package.ps1        # out\release: Bodle-win-x64.zip + SHA256SUMS.txt
```

A built `Bodle.exe` shows the install window when started outside an installed copy. Set `BODLE_NO_INSTALL=1` to play from the build folder instead.

## License

[GPL-3.0-or-later](LICENSE) © 2026 gamnaja.
Bodle uses libmpv from the Windows builds that mpv.io links to (mpv-winbuild-cmake); mpv, FFmpeg and the other libraries in it keep their own licenses. Versions and source links are in [NOTICE.txt](NOTICE.txt).
