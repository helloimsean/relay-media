# Relay Media

[![CI](https://github.com/helloimsean/relay-media/actions/workflows/ci.yml/badge.svg)](https://github.com/helloimsean/relay-media/actions/workflows/ci.yml) [![License: MIT](https://img.shields.io/badge/license-MIT-orange.svg)](LICENSE)

Download media from a link, convert local files in batches, and keep track of both in one queue. Relay is a native Rust desktop app built with [egui](https://github.com/emilk/egui), eframe and Tokio. It runs [yt-dlp](https://github.com/yt-dlp/yt-dlp) and [FFmpeg](https://ffmpeg.org/) as separate processes.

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

Windows is the primary development platform. The repository contains source code. Install the tools separately.

1. Install [stable Rust and Cargo](https://rustup.rs/). On Windows, use the MSVC toolchain with Visual Studio C++ Build Tools and a Windows SDK.
2. Install [yt-dlp](https://github.com/yt-dlp/yt-dlp#installation) and [FFmpeg with FFprobe](https://ffmpeg.org/download.html). Put the executables on PATH. Use a build with H.264, VP9, AAC, Opus, MP3 and WebP support for the full format list.
3. Clone and run Relay.

```sh
git clone https://github.com/helloimsean/relay-media.git
cd relay-media
cargo run --release --locked
```

The Windows executable is `target\release\relay-media.exe`. On macOS and Linux it is `target/release/relay-media`. Relay checks its own directory for media tools before searching PATH. Use a trusted directory. Confirm the detected versions under **Settings → Media tools**.

On Linux, install your distribution's Wayland, X11, xkbcommon and OpenGL development packages and use a desktop with a working file picker portal. On macOS, install the Xcode Command Line Tools. The Windows integrations are excluded from both builds.

## Formats

| Output | Download | Convert |
| --- | --- | --- |
| Video | MP4, MKV, WebM, MOV | MP4, MKV, WebM, MOV |
| Audio | MP3, M4A, WAV, FLAC | MP3, M4A, WAV, FLAC |
| Image | — | PNG, JPG, WebP, GIF |

**Size limits** use two-pass H.264 encoding with AAC audio and require a known duration. Relay checks the final byte count before saving. If the requested limit is too small, choose a larger one. Conversions create `name-converted.ext` and leave existing files untouched.

**Progress** can restart when yt-dlp switches from video to audio. Cancelling a download can leave a resumable partial file. Interrupted conversions restart from the beginning. One job runs at a time.

## Privacy and updates

A valid URL triggers a preview lookup after a short delay. The source can receive a request before you start downloading. Use media you have permission to download and process.

Relay stores preferences in `settings.json` and pending jobs and up to 200 recent results in `jobs.json` under the platform's RelayMedia configuration directory. On Windows this is `%APPDATA%\RelayMedia`. Pending jobs contain plaintext URLs and file paths. Keep these files private and run one instance at a time.

**Check for updates** runs `yt-dlp -U` and refreshes both tool versions. Automatic yt-dlp updates are opt-in. Package-managed installations may need their package manager. Update FFmpeg separately.

## Development

See [Contributing](CONTRIBUTING.md) for checks and integration tests. See [Security](SECURITY.md) for trust boundaries and private reporting.

## License

Relay Media is available under the [MIT License](LICENSE). yt-dlp and FFmpeg are separately distributed projects with their own licenses.
