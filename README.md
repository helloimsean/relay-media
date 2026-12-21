# Relay Media

[![CI](https://github.com/helloimsean/relay-media/actions/workflows/ci.yml/badge.svg)](https://github.com/helloimsean/relay-media/actions/workflows/ci.yml) [![License: MIT](https://img.shields.io/badge/license-MIT-orange.svg)](LICENSE)

Download media from a link, convert local files in batches, and keep track of both in one queue. Relay is a native Rust desktop app built with [egui](https://github.com/emilk/egui), eframe and Tokio. It runs [yt-dlp](https://github.com/yt-dlp/yt-dlp) and [FFmpeg](https://ffmpeg.org/) as separate processes.

## Windows portable download

**[Download Relay Media for Windows x64](https://github.com/helloimsean/relay-media/releases/latest/download/Relay-Media-Windows-x64.zip)** · [Release notes and checksums](https://github.com/helloimsean/relay-media/releases/latest)

1. Right-click the ZIP and choose **Extract All**.
2. Open the extracted folder and double-click **relay-media.exe**.

Keep the files together in a writable folder. The ZIP includes yt-dlp, FFmpeg, FFprobe and their runtime libraries. No compiler or installer is needed. This build is unsigned. Settings and history still live in your Windows profile.

Starting with v0.2.1, open Relay once to add **Relay Media** to Windows Search. After that, press the Windows key, type **Relay Media**, and press Enter. If you move the folder, open the executable there once to refresh the shortcut.

### App updates

On startup, Relay checks the latest stable GitHub release in the background. It downloads only the app executable and verifies its SHA-256 against the GitHub release metadata. It waits until there are no active or queued downloads or conversions, including paused queues. A 10-second countdown lets you choose **Later** to postpone until the next launch. Starting new work resets the countdown.

After a successful update, Relay closes even if close-to-tray is enabled. Reopen it from Windows Search. The previous executable is kept as `relay-media.exe.relay-backup`. You can turn off **Automatically update Relay on launch** in Settings. The v0.2.0 build requires one manual upgrade.

## Optional Windows setup from source

**[Download the source ZIP](https://github.com/helloimsean/relay-media/archive/refs/heads/main.zip)** if you want to compile Relay yourself on a 64-bit Intel or AMD PC running Windows 10 or 11.

1. Right-click the ZIP and choose **Extract All**. Put the folder somewhere you want to keep it, such as Documents.
2. Open the extracted folder and double-click **Setup.bat**. Windows may hide the extension and show **Setup** with the type **Windows Batch File**.
3. If setup lists missing tools, review the list. Type **Y** and press **Enter** to install them and accept their package agreements. Windows may ask for administrator approval for Microsoft's build tools.
4. Leave the window open while Relay builds. When it finishes, Relay opens and a **Relay Media** shortcut appears on your desktop.

Use the shortcut next time. Keep the extracted folder in place because the shortcut points to `dist\relay-media.exe` inside it. If shortcut creation fails, open that file directly.

The first build needs internet access and several GB of free space. Setup uses [WinGet](https://learn.microsoft.com/windows/package-manager/winget/) for missing prerequisites. If Microsoft Store opens, install or update **App Installer**, then run **Setup.bat** again. If a restart is requested, restart first. If setup stops, the window stays open so you can copy the error.

![Relay Media showing a sample download in the Ember theme](docs/download.png)

*Windows desktop preview with sample transfer data.*

## What you can do

- **Download** video or audio with a resolution ceiling or audio bitrate. Preview the title, thumbnail, duration, creator and estimated source size when available.
- **Convert** dropped files or a multi-file selection. Pick a format and preset once for the batch. Set a per-file size limit for MP4, MKV or MOV.
- **Manage the queue** while a job runs. Move waiting jobs up, remove them, cancel the active job or pause before the next one starts. Unfinished jobs return on restart.
- **Find results** in History. Open a file or its folder, inspect a failure, or clear the list without deleting media.
- **Customize** five themes, compact spacing and animation. Windows also supports launch at sign-in, close to tray and notifications.

<details>
<summary>See batch conversion and file size controls</summary>

![Three files selected for conversion with a 25 MB limit](docs/convert.png)

</details>

## Build from source

Setup compiles the app locally. For a manual build, follow these steps instead.

1. Install [stable Rust and Cargo](https://rustup.rs/). On Windows, use the MSVC toolchain with Visual Studio C++ Build Tools and a Windows SDK.
2. Install [yt-dlp](https://github.com/yt-dlp/yt-dlp#installation) and [FFmpeg with FFprobe](https://ffmpeg.org/download.html). Put the executables on PATH. Use a build with H.264, VP9, AAC, Opus, MP3 and WebP support for the full format list.
3. Clone and run Relay.

```sh
git clone https://github.com/helloimsean/relay-media.git
cd relay-media
cargo run --release --locked
```

The Windows executable is `target\release\relay-media.exe`. Relay checks its own directory for media tools before searching PATH. Use a trusted directory. Confirm the detected versions under **Settings → Media tools**.

For diagnostics, run `.\Setup.bat --check` in PowerShell to check prerequisites without installing or building. Use `.\Setup.bat --build-only` to build into `dist` without installing tools, creating a shortcut or launching Relay.

## Formats

| Output | Download | Convert |
| --- | --- | --- |
| Video | MP4, MKV, WebM, MOV | MP4, MKV, WebM, MOV |
| Audio | MP3, M4A, WAV, FLAC | MP3, M4A, WAV, FLAC |
| Image | — | PNG, JPG, WebP, GIF |

**Size limits** use two-pass H.264 encoding with AAC audio and require a known duration. Relay checks the final byte count before saving. If the requested limit is too small, choose a larger one. Conversions create `name-converted.ext` and leave existing files untouched.

**Progress** can restart when yt-dlp switches from video to audio. Cancelling a download can leave a resumable partial file. Interrupted conversions restart from the beginning. One job runs at a time.

## Downloads and cropping

For **TikTok slideshows**, select the photos you want and choose JPG, PNG or WebP. Relay saves them in a folder using their original slide numbers. Select **Include MP3** to save the soundtrack separately when available.

Turn on **Timestamp** for a partial download. Enter seconds, MM:SS or HH:MM:SS. Leave Start blank to begin at zero or End blank to continue to the end.

In **Cropper**, open or drop a file. Drag a corner or edge to resize the crop and drag inside it to reposition it. Press **Space** or click **Play** to watch with sound while you adjust the crop. Drag the seek bar or filmstrip to jump through the video. Mute and volume only affect the preview. The crop applies to the whole video. **Save crop** queues a PNG or MP4 beside the original.

## Privacy and updates

The preview lookup contacts the source before you start downloading. Use media you have permission to download and process.

Relay stores preferences in `settings.json` and pending jobs and up to 200 recent results in `jobs.json` under the platform's RelayMedia configuration directory. On Windows this is `%APPDATA%\RelayMedia`. Pending jobs contain plaintext URLs and file paths. Keep these files private and run one instance at a time.

The **Media tools** update button runs `yt-dlp -U` and refreshes both tool versions. Automatic yt-dlp updates are opt-in. Package-managed installations may need their package manager. Update FFmpeg separately.

## Development

See [Contributing](CONTRIBUTING.md) for checks and integration tests. See [Security](SECURITY.md) for trust boundaries and private reporting.

## License

Relay Media is available under the [MIT License](LICENSE). yt-dlp and FFmpeg are separately distributed projects with their own licenses.
