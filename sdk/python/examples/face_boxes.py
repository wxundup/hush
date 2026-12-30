"""Real-time AI that only watches: finds faces and draws boxes on a layer.

The camera never waits for the model, so a slow model makes the boxes late but never the picture.
Swap `Faces` for any other detector.
"""
import cv2
import numpy as np

import hush
from _faces import Faces

with hush.connect() as app:
    faces = Faces()
    layer = app.camera.layer("boxes")
    print("Finding faces. Press Ctrl+C to stop.")
    try:
        for picture in app.camera.frames(size=(1280, 720)):
            sheet = np.zeros((720, 1280, 4), np.uint8)
            for x, y, w, h, sure in faces.find(picture):
                cv2.rectangle(sheet, (x, y), (x + w, y + h), (90, 170, 247, 255), 4, cv2.LINE_AA)
                cv2.putText(sheet, f"{sure:.0%}", (x, y - 12), cv2.FONT_HERSHEY_SIMPLEX, 0.9, (90, 170, 247, 255), 2, cv2.LINE_AA)
            layer.show(sheet)
    except KeyboardInterrupt:
        pass
