"""See, change and draw on your webcam in real time through Hush.

    import hush

    app = hush.connect()
    for picture in app.camera.frames():
        ...  # a numpy array, ready for OpenCV or a model
"""
from ._app import Camera, Hush, Layer, Mic, connect
from ._line import Error, NotAllowed, NotRunning

__all__ = ["connect", "Hush", "Camera", "Mic", "Layer", "Error", "NotAllowed", "NotRunning"]
__version__ = "0.3.0"
