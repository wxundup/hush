"""Finds faces with YuNet, a 230 KB model by OpenCV under the MIT license. Downloaded once, next to this file."""
import hashlib
import pathlib
import urllib.request

import cv2
import numpy as np

URL = "https://github.com/opencv/opencv_zoo/raw/main/models/face_detection_yunet/face_detection_yunet_2023mar.onnx"
SHA256 = "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4"
FILE = pathlib.Path(__file__).with_name("face_detection_yunet_2023mar.onnx")


class Faces:
    def __init__(self, least: float = 0.6) -> None:
        if not FILE.exists():
            print("Downloading the face model, 230 KB.")
            data = urllib.request.urlopen(URL, timeout=30).read()
            if hashlib.sha256(data).hexdigest() != SHA256:
                raise SystemExit("The downloaded face model is not the expected file.")
            FILE.write_bytes(data)
        self.net = cv2.FaceDetectorYN.create(str(FILE), "", (320, 320), least)

    def find(self, picture: np.ndarray) -> list[tuple[int, int, int, int, float]]:
        """x, y, width, height and how sure the model is, for every face in a BGR picture."""
        height, width = picture.shape[:2]
        shrink = 640 / width
        small = cv2.resize(picture, (640, round(height * shrink)), interpolation=cv2.INTER_AREA)
        self.net.setInputSize((small.shape[1], small.shape[0]))
        _, found = self.net.detect(small)
        return [(*(int(v / shrink) for v in f[:4]), float(f[-1])) for f in (found if found is not None else [])]
