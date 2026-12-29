# Third-party software in Hush

| Part | Used for | License |
|---|---|---|
| [DPDFNet](https://github.com/ceva-ip/DPDFNet) models by Ceva | Noise removal (Best and Light) | Apache 2.0 |
| [RNNoise](https://github.com/xiph/rnnoise) through [nnnoiseless](https://github.com/jneem/nnnoiseless) | Noise removal (Fast) and speech detection | BSD 3-Clause |
| [WebRTC AEC3](https://webrtc.org) through [sonora](https://github.com/dignifiedquire/sonora) | Speaker echo removal | BSD 3-Clause |
| [ONNX Runtime](https://onnxruntime.ai) through [ort](https://github.com/pykeio/ort) | Running the noise models | MIT |
| [usbip-win2](https://github.com/vadimgrn/usbip-win2) 0.9.8.1 by Vadym Hrynchyshyn | Signed Windows driver behind the Hush microphone | BSD 2-Clause |
| [wasapi-rs](https://github.com/HEnquist/wasapi-rs), [RealFFT](https://github.com/HEnquist/realfft), [Tauri](https://tauri.app) | Windows audio, math, app window | MIT or Apache 2.0 |
| [Symphonia](https://github.com/pdeljanov/Symphonia) by Philip Deljanov, unmodified | Reading sound files | MPL 2.0 |
| [libopus](https://opus-codec.org) through [symphonia-adapter-libopus](https://github.com/aschey/symphonia-adapters) | Reading Opus voice messages | BSD 3-Clause, adapter MIT or Apache 2.0 |
| Microsoft Visual C++ runtime, unmodified | Needed by ONNX Runtime | Microsoft Visual Studio redistributable terms |
| [Tokio](https://tokio.rs) | Stream Deck connection | MIT |
| [Phosphor Icons](https://phosphoricons.com) | Icons | MIT |
| [Hanken Grotesk](https://github.com/marcologous/hanken-grotesk) | Typeface | SIL Open Font License 1.1 |
