"""The line to Hush: one JSON question, one JSON answer. See sdk/PROTOCOL.md."""
from __future__ import annotations

import json
import mmap
import os
import threading
import time
from typing import Any

import numpy as np

PROTOCOL = 1
PIPE = r"\\.\pipe\hush-tools"


class Error(Exception):
    """Hush said no, and this is why."""


class NotRunning(Error):
    """Hush is not open, or closed while the script was running."""


class NotAllowed(Error):
    """The switch in Hush that lets programs in is off."""


class Line:
    """One connection. Threads may share it: they take turns."""

    def __init__(self, name: str) -> None:
        self.name = name
        self._turn = threading.Lock()
        self._pipe = _open(os.environ.get("HUSH_PIPE", PIPE))
        try:
            self.version: str = self.ask("hello", protocol=PROTOCOL, name=name)["hush"]
        except BaseException:
            self.close()
            raise

    def ask(self, do: str, **more: Any) -> Any:
        question = json.dumps({"do": do, **more}).encode() + b"\n"
        with self._turn:
            if self._pipe is None:
                raise Error("This connection to Hush is closed.")
            try:
                self._pipe.write(question)
                answer = self._pipe.readline()
            except (OSError, ValueError) as e:
                raise NotRunning("Hush closed while the script was running.") from e
        if not answer:
            raise NotRunning("Hush closed while the script was running.")
        reply = json.loads(answer)
        if "error" in reply:
            raise (NotAllowed if reply.get("code") == "off" else Error)(reply["error"])
        return reply["ok"]

    def close(self) -> None:
        with self._turn:
            if self._pipe is not None:
                try:
                    self._pipe.close()
                except OSError:
                    pass
                self._pipe = None


def _open(path: str) -> Any:
    end = time.monotonic() + 2
    while True:
        try:
            # Reading and writing share one handle, so nothing may be buffered on the way out.
            return _Pipe(open(path, "r+b", buffering=0))
        except FileNotFoundError:
            raise NotRunning("Hush is not running. Open it, then start the script again.") from None
        except OSError:
            # Every door is taken for a moment while Hush opens the next one.
            if time.monotonic() > end:
                raise NotRunning("Hush does not answer. Restart it, then start the script again.") from None
            time.sleep(0.02)


class _Pipe:
    def __init__(self, raw: Any) -> None:
        self._raw, self._rest = raw, b""

    def write(self, data: bytes) -> None:
        while data:
            data = data[self._raw.write(data):]

    def readline(self) -> bytes:
        while b"\n" not in self._rest:
            more = self._raw.read(65536)
            if not more:
                return b""
            self._rest += more
        line, self._rest = self._rest.split(b"\n", 1)
        return line

    def close(self) -> None:
        self._raw.close()


def shared(name: str, size: int) -> np.ndarray:
    """Memory that Hush made, as bytes both sides can use."""
    return np.frombuffer(mmap.mmap(-1, size, tagname=name, access=mmap.ACCESS_WRITE), dtype=np.uint8)
