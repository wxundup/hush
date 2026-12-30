# The protocol

This is what the Python library speaks. Use it to connect a program in another language.

Commands go over the named pipe `\\.\pipe\hush-tools`, and pictures through shared memory. Web pages and other computers cannot reach either one. The pipe only answers when **Let programs use Hush** is on in **Settings**.

## Talking

Send one JSON object per line, in UTF-8, and read one line back before you send the next. Hush never speaks first.

```
{"do": "hello", "protocol": 1, "name": "My tool"}
{"ok": {"hush": "0.3.0", "protocol": 1}}
```

`hello` comes first. `name` is what Hush shows while you are connected, up to 40 characters. An answer has either `ok` or `error`, which is a sentence for people. With `"code": "off"` the switch in Settings is off, and Hush closes the pipe.

Open a connection for each feed, because `next` holds the line until there is a picture. Closing a connection ends its feed and removes its layers.

## Pictures

`feed` starts a stream of pictures:

| Field | Meaning |
| --- | --- |
| `width`, `height` | Up to 1920 by 1080. The width is a multiple of 4 and at least 64, the height even and at least 36 |
| `color` | `"bgr"` (default) or `"rgb"` |
| `raw` | `true` for the camera before Hush improves it |
| `filter` | `true` to change the pictures and hand them back. One program at a time |
| `private` | For a filter. No unprocessed picture goes out, and the camera is covered when the connection ends |

The answer is `{"memory": "Local\\hush-...", "bytes": 8294400, "slot": 2764800}`. Open that name with `OpenFileMapping` and map `bytes` bytes. They hold three slots of `slot` bytes, each one picture: rows from top to bottom, three bytes per pixel, no padding.

`next` waits for a picture:

```
{"do": "next", "wait": 0.5, "give": false}
{"ok": {"slot": 1, "number": 812}}
```

`wait` is in seconds, up to 2. The slot stays as it is until your next `next`. When nothing came, `slot` is `null` and `why` says why.

A filter edits the slot in place and sends `"give": true` with its next `next`, which hands the edited picture to Hush. Hush waits up to three quarters of the time between two pictures. After that it shows the newest one you gave back.

A feed that has not asked for 5 seconds counts as asleep, and no longer keeps the camera on.

## Layers

1. `{"do": "layer", "name": "logo", "width": 640, "height": 360, "channels": 4, "color": "bgr"}` answers with `memory` and `bytes`. Up to 3840 by 2160, 3 or 4 channels with opacity last, and 32 layers per connection.
2. Write the image into that memory.
3. `{"do": "paint", "name": "logo", "fresh": true, "shown": true, "x": 0.8, "y": 0.05, "width": 0.15, "height": 0.15, "opacity": 1}` shows it. Places and sizes are parts of the whole picture. `fresh` makes Hush read the memory again. Leave out what should stay the same.

`{"do": "remove", "name": "logo"}` deletes the layer.

## Control

| Command | Fields |
| --- | --- |
| `state` | None. Answers with everything Hush knows |
| `switch` | `name`: `mute`, `clean`, `voice`, `record`, `cover` or `look`. `on`: `true` or `false` |
| `act` | `name`: `preset`, `lookPreset`, `sound`, `stopSounds` or `replay`. `id`: from `state`, for the first three |
| `look` | `change`: only the settings to change, such as `{"blur": {"amount": 0.8}}`. `state` has all of them in `camera.lookSettings` |
| `dial` | `id`: such as `focus`, from `camera.status.dials` in `state`. `value`: a number, or `null` for automatic |
