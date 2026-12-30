"""Runs against a real Hush with a camera plugged in and `Let programs use Hush` on.

    set HUSH_PIPE=\\\\.\\pipe\\hush-tools-test
    pytest sdk/python/tests

The tests switch the cover, the look and the microphone, and put them back. Use a test copy of Hush.
"""
import subprocess
import sys
import textwrap
import threading
import time

import numpy as np
import pytest

import hush


@pytest.fixture()
def app():
    with hush.connect("tests") as h:
        h.camera.covered = False
        yield h
        h.camera.covered = False


def run(code: str) -> subprocess.Popen:
    return subprocess.Popen([sys.executable, "-c", "import hush, time\napp = hush.connect('child')\n" + textwrap.dedent(code)], stdout=subprocess.PIPE, text=True)


def until(check, seconds=5.0):
    end = time.monotonic() + seconds
    while not check():
        assert time.monotonic() < end, "it never happened"
        time.sleep(0.05)


@pytest.mark.parametrize("size", [(640, 360), (1280, 720), (1920, 1080)])
@pytest.mark.parametrize("raw", [False, True])
def test_pictures_arrive_in_every_size(app, size, raw):
    p = app.camera.read(size, raw=raw)
    assert p.shape == (size[1], size[0], 3) and p.dtype == np.uint8 and p.std() > 5


def test_pictures_are_new_and_yours(app):
    seen = []
    for p in app.camera.frames((640, 360)):
        seen.append(p)
        if len(seen) == 20:
            break
    assert len({s.tobytes() for s in seen}) == 20


def test_colors_are_swapped_between_bgr_and_rgb(app):
    a, b = app.camera.read((640, 360), "bgr"), app.camera.read((640, 360), "rgb")
    assert np.abs(a.mean((0, 1)) - b.mean((0, 1))[::-1]).max() < 6


def test_two_loops_at_once(app):
    counts = [0, 0]

    def loop(i, size):
        for _ in app.camera.frames(size):
            counts[i] += 1
            if counts[i] == 30:
                return

    threads = [threading.Thread(target=loop, args=a, daemon=True) for a in [(0, (640, 360)), (1, (1920, 1080))]]
    [t.start() for t in threads]
    [t.join(6) for t in threads]
    assert counts == [30, 30]


@pytest.mark.parametrize("size", [(2000, 1080), (1281, 720), (10, 10), (640, 361)])
def test_impossible_sizes_say_what_is_possible(app, size):
    with pytest.raises(hush.Error, match="width|height"):
        app.camera.read(size)


def test_cover_stops_the_pictures(app):
    app.camera.covered = True
    with pytest.raises(hush.Error, match="cover"):
        app.camera.read(timeout=1)
    app.camera.covered = False
    app.camera.read()


def test_process_reports_what_the_function_did_wrong(app):
    with pytest.raises(ValueError, match="1080, 1920, 3"):
        app.camera.process(lambda p: p[:10])
    with pytest.raises(ZeroDivisionError):
        app.camera.process(lambda p: 1 / 0)
    assert not app.camera.covered


def test_only_one_program_changes_the_picture(app):
    child = run("app.camera.process(lambda p: print('on', flush=True))")
    try:
        assert child.stdout.readline().strip() == "on"
        with pytest.raises(hush.Error, match="child"):
            app.camera.process(lambda p: None)
    finally:
        child.kill()
        child.wait()


@pytest.mark.parametrize("private", [False, True])
def test_killed_script_covers_the_camera_only_when_private(app, private):
    child = run(f"app.camera.process(lambda p: print('on', flush=True), private={private})")
    assert child.stdout.readline().strip() == "on"
    assert not app.camera.covered
    child.kill()
    child.wait()
    if private:
        until(lambda: app.camera.covered)
    else:
        time.sleep(0.7)
        assert not app.camera.covered
        app.camera.read()


def test_layers_show_and_leave_with_the_script(app):
    tools = lambda: {t["name"]: t for t in app.camera.status["tools"]}
    child = run("l = app.camera.layer(); import numpy as np\nl.show(np.zeros((9, 16, 3), np.uint8)); print('on', flush=True); time.sleep(60)")
    assert child.stdout.readline().strip() == "on"
    assert tools()["child"]["draws"]
    child.kill()
    child.wait()
    until(lambda: "child" not in tools())


def test_layer_mistakes_are_explained(app):
    layer = app.camera.layer()
    with pytest.raises(hush.Error, match="first"):
        layer.move(x=0.5)
    with pytest.raises(ValueError, match="uint8"):
        layer.show(np.zeros((4, 4)))
    with pytest.raises(hush.Error, match="part of the picture"):
        layer.show(np.zeros((4, 4, 3), np.uint8), x=640)


def test_look_and_presets(app):
    old = app.camera.look
    app.camera.change_look(blur={"on": True, "amount": 0.6})
    new = app.camera.look
    assert new["blur"]["amount"] == pytest.approx(0.6) and new["light"] == old["light"]
    with pytest.raises(hush.Error, match='"blur.amont".*amount'):
        app.camera.change_look(blur={"amont": 1})
    app.camera.use_preset("cinema")
    with pytest.raises(hush.Error, match="Cinema"):
        app.camera.use_preset("nope")
    app.camera.look_on = False
    assert not app.camera.look_on
    app.camera.look_on = True
    app.camera.change_look(**old)
    assert app.camera.look == old


def test_dials(app):
    running = app.camera.frames((640, 360))  # Hush only reads the dials while the camera is on.
    next(running)
    app.camera.set_dial("focus", 60)
    until(lambda: app.camera.dials["focus"]["value"] == 60 and not app.camera.dials["focus"]["auto"])
    app.camera.set_dial("focus", None)
    until(lambda: app.camera.dials["focus"]["auto"])
    with pytest.raises(hush.Error, match="exposure"):
        app.camera.set_dial("nope", 1)


def test_microphone(app):
    for name in ["muted", "cleaning", "voice_changer"]:
        old = getattr(app.mic, name)
        for v in [not old, not old, old]:
            setattr(app.mic, name, v)
            assert getattr(app.mic, name) == v
    app.mic.use_preset("Studio")
    with pytest.raises(hush.Error, match="Studio"):
        app.mic.use_preset("nope")
    with pytest.raises(hush.Error, match="sound"):
        app.play("nope")


def test_closed_connection_says_so():
    h = hush.connect()
    h.close()
    h.close()
    with pytest.raises(hush.Error, match="closed"):
        h.state()
