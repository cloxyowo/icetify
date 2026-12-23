# icetify

music player for windows and android. looks like glass, plays stuff from youtube, no account needed.

![icetify playing a playlist](docs/main.png)

it does lyrics too. they follow the song, and there are a few animations to pick from

![lyrics](docs/lyrics.png)

other things it does:

- playlists, favorites, queue, sleep timer. drag songs to reorder them
- a home page with mixes made for you, and songs you might like
- play one song and it keeps going with stuff you'd probably like. it learns from what you play, skip and heart. got a bad
  one? hit "not for me" and it's gone. you can turn it off too
- an equalizer with presets like bass boost, or set it yourself
- loud songs get turned down so everything is about the same volume
- saves your library to a file, so you can move it between your pc and phone
- tells you when there's a new version
- paste a spotify or youtube playlist link and it imports it (has to be public)
- shows what you're listening to on discord
- on android: downloading songs for offline, home screen widgets, and casting to your tv or speakers

## download

it's in [releases](https://github.com/cloxyowo/icetify/releases). `.exe` for windows 10/11, `.apk` for android 10 and up.

windows will probably complain that it doesn't know the app. that's because it isn't signed, click "more info" and then
"run anyway".

if you still have the old electron version, uninstall that first. your playlists stay.

## discord

on windows it's a switch in the settings. discord has to be running on the same pc.

on android it's "Discord status" in the player, and it also wants an application id. you can make one on
[discord.com/developers](https://discord.com/developers/applications).

## building

windows is rust, in `windows/`. you need [rust](https://rustup.rs) and the visual studio c++ build tools

```
cd windows
cargo run --release
```

it won't play anything until you put [yt-dlp.exe](https://github.com/yt-dlp/yt-dlp/releases) and
[deno.exe](https://github.com/denoland/deno/releases) in `windows/target/release/bin`.

android is kotlin, in `android/`. open it in android studio, or

```
gradle -p android assembleDebug
```

(gradle 9.6, java 17). on android, discord only works if you add their sdk yourself, see
[here](android/app/libs/README.txt).

`windows-electron/` is the old windows version, i'm just keeping it around.

there are tests: `cargo test`, and `node tests/check.js` which clicks through the real app. that one needs a build with
`--features driver`.

<details>
<summary>how to do a release (mostly so i don't forget)</summary>

bump the version in `windows/Cargo.toml` and `android/app/build.gradle.kts`, and `versionCode` in the second one. push a tag
like `v0.14.0`. github builds everything and makes a draft release, then just publish it.

needs the `SIGNING_KEY` secret: the android keystore in base64, alias `androiddebugkey`, password `android`. don't lose it or
updates won't install anymore.

</details>

## privacy

no accounts, no tracking, your library stays on your device. so does what it learns about your taste. it talks to youtube for the music, [lrclib](https://lrclib.net)
for lyrics, spotify when you import something from there, and github to look for new versions
(and to keep yt-dlp updated on windows). discord only if you turn it on.

## thanks

[yt-dlp](https://github.com/yt-dlp/yt-dlp), [NewPipeExtractor](https://github.com/TeamNewPipe/NewPipeExtractor),
[lrclib](https://lrclib.net), [skia](https://skia.org) + [rust-skia](https://github.com/rust-skia/rust-skia),
[deno](https://deno.com), [media3](https://github.com/androidx/media)

[GPL-3.0](LICENSE). not affiliated with youtube, google, spotify or discord.
