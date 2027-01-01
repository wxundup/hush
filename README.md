# Hush

Hush makes a cheap microphone and a cheap webcam look and sound good on Windows. It cleans both live, so OBS, Discord and games get a clear voice and a clean picture, and it cleans recordings you already have. Everything runs on your PC. Nothing is uploaded.

![The Files page, cleaning a recording](docs/files.png)

## What it does

**Recordings.** Drop in a voice message, podcast, lecture or video. Hush measures its noise, echo and level, picks the settings and starts cleaning. Press play and move any slider: you hear the change while the file plays. Save the result as WAV, MP3 or M4A.

**Your microphone.** Hush takes the mic you choose, removes noise, echo and hum, evens out the volume, improves the tone, and hands the result to other apps as a microphone of its own.

**Your webcam.** Hush takes a 480p to 4K webcam, removes the grain, fixes light and color, blurs the room by distance the way a fast lens does, and hands the picture to other apps as Hush Camera.

**Your voice.** Make it deeper or higher and still human, sing in tune, or put it on a phone line, a radio, in a hall or in a robot.

**Calls.** Use a soundboard, record what others hear, save the last 30 seconds, set push to talk, and run all of it from shortcuts or a Stream Deck.

![The Voice page](docs/voice.png)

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

1. Open **Voice** and pick your microphone at the top.
2. Press **Set up** to add the Hush microphone to Windows. If you already use VB-CABLE, Hush can send your voice there instead.
3. Press **Tune to my mic** and follow the two steps. It takes about 15 seconds.
4. In Discord, OBS or your game, pick **Microphone (Hush)** and switch off that app's own noise suppression.

Every feature has an on/off switch and an amount in the list on the right. Pick one to see what it does to your sound, with all of its settings. Ctrl+F finds a setting by everyday words, Ctrl+Z undoes, and double-clicking a slider resets it.

**Settings** has the shortcuts, push to talk and **Add to Stream Deck**, which needs Stream Deck 7.1 or newer. Recordings go to the Hush folder in your Music folder.

## Clean up your webcam

1. Open **Camera** and pick your webcam. Hush shows what it is and what it can do, read from the camera itself.
2. Press **Test my camera**. For about 15 seconds, or 40 on a webcam with many sizes, Hush tries them all and measures the real frame rate, alone and with Hush in control.
3. Switch on **Hush Camera**, and pick Hush Camera in OBS, Discord or your browser. Apps cannot share a webcam, so do not pick the real one there.
4. Start from a preset, press **Compare**, and change what you like.

**Cover** switches the real camera off and sends a dark card. The webcam is only on while an app uses Hush Camera or the Camera page is open, and it gets its own settings back afterwards.

You need a graphics card with DirectX 12. On an RTX 5070 Ti, a 1080p picture takes about 10 ms and arrives 10 to 25 ms late. A 4K webcam at 30 fps works too, about 40 ms late. Slower cards have not been measured.

Hush Camera also offers 3840x2160 at 30 fps. In OBS, open its properties, set Resolution/FPS Type to Custom, and enter that size and speed. **4K face detail** then draws the face again with a stronger model, SPAN, because doing the whole picture would take 67 ms. With a 1080p webcam this adds about 10 ms on an RTX 5070 Ti. On a busy card it uses a smaller size, and pauses if even that does not fit.

Hush cannot push a webcam past the frame rates it lists. Windows' own USB video driver replaces any other rate with the nearest listed one before the camera hears of it. What usually halves the speed is the camera itself, which slows down in dim light, and that Hush can stop: a Logitech C920 went from 15 to 30 fps. For more, **60 pictures a second** works out the pictures in between. The other app has to ask for 60: in OBS, open the properties of Hush Camera, set **Resolution/FPS Type** to **Custom** and **FPS** to **60**. An app that asks for 30 gets 30. **Camera** shows what the app asked for.

## Use the camera from Python

A script can read the live picture, run a model on it, draw on it, change it before anyone sees it, and control Hush:

```python
import hush

with hush.connect() as app:
    for picture in app.camera.frames():
        ...  # a numpy array, ready for OpenCV or a model
```

Switch on **Let programs use Hush** in **Settings** first. [The Python guide](sdk/python/README.md) has the setup and three examples. For any other language, [the protocol](sdk/PROTOCOL.md) is JSON lines over a named pipe.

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
| `camera/` | Webcam capture and control, picture processing, and the software USB webcam (Rust) |
| `src-tauri/` | Desktop app: saving, tray, shortcuts, driver setup |
| `streamdeck/` | Stream Deck plugin. `npm run streamdeck` packs it into `src-tauri/resources/` |
| `sdk/` | The Python library, its examples and tests, and the protocol for other languages |
| `src/` | Interface (Svelte). `src/lib/schema.ts` describes every sound feature and setting, `src/lib/look.ts` every camera one |

Sound passes through in this order, in `engine/src/chain.rs`: distorted peaks, speaker echo, rumble, hum, room echo and noise, pops, voice focus, auto gain, tone, voice changer, compressor, loudness, effect, boost, limiter. On the live mic, soundboard sounds join after that, in `engine/src/board.rs`.

`engine/src/files.rs` splits that chain in two. The first half, up to noise removal, runs in 20 second pieces on several processor cores and is kept on disk. The second half runs from start to end in one go, so the level never jumps between pieces.

The Hush microphone is a USB microphone made of software. `engine/src/usbmic.rs` speaks the USB/IP protocol on this PC only, and the signed open source driver [usbip-win2](https://github.com/vadimgrn/usbip-win2) plugs it into Windows, which then uses its normal USB audio driver.

The camera picture is processed on the graphics card by `camera/src/shader.wgsl`. Two small models, a person outline and a distance map, run through DirectML. For 4K, `camera/src/face.rs` adds a face finder and the SPAN model. Hush Camera is a USB webcam made of software in `camera/src/usbcam.rs`, plugged in by the same driver as the microphone. `cargo run --release -p hush-camera --bin camtest -- fake 60` plugs in a pretend webcam for testing, fed from recorded clips.

The Stream Deck plugin sends commands over the named pipe `hush-control`, which web pages and other computers cannot reach. `src-tauri/src/control.rs` lists the commands.

## Known limits

- The Hush microphone and Hush Camera use the USB ids 1209:0001 and 1209:0002, which are shared by test devices. If you have another device with one of them, Windows can confuse the two.
- The app and its installer are not code signed.

## Included software

`THIRD-PARTY.md` lists the software included in Hush, and `THIRD-PARTY-LICENSES.txt` has the full license texts.
