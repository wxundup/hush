# Hush

Hush cleans up voices on Windows. It cleans your microphone live, so Discord, games and OBS get a clear voice, and it cleans recordings you already have. Everything runs on your PC. Nothing is uploaded.

![The Files page, cleaning an interview](docs/files.png)

## What it does

**Recordings.** Drop in a voice message, podcast, lecture or video. Hush measures its noise, echo and level, picks the settings and starts cleaning. Press play and move any slider: you hear the change while the file plays. Save the result as WAV, MP3 or M4A.

**Your microphone.** Hush takes the mic you choose, removes noise, echo and hum, evens out the volume, improves the tone, and hands the result to other apps as a microphone of its own.

**Your voice.** Make it deeper or higher and still human, sing in tune, or put it on a phone line, a radio, in a hall or in a robot.

**Calls.** Use a soundboard, record what others hear, save the last 30 seconds, set push to talk, and run all of it from shortcuts or a Stream Deck.

![The Voice page, with the voice changer on](docs/voice.png)

## Install

**[Download Hush](https://github.com/wxundup/hush/releases/latest/download/Hush-Setup.exe)** and run it. You need 64-bit Windows 11. The link always gives the newest version.

The installer is not code signed, so Windows SmartScreen warns about it. Choose **More info**, then **Run anyway**. Each [release](https://github.com/wxundup/hush/releases) lists the installer's SHA-256, so you can check that your download is the same file. You can also [build it yourself](#build).

## Updates

Hush asks GitHub for the newest version when it starts and every six hours. When there is one, an **Update** button appears at the top. Press it, read what is new, and choose **Update and restart**. Your mic pauses for a few seconds, and your settings stay.

Hush only installs updates signed with its own key. To stop it from looking, switch off **Look for updates by itself** in **Settings**. Version 0.1.0 has no updates, so install 0.2.0 over it once.

## Clean a recording

1. Open **Files** and drop in one or more files. Hush opens MP3, WAV, OGG, OPUS, FLAC, M4A, AAC, AIFF, MP4, MOV, MKV and WEBM, up to 4 hours each.
2. Press **Play**, and switch between **Original** and **Clean** to compare.
3. Change what you like. Each file has its own settings, and they never touch your microphone.
4. Press **Save**, or **Save all** to put every cleaned file in one folder.

Your original file is never changed. The result is one channel (mono) at 48 kHz. For a video, Hush saves the sound only.

On a 16-thread PC, a 5 minute recording takes about 25 seconds in **Best** quality. After that, changing the level, tone or voice takes about 4 seconds, because Hush keeps the result of the noise removal. While a file is in the list it needs about 35 MB of free disk space per minute, which Hush gives back when you close it.

## Clean your microphone

1. Open **Voice** and pick your microphone at the top left.
2. Press **Set up** to add the Hush microphone to Windows. If you already use VB-CABLE, Hush can send your voice there instead.
3. Press **Tune to my mic** and follow the two steps. It takes about 15 seconds.
4. In Discord, OBS or your game, pick **Microphone (Hush)** and switch off that app's own noise suppression.

Every feature has an on/off switch and an amount in the list, and all of its settings on the right. Ctrl+F finds a setting by everyday words, Ctrl+Z undoes, and double-clicking a slider resets it.

**Settings** has the shortcuts, push to talk and **Add to Stream Deck**, which needs Stream Deck 7.1 or newer. Recordings go to the Hush folder in your Music folder.

## Build

You need Windows 11, Rust, Node, CMake and the Visual Studio C++ build tools.

```
npm install
npx tauri dev
npx tauri build
cargo test --release
```

`npx tauri build` puts the installer in `target/release/bundle/nsis/`.

To try the engine without opening the app or any sound device:

```
cargo run --release -p hush-engine --bin hush-render -- file in.mp3 out.wav
cargo run --release -p hush-engine --bin hush-render -- out-folder studio voice.wav
```

The first cleans a file the way the Files page does. The second runs a preset over WAV files the way the live mic does.

To run a test copy next to the real one, set `HUSH_DATA` to a folder. Give it a microphone in that folder's `settings.json` first, or it opens the default one.

## Release a new version

1. Raise `version` in `src-tauri/Cargo.toml`, and add a section for it at the top of `CHANGELOG.md`.
2. Run `npm run release`. It builds and signs the installer in `target/release/release/`. Try it.
3. Commit, then run `npm run release -- --publish`. It builds again, pushes, and creates the GitHub release. Every installed Hush offers it within six hours.

The signing key is `~/.tauri/hush.key`, or the file named in `HUSH_KEY`. It is not in this repository. Keep a copy somewhere safe: installed copies of Hush accept updates from this key only.

After adding or updating packages, refresh the license texts with `python scripts/licenses.py`, which explains itself at the top.

## How it works

| Folder | What it holds |
| --- | --- |
| `engine/` | Audio processing, file cleaning, device handling, tuning and the software USB microphone (Rust) |
| `src-tauri/` | Desktop app: saving, tray, shortcuts, driver setup |
| `streamdeck/` | Stream Deck plugin. `npm run streamdeck` packs it into `src-tauri/resources/` |
| `src/` | Interface (Svelte). `src/lib/schema.ts` describes every feature and setting |

Sound passes through in this order, in `engine/src/chain.rs`: distorted peaks, speaker echo, rumble, hum, room echo and noise, pops, voice focus, auto gain, tone, voice changer, compressor, loudness, effect, boost, limiter. On the live mic, soundboard sounds join after that, in `engine/src/board.rs`.

`engine/src/files.rs` splits that chain in two. The first half, up to noise removal, runs in 20 second pieces on several processor cores and is kept on disk. The second half runs from start to end in one go, so the level never jumps between pieces.

The Hush microphone is a USB microphone made of software. `engine/src/usbmic.rs` speaks the USB/IP protocol on this PC only, and the signed open source driver [usbip-win2](https://github.com/vadimgrn/usbip-win2) plugs it into Windows, which then uses its normal USB audio driver.

The Stream Deck plugin sends commands over the named pipe `hush-control`, which web pages and other computers cannot reach. `src-tauri/src/control.rs` lists the commands.

## Known limits

- The Hush microphone still uses the USB id 1209:0001, which is shared by test devices. If you have another device with that id, Windows can confuse the two.
- The app and its installer are not code signed.

## Included software

`THIRD-PARTY.md` lists the software included in Hush, and `THIRD-PARTY-LICENSES.txt` has the full license texts.
