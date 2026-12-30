# Hush for Python

Read your webcam live, run AI on it, draw on it, and control Hush from a script. Everything stays on your PC.

## Set up

You need Hush 0.3.0 or newer, running on the same PC, and Python 3.10 or newer.

1. In Hush, open **Settings** and switch on **Let programs use Hush**.
2. Install the library from a copy of this repository:

   ```
   pip install ./sdk/python
   ```

The webcam stays free for your script and for OBS or Discord at the same time, because Hush is the only program that opens it.

## Get the live picture

```python
import hush

with hush.connect() as app:
    for picture in app.camera.frames(size=(1280, 720)):
        print(picture.shape)  # (720, 1280, 3)
```

Each picture is a numpy array of its own, in the color order OpenCV uses. Pass `color="rgb"` for libraries that want red first, and `raw=True` for the camera before Hush improves it. A slow loop skips pictures and always gets the newest one.

`app.camera.read()` gives a single picture.

A size can be up to 1920 by 1080. The width must be a multiple of 4 and the height even.

## Draw on the camera

A layer is a sheet on top of the picture. Everyone who watches Hush Camera sees it, and it disappears when the script ends.

```python
import hush
from PIL import Image

with hush.connect() as app:
    logo = app.camera.layer("logo")
    logo.show(Image.open("logo.png"), x=0.8, y=0.05, width=0.15)
    input("Press Enter to take it off.")
```

Places and sizes are parts of the whole picture, so `x=0.5` is the middle. Call `show` again to replace the image, `move` to move or fade it, and `hide` to take it off. Pillow images and `uint8` numpy arrays work, with or without transparency.

## Change the picture with AI

There are two ways, and the first one is usually right.

**Watch and draw.** Read pictures with `frames`, and show the result on a layer. The camera never waits for your model. [`face_boxes.py`](examples/face_boxes.py) does this.

**Change every picture.** `process` hands each picture to your function before anyone sees it:

```python
import cv2
import hush

def edges(picture):
    return cv2.cvtColor(cv2.Canny(picture, 60, 120), cv2.COLOR_GRAY2BGR)

with hush.connect() as app:
    app.camera.process(edges)
```

Your function draws into the array it gets, or returns a new one of the same shape. Its running time is added to the delay. At 30 fps you have about 25 ms. A slower function still works, but viewers see fewer new pictures. Only one script can do this at a time, and **60 pictures a second** pauses while it runs.

Pass `private=True` when the script hides something, such as a face or a room. Then no unprocessed picture goes out, and Hush covers the camera when the script ends or crashes. Uncover it in Hush, or with `app.camera.covered = False`.

## Control Hush

```python
app.camera.covered = True                      # the real camera goes off
app.camera.use_preset("Cinema")
app.camera.change_look(blur={"on": True, "amount": 0.8})
app.camera.set_dial("focus", 30)               # None goes back to automatic
app.mic.muted = True
app.mic.use_preset("Studio")
app.play("airhorn")                            # a sound on your soundboard
```

`app.camera.look` and `app.camera.dials` show what you can change, and `app.state()` shows everything Hush knows. A name that does not exist raises an error that lists the ones that do.

To use the cleaned sound, record from **Microphone (Hush)** with any audio library. Windows lists it like every other microphone.

## Examples

Install what they need with `pip install "./sdk/python[examples]"`.

| Script | What it does |
| --- | --- |
| [`overlay.py`](examples/overlay.py) | A clock and your own text on the camera |
| [`face_boxes.py`](examples/face_boxes.py) | Finds faces and draws boxes around them |
| [`blur_faces.py`](examples/blur_faces.py) | Blurs every face before anyone sees it |

The two face examples download a 230 KB model by OpenCV the first time.

## When it does not work

| Error | What to do |
| --- | --- |
| `hush.NotRunning` | Open Hush, then start the script again. |
| `hush.NotAllowed` | Switch on **Let programs use Hush** in **Settings**. |
| `hush.Error` | Read the message. It says what is wrong, for example that the camera is covered. |

While `frames` waits for a picture, it writes the reason to the `hush` log, which Python prints by default.

## Speed

Measured on an RTX 5070 Ti with a 1080p webcam at 30 fps:

| What runs | Pictures a second | Delay of Hush Camera |
| --- | --- | --- |
| Nothing | 30 | 10 ms |
| `frames` at 1920 by 1080 | 29 | 10 ms |
| `process` at 1280 by 720 with an empty function | 29 | 11 ms |
| `process` at 1920 by 1080 with an empty function | 28 | 19 ms |
| `process` at 1920 by 1080 with a function that takes 15 ms | 28 | 35 ms |

## Test the library

The tests need a running Hush with a camera. They switch the cover, look, presets and microphone, so use a test copy: start Hush with `HUSH_DATA` set to an empty folder, and set `HUSH_PIPE` to `\\.\pipe\hush-tools-test`.

```
pip install pytest
pytest sdk/python/tests
```
