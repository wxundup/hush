"""Puts a clock and your own text on your camera, for as long as the script runs.

    python overlay.py "Back in five minutes"
"""
import sys
import time

from PIL import Image, ImageDraw, ImageFont

import hush

BIG, SMALL = (ImageFont.truetype(f"C:/Windows/Fonts/{f}", s) for f, s in [("seguisb.ttf", 54), ("segoeui.ttf", 30)])


def bar(text: str) -> Image.Image:
    clock = time.strftime("%H:%M:%S")
    wide = int(max(BIG.getlength("00:00:00"), SMALL.getlength(text))) + 56
    image = Image.new("RGBA", (wide, 136 if text else 92), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((0, 0, image.width - 1, image.height - 1), 14, fill=(20, 24, 23, 215))
    draw.text((28, 8), clock, font=BIG, fill="white")
    draw.text((28, 82), text, font=SMALL, fill=(220, 226, 223))
    return image


with hush.connect() as app:
    layer = app.camera.layer("clock")
    text = " ".join(sys.argv[1:])
    print("The clock is on your camera. Press Ctrl+C to take it off.")
    try:
        while True:
            image = bar(text)
            layer.show(image, x=0.03, y=0.05, width=image.width / 1920)
            time.sleep(1 - time.time() % 1)
    except KeyboardInterrupt:
        pass
