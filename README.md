<p align="center"><img src="windows/assets/icon.png" width="112" alt=""></p>
<h1 align="center">Icetify</h1>
<p align="center">A music player with a liquid glass look, for Windows and Android.</p>

![Icetify on Windows, playing a song from a playlist](docs/windows.png)

## Features

- Search and play songs from YouTube without an account
- Synced lyrics in five animated styles: Glow, Bounce, Wave, Rise and Typewriter
- Playlists, favorites, recently played, a queue and a sleep timer
- Import public Spotify and YouTube playlists by link
- **Android only:** home screen widgets, and casting to Google Cast and DLNA devices

## Download

Get the newest version from [Releases](https://github.com/cloxyowo/icetify/releases).

| System | File | Needs |
|---|---|---|
| Windows | `Icetify-<version>-Setup.exe` | 64-bit Windows 10 (1809) or newer |
| Android | `Icetify-<version>.apk` | Android 10 or newer |

The Windows installer isn't signed, so SmartScreen may warn about it. `SHA256SUMS.txt` lets you check that a download is
complete and unchanged. If you still have the older Electron version, uninstall it first; your library stays.

## What's in this repo

| Folder | What it is |
|---|---|
| [`android/`](android) | The Android app: Kotlin, Jetpack Compose, Media3 |
| [`windows/`](windows) | The Windows app: Rust, drawn with Skia on Direct3D 12 |
| [`windows-electron/`](windows-electron) | The older Windows app, made with Electron |

## Build it yourself

### Windows

You need [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```powershell
cd windows
cargo run --release
```

To play songs, put [`yt-dlp.exe`](https://github.com/yt-dlp/yt-dlp/releases) and
[`deno.exe`](https://github.com/denoland/deno/releases) into a `bin` folder next to `icetify.exe`, which is
`windows/target/release/bin`.

Run the tests with `cargo test`. The behaviour checks also need [Node](https://nodejs.org), and play whole scripts in hidden
windows:

```powershell
cargo build --release --features driver
node tests/check.js
```

For the installer, put the two programs into `windows/ship/bin`, run `./ship.ps1` after a normal release build, then run
`iscc /DVersion=0.13.0 installer.iss` with [Inno Setup](https://jrsoftware.org/isinfo.php).

### Android

Open `android/` in Android Studio, or run Gradle 9.6 with Java 17:

```sh
gradle -p android assembleDebug
```

Showing songs on Discord is off unless you add Discord's SDK, which may not be redistributed; see
[`android/app/libs/README.txt`](android/app/libs/README.txt).

## Making a release

1. Raise the version in `windows/Cargo.toml` and `android/app/build.gradle.kts`, and raise `versionCode` there by one.
2. Push a tag with that version, such as `v0.13.0`.
3. GitHub builds both apps and prepares a draft release. Check it, then publish it.

The `SIGNING_KEY` repository secret must hold the Android signing key: a keystore in base64, with the alias
`androiddebugkey` and the password `android`. Keep a private copy, because updates only install over versions signed with the
same key.

## Privacy

Icetify has no accounts or tracking, and your library stays on your device. The app talks to YouTube for search and songs, to
[LRCLIB](https://lrclib.net) for lyrics, and to Spotify when you import one of its playlists. On Windows it also asks GitHub
for yt-dlp updates.

## Credits

[yt-dlp](https://github.com/yt-dlp/yt-dlp), [Deno](https://github.com/denoland/deno),
[NewPipeExtractor](https://github.com/TeamNewPipe/NewPipeExtractor), [LRCLIB](https://lrclib.net),
[Skia](https://skia.org) with [rust-skia](https://github.com/rust-skia/rust-skia), and
[Media3](https://github.com/androidx/media).

## License

[GPL-3.0-or-later](LICENSE). Icetify is not made, endorsed or supported by YouTube, Google, Spotify or Discord. Follow the
terms of the services you use it with and the law where you live.
