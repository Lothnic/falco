"""Parakeet writes no Cyrillic or Greek for someone who doesn't dictate in them."""
import struct
from types import SimpleNamespace

import numpy as np
import pytest

from localdictation import live_settings, parakeet_gpu, parakeet_script, recommend
from localdictation.config import Settings
from localdictation.parakeet_engine import ParakeetModel

VOCAB = ("<unk>", "▁the", "▁ап", "ка", "é", "ª", "µ", "λ", ".")
BLOCKED = [2, 3, 7]


def model_file(vocab=VOCAB, name=b"joint.joint_net.2.bias"):
    """A whisper.cpp Parakeet file with nothing but a vocabulary and a last layer."""
    header = [0] * 18
    header[1], header[14], header[16], header[17] = len(vocab), 5, 2, 3
    pieces = b"".join(struct.pack("<I", len(p.encode())) + p.encode() for p in vocab)
    scores = len(vocab) + 6
    return bytearray(struct.pack("<18i", *header) + bytes(4 * 2 * 3)
                     + struct.pack("<i", 4) + bytes(4 * 4) + bytes(4 * 5)
                     + struct.pack("<i", len(vocab)) + pieces
                     + struct.pack("<4i", 1, len(name), 0, scores) + name
                     + struct.pack(f"<{scores}f", *[0.5] * scores))


@pytest.mark.parametrize("settings, desktop, expected", [
    (dict(dictation_language="en"), "en", True),
    (dict(dictation_language="hi"), "en", True),
    (dict(), "en", False),                                          # never chosen
    (dict(dictation_language="en"), "ru", False),
    (dict(dictation_language="en", auto_languages="en,uk"), "en", False),
    (dict(dictation_language="bg"), "en", False),
    (dict(language_mode="manual", language="en"), "ru", True),      # picked by hand
    (dict(language_mode="manual", language="ru", dictation_language="en"), "en", False),
])
def test_who_keeps_cyrillic_and_greek(monkeypatch, settings, desktop, expected):
    monkeypatch.setattr(recommend, "system_language", lambda env=None: desktop)
    assert parakeet_script.latin_only(Settings(**settings)) is expected


def test_only_cyrillic_and_greek_letters_are_blocked():
    assert parakeet_script.blocked_pieces(dict(enumerate(VOCAB))) == BLOCKED


def test_the_model_is_blocked_in_memory_and_not_on_disk(tmp_path):
    path = tmp_path / "model.bin"
    path.write_bytes(model_file())
    import ctypes
    seen = parakeet_script.load_blocked(path, ctypes.string_at)
    scores = struct.unpack_from(f"<{len(VOCAB) + 6}f", seen, len(seen) - 4 * (len(VOCAB) + 6))
    assert [i for i, s in enumerate(scores) if s != 0.5] == BLOCKED
    assert path.read_bytes() == bytes(model_file())


@pytest.mark.parametrize("data", [
    model_file(name=b"something.else"), model_file(vocab=("<unk>", "a")),
    bytearray(b"short"), model_file()[:100]])
def test_an_unfamiliar_model_file_is_left_alone(data):
    before = bytes(data)
    with pytest.raises((ValueError, struct.error)):
        parakeet_script.block_in_model(data)
    assert bytes(data) == before


def test_the_processors_decoder_follows_the_setting():
    asr = SimpleNamespace(_vocab=dict(enumerate(VOCAB)),
                          _decode=lambda *_: (np.arange(9.0), 1, "state"))
    model = object.__new__(ParakeetModel)
    model.latin_only = False
    model._block_scripts(asr)
    assert np.argmax(asr._decode()[0]) == 8 and asr._decode()[0][7] == 7
    model.latin_only = True
    scores, step, state = asr._decode()
    assert list(np.flatnonzero(scores == parakeet_script.BLOCKED_SCORE)) == BLOCKED
    assert (step, state) == (1, "state")


def test_the_graphics_helper_starts_again_when_the_language_changes(monkeypatch):
    starts = []

    def start(self):
        starts.append(self.latin_only)
        self._started_latin = self.latin_only
        self._proc = SimpleNamespace(poll=lambda: None)
    monkeypatch.setattr(parakeet_gpu.ParakeetGpuModel, "_start", start)
    monkeypatch.setattr(parakeet_gpu.ParakeetGpuModel, "_write", lambda *a: None)
    monkeypatch.setattr(parakeet_gpu.ParakeetGpuModel, "_read_reply", lambda *a: {"text": "hi"})
    monkeypatch.setattr(parakeet_gpu.ParakeetGpuModel, "_stop", lambda self: None)
    model = parakeet_gpu.ParakeetGpuModel(0, latin_only=True)
    model.recognize(np.zeros(16000))
    assert starts == [True]
    model.latin_only = False
    model.recognize(np.zeros(16000))
    model.recognize(np.zeros(16000))
    assert starts == [True, False]


def test_the_setting_is_live(monkeypatch):
    for name, value in vars(live_settings).copy().items():      # apply() sets them all
        if not name.startswith("__"):
            monkeypatch.setattr(live_settings, name, value)
    monkeypatch.setattr(live_settings.send_countdown, "configure", lambda _cfg: None)
    monkeypatch.setattr(recommend, "system_language", lambda env=None: "en")
    for language, expected in (("en", True), ("ru", False)):
        live_settings.apply(Settings(dictation_language=language, ai_corrections=False))
        assert live_settings.latin_only is expected
