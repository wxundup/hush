from __future__ import annotations

import logging
import os
import sys
import time
from collections.abc import Callable, Iterator
from contextlib import suppress
from typing import Any, Literal

import numpy as np

from ._line import Error, Line, shared

log = logging.getLogger("hush")
Color = Literal["bgr", "rgb"]


def connect(name: str | None = None) -> Hush:
    """Connects to the Hush that is running on this PC.

    `name` is what Hush shows while the script is connected. It defaults to the script's file name.
    """
    return Hush(name or os.path.splitext(os.path.basename(sys.argv[0] or ""))[0] or "Python")


class Hush:
    """The connection. Use it with `with`, or call `close()`, to take the script's layers off the picture."""

    def __init__(self, name: str) -> None:
        self._line = Line(name)
        self.camera = Camera(self._line)
        self.mic = Mic(self._line)

    @property
    def version(self) -> str:
        return self._line.version

    def state(self) -> dict[str, Any]:
        """Everything Hush knows right now: switches, presets, sounds, and the camera with its specs."""
        return self._line.ask("state")

    @property
    def sounds(self) -> list[str]:
        """Names on the soundboard."""
        return [s["name"] for s in self.state()["sounds"]]

    def play(self, sound: str) -> None:
        """Plays a soundboard sound into the microphone."""
        self._line.ask("act", name="sound", id=_find(self.state()["sounds"], sound, "sound"))

    def stop_sounds(self) -> None:
        self._line.ask("act", name="stopSounds")

    def close(self) -> None:
        self._line.close()

    def __enter__(self) -> Hush:
        return self

    def __exit__(self, *_: object) -> None:
        self.close()


class Camera:
    def __init__(self, line: Line) -> None:
        self._line = line
        self._layers = 0

    # ---- pictures ----
    def frames(self, size: tuple[int, int] = (1280, 720), color: Color = "bgr", raw: bool = False) -> Iterator[np.ndarray]:
        """The live picture, one array after another: height x width x 3, `uint8`.

        A loop slower than the camera skips pictures and always gets the newest one. Every array is yours to keep.
        `color="bgr"` is what OpenCV and most detectors expect, `"rgb"` what most other libraries do.
        `raw=True` gives the camera before Hush improved it. Layers are never part of these pictures.
        While the camera is covered or unplugged the loop waits, and says why in the "hush" log.
        """
        with _Feed(self._line.name, size, color, raw=raw) as feed:
            while True:
                yield feed.next().copy()

    def read(self, size: tuple[int, int] = (1280, 720), color: Color = "bgr", raw: bool = False, timeout: float = 10) -> np.ndarray:
        """One picture. Raises `hush.Error` with the reason when none comes within `timeout` seconds."""
        with _Feed(self._line.name, size, color, raw=raw) as feed:
            return feed.next(timeout).copy()

    def process(
        self,
        change: Callable[[np.ndarray], np.ndarray | None],
        size: tuple[int, int] = (1920, 1080),
        color: Color = "bgr",
        private: bool = False,
    ) -> None:
        """Runs every picture through `change` before anyone sees it. Returns only when `change` raises.

        `change` either draws into the array it gets and returns nothing, or returns a new one of the same shape.
        When it keeps up with the camera there is no added picture of delay. When it does not, viewers see fewer
        pictures a second. Only one script can do this at a time.

        With `private=True` no picture goes out that `change` has not worked on, and Hush covers the camera when
        the script ends for any reason. Use it for blurring faces or hiding a room.
        """
        with _Feed(self._line.name, size, color, filter=True, private=private) as feed:
            while True:
                picture = feed.next()
                done = change(picture)
                if done is not None and done is not picture:
                    if getattr(done, "shape", None) != picture.shape or done.dtype != np.uint8:
                        raise ValueError(f"The changed picture must be a uint8 array of shape {picture.shape}, not {_describe(done)}.")
                    np.copyto(picture, done)
                feed.give = True

    def layer(self, name: str | None = None) -> Layer:
        """A transparent sheet on top of the camera, for viewers and in Hush. Later layers lie on top of earlier ones."""
        self._layers += 1
        return Layer(self._line, name or f"layer {self._layers}")

    # ---- control ----
    @property
    def status(self) -> dict[str, Any]:
        """What the camera does right now, its model and specs, and how it is driven."""
        return self._line.ask("state")["camera"]

    @property
    def covered(self) -> bool:
        """Covering switches the real camera off and shows viewers a dark card."""
        return self.status["status"]["covered"]

    @covered.setter
    def covered(self, on: bool) -> None:
        self._line.ask("switch", name="cover", on=bool(on))

    @property
    def look_on(self) -> bool:
        """Whether Hush improves the picture, or passes it on untouched."""
        return self.status["improve"]

    @look_on.setter
    def look_on(self, on: bool) -> None:
        self._line.ask("switch", name="look", on=bool(on))

    @property
    def look(self) -> dict[str, Any]:
        """Every setting of the look. Change some of them with `change_look`."""
        return self.status["lookSettings"]

    def change_look(self, **change: Any) -> None:
        """Changes only what you name: `change_look(blur={"amount": 0.8})`. A name that does not exist raises `hush.Error`."""
        self._line.ask("look", change=change)

    @property
    def presets(self) -> list[str]:
        return [p["name"] for p in self._line.ask("state")["looks"]]

    def use_preset(self, name: str) -> None:
        self._line.ask("act", name="lookPreset", id=_find(self._line.ask("state")["looks"], name, "camera preset"))

    @property
    def dials(self) -> dict[str, dict[str, Any]]:
        """Controls inside the camera, such as focus and exposure. Empty until the camera has run."""
        return {d["id"]: {k: v for k, v in d.items() if k != "id"} for d in self.status["status"]["dials"]}

    def set_dial(self, name: str, value: int | None) -> None:
        """Turns a control inside the camera. `None` hands it back to the camera's own automatic."""
        self._line.ask("dial", id=name, value=value)


class Layer:
    """A sheet on top of the camera. It goes away with the connection, or with `remove()`."""

    def __init__(self, line: Line, name: str) -> None:
        self._line, self.name = line, name
        self._kind: tuple[int, int, int, str] | None = None
        self._memory: np.ndarray | None = None

    def show(
        self,
        image: Any,
        x: float | None = None,
        y: float | None = None,
        width: float | None = None,
        height: float | None = None,
        opacity: float | None = None,
        color: Color = "bgr",
    ) -> None:
        """Puts `image` on the picture. Call it again to replace the image, and as often as you like.

        `image` is a `uint8` array with 3 channels, or 4 with opacity last. A Pillow image works too.
        Places and sizes are parts of the whole picture: `x=0.5` is the middle, `width=0.2` a fifth of the width.
        With only a width or only a height, the image keeps its shape. With neither, it covers the whole picture
        the first time, and later keeps the size it has.
        """
        if hasattr(image, "convert"):  # Pillow
            image, color = image.convert("RGBA"), "rgb"
        a = np.asarray(image)
        if a.ndim != 3 or a.shape[2] not in (3, 4) or a.dtype != np.uint8:
            raise ValueError(f"A layer needs a uint8 array of height x width x 3 or 4, not {_describe(a)}.")
        h, w, channels = a.shape
        if width is not None and height is None:
            height = width * 16 / 9 * h / w
        elif height is not None and width is None:
            width = height * 9 / 16 * w / h
        if self._memory is None or self._kind != (w, h, channels, color):
            m = self._line.ask("layer", name=self.name, width=w, height=h, channels=channels, color=color)
            self._memory, self._kind = shared(m["memory"], m["bytes"]), (w, h, channels, color)
        np.copyto(self._memory[: a.size].reshape(a.shape), a)
        self._paint(fresh=True, shown=True, x=x, y=y, width=width, height=height, opacity=opacity)

    def move(self, x: float | None = None, y: float | None = None, width: float | None = None, height: float | None = None, opacity: float | None = None) -> None:
        """Changes the place, size or opacity without sending the image again."""
        self._paint(x=x, y=y, width=width, height=height, opacity=opacity)

    def hide(self) -> None:
        """Takes it off the picture until the next `show`."""
        if self._kind:
            self._paint(shown=False)

    def remove(self) -> None:
        self._line.ask("remove", name=self.name)
        self._kind = self._memory = None

    def _paint(self, **what: Any) -> None:
        if not self._kind:
            raise Error("Show an image on this layer first.")
        self._line.ask("paint", name=self.name, **{k: float(v) if isinstance(v, np.floating | np.integer) else v for k, v in what.items() if v is not None})


class Mic:
    def __init__(self, line: Line) -> None:
        self._line = line

    @property
    def muted(self) -> bool:
        return self._line.ask("state")["mute"]

    @muted.setter
    def muted(self, on: bool) -> None:
        self._line.ask("switch", name="mute", on=bool(on))

    @property
    def cleaning(self) -> bool:
        return self._line.ask("state")["clean"]

    @cleaning.setter
    def cleaning(self, on: bool) -> None:
        self._line.ask("switch", name="clean", on=bool(on))

    @property
    def voice_changer(self) -> bool:
        return self._line.ask("state")["voice"]

    @voice_changer.setter
    def voice_changer(self, on: bool) -> None:
        self._line.ask("switch", name="voice", on=bool(on))

    @property
    def recording(self) -> bool:
        """Whether Hush is recording what others hear. The file goes to the Hush folder in Music."""
        return self._line.ask("state")["recording"]

    @recording.setter
    def recording(self, on: bool) -> None:
        self._line.ask("switch", name="record", on=bool(on))

    def save_last_30_seconds(self) -> None:
        self._line.ask("act", name="replay")

    @property
    def presets(self) -> list[str]:
        return [p["name"] for p in self._line.ask("state")["presets"]]

    def use_preset(self, name: str) -> None:
        self._line.ask("act", name="preset", id=_find(self._line.ask("state")["presets"], name, "microphone preset"))


class _Feed:
    """Pictures arrive in memory shared with Hush. The one we hold stays still until we ask for the next."""

    def __init__(self, name: str, size: tuple[int, int], color: Color, **how: bool) -> None:
        self.w, self.h = size
        self.give = False
        self._why = ""
        self._line = Line(name)
        try:
            m = self._line.ask("feed", width=self.w, height=self.h, color=color, **how)
        except BaseException:
            self._line.close()
            raise
        self._memory, self._slot = shared(m["memory"], m["bytes"]), m["slot"]

    def next(self, timeout: float | None = None) -> np.ndarray:
        end = None if timeout is None else time.monotonic() + timeout
        while True:
            # Short waits, so that Ctrl+C gets through.
            r = self._line.ask("next", give=self.give, wait=0.5)
            self.give = False
            if r["slot"] is not None:
                self._why = ""
                return self._memory[r["slot"] * self._slot :][: self._slot].reshape(self.h, self.w, 3)
            if end is not None and time.monotonic() > end:
                raise Error(r["why"])
            if r["why"] != self._why:
                self._why = r["why"]
                log.warning("Waiting for a picture. %s", self._why)

    def __enter__(self) -> _Feed:
        return self

    def __exit__(self, *_: object) -> None:
        with suppress(Error):
            self._line.close()


def _find(all: list[dict[str, str]], name: str, what: str) -> str:
    for x in all:
        if name.casefold() in (x["name"].casefold(), x["id"].casefold()):
            return x["id"]
    names = ", ".join(x["name"] for x in all) or "none yet"
    raise Error(f"There is no {what} called {name!r}. There is: {names}.")


def _describe(a: Any) -> str:
    return f"{a.dtype} {a.shape}" if isinstance(a, np.ndarray) else type(a).__name__
