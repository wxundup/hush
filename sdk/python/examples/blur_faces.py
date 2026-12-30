"""Real-time AI that changes the picture: blurs every face before anyone sees it.

`private=True` means that no picture goes out unprocessed, and that Hush covers the camera when this script stops.
The model can still miss a face, so look at the result before you rely on it.
"""
import cv2
import numpy as np

import hush
from _faces import Faces

faces = Faces(least=0.4)
last: list = []
missing = 0


def blur(picture: np.ndarray) -> None:
    global last, missing
    found = faces.find(picture)
    # When the model loses a face for a moment, keep blurring where it was.
    missing = 0 if found else missing + 1
    if found or missing > 30:
        last = found
    for x, y, w, h, _ in last:
        left, top = max(0, x - w // 4), max(0, y - h // 4)
        part = picture[top : y + h + h // 4, left : x + w + w // 4]
        if part.size:
            tiny = cv2.resize(part, (12, 12), interpolation=cv2.INTER_AREA)
            part[:] = cv2.resize(tiny, (part.shape[1], part.shape[0]), interpolation=cv2.INTER_LINEAR)


with hush.connect() as app:
    print("Blurring faces. Press Ctrl+C to stop, then uncover your camera in Hush.")
    try:
        app.camera.process(blur, private=True)
    except KeyboardInterrupt:
        pass
