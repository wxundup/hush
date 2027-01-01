# Tasks

Asked for, and where it stands.

- [x] Echo cancellation: room echo and speaker echo
- [x] Real-time preview: Hear myself, Record a test, Original or Clean
- [x] Voice amplification without distortion: auto gain, voice boost, peak limiter
- [x] Clarity: noise removal, studio tone, rebuild highs, equalizer
- [x] One-click enhancement: Tune to my mic, presets
- [x] Consistent loudness
- [x] Auto gain that turns down loud and turns up quiet, with a switch
- [x] Every feature adjustable, searchable, undoable
- [x] Extra features: hum, rumble, pops, distorted peaks, harsh S, voice focus, compressor
- [x] Own microphone: plays clean audio on Linux in testing, driver setup built into the app
- [x] Own microphone connects on Windows (seen connected on 2026-12-28)
- [x] Voice changer: deeper or higher and still human, with body size and liveliness
- [x] More voice features people want: sing in tune, effects, soundboard, recording, last 30 seconds, push to talk, push to mute, muted warning, more shortcuts
- [x] Stream Deck buttons for every shortcut, plus presets, sounds and push to talk
- [x] Clean recordings: add audio or video files, cleaned on this PC, every setting adjustable while they play, saved as WAV, MP3 or M4A
- [x] Updates from inside Hush, signed, and one command to release them
- [x] A setup to hand to other people
- [x] Camera: make a 480p, 720p or 1080p webcam look like a DSLR, with presets and every step adjustable
- [x] Camera: read the model and specs from the camera when it is plugged in
- [x] Camera: control the hardware, find its real best mode, keep full speed in dim light (Logitech C920: 15 to 30 fps)
- [x] Camera: higher refresh rate. Unlisted rates are impossible with Windows' own driver, so Hush makes 60 from 30
- [x] Hush Camera for OBS, Discord and calls, with cover, shortcuts and Stream Deck buttons
- [ ] Camera on a weaker graphics card, and on more webcams than the C920
- [ ] Stream Deck plugin tried in the real Stream Deck app (needs a click on Add to Stream Deck)
- [ ] Own USB product id and code signing before a public release

## Asked on 2026-12-30
- [x] SDK: Python library, overlays, real-time AI on the camera, control of Hush (`sdk/`), tried with a pretend webcam and three examples
- [x] The 60 fps smoothing setting may not work: it works when the other app asks for 60. The preview now shows it, and the setting says what the other app asked for
- [x] Is there a good open source 4K upscaler: SPAN (2xLiveActionV1, Apache-2.0) looks best but takes 67 ms for 1080p to 4K on an RTX 5070 Ti, 14 ms for a 640x640 face
- [x] 4K output from Hush Camera at 30 fps, with SPAN on the face only and the present upscaler for the rest
- [x] Found on the way: 1080p pictures cost 9 ms more than needed (small memory blocks), and the time budget came from jittery camera clocks
- [ ] 4K tried in OBS and with the real C920 (so far with a pretend webcam and ffmpeg)
- [x] Graphics load cut: 1080p 23% to 15%, 4K with the face 57% to 31% (RTX 5070 Ti, pretend webcam)
- [ ] Blue screen 0xD1 on 2026-12-30 at 21:39 during a camera test. Suspect: usbip-win2 0.9.8.1 in low-latency mode. Read the dump before the next test that plugs in virtual devices
- [x] Released as 0.4.0

## Asked on 2026-12-30: redesign for streamers and Steam (branch `redesign`)
- [x] First try, with a mascot and bright colors: rejected on 2026-12-31 as immature. The user wants mature, quiet, very useful and readable
- [x] Second try: neutral graphite. Accepted on 2027-01-01 as the direction for layout and behavior
- [x] Asked on 2027-01-01: icons next to the settings, circles and other shapes, warm orange ground with blue against it. Then "calm down on the color": soft orange, quiet blue, one pale tone for all switches and sliders
- [x] Same layout on Voice, Camera and Files, Live page, side bar with live status, bottom bar, voice map, sounds as a list
- [x] No pattern in the background, and no explaining text where the name says it already
- [x] Six themes, each with dark or light panels
- [x] App, tray, installer and Stream Deck pictures
- [ ] Seen with the real microphone and webcam
- [x] Released as 0.5.0
