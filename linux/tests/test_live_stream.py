import time

import numpy as np

from localdictation import live_stream


class FakeSession:
    """Emits the next list of tokens on each run, and counts the samples."""

    def __init__(self, runs):
        self.runs = list(runs)
        self.samples = []

    def run(self, _outputs, feed):
        self.samples.append(len(feed["audio"]))
        tokens = self.runs.pop(0) if self.runs else []
        pad = [-1] * (20 - len(tokens))
        out = [np.array(tokens + pad, np.int64),
               np.array([i % 2 for i in range(len(tokens))] + pad, np.int64),
               np.array([len(tokens)], np.int64)]
        return out + [feed[name] for name in live_stream._initial_state()]


NAMES = (["tokens", "token_frames", "num_tokens"]
         + [n + "_out" for n in live_stream._initial_state()])
VOCAB = ["<unk>", "▁hel", "lo", "▁world", "▁again"] + [""] * 1019 + ["<EOU>", "<EOB>"]


def test_decoder_joins_pieces_and_capitalises_each_utterance():
    sess = FakeSession([[1, 2], [3, 1024], [], [4]])
    decoder = live_stream.Decoder((sess, NAMES, VOCAB))
    chunk = np.zeros(live_stream.CHUNK, np.float32)
    assert [decoder.feed(chunk) for _ in range(4)] == [True, True, False, True]
    assert decoder.text() == "Hello world. Again"
    # Run 0 frame 0, run 1 frame 0, run 3 frame 0; "again" may still grow.
    assert [(round(t, 2), w) for t, w, _ in decoder.words] == [
        (0.0, "hello"), (0.16, "world"), (0.48, "again")]
    assert decoder.settled() == 2


def test_stream_resamples_to_whole_chunks_and_shows_text():
    sess = FakeSession([[1], [2]])
    shown = []
    stream = live_stream.Stream((sess, NAMES, VOCAB), 48000, shown.append)
    # 0.32 s at 48 kHz in uneven blocks: exactly two 160 ms runs.
    audio = np.zeros(15360, np.int16)
    for i in range(0, len(audio), 1000):
        stream.feed(audio[i:i + 1000].tobytes())
    deadline = time.monotonic() + 2
    while shown[-1:] != ["Hello"] and time.monotonic() < deadline:
        time.sleep(0.01)
    stream.close()
    assert sess.samples == [live_stream.CHUNK, live_stream.CHUNK]
    assert shown and shown[-1] == "Hello"


def test_english():
    assert live_stream.english("en")
    assert live_stream.english("en-GB")
    assert not live_stream.english("de")
    assert not live_stream.english("")


def test_stream_hands_on_each_settled_word_once():
    sess = FakeSession([[1, 2], [3], [4, 1024]])
    settled = []
    stream = live_stream.Stream((sess, NAMES, VOCAB), 16000, lambda _t: None, settled.extend)
    for _ in range(3):
        stream.feed(np.zeros(live_stream.CHUNK, np.int16).tobytes())
        deadline = time.monotonic() + 2
        while len(sess.samples) < _ + 1 and time.monotonic() < deadline:
            time.sleep(0.01)
    deadline = time.monotonic() + 2
    while len(settled) < 3 and time.monotonic() < deadline:
        time.sleep(0.01)
    stream.close()
    assert [w for _t, w in settled] == ["hello", "world", "again"]


def test_a_recording_begun_while_the_model_loads_catches_up(monkeypatch):
    """The first dictation after Power Saving let the model go."""
    monkeypatch.setattr(live_stream, "_session", None)
    monkeypatch.setattr(live_stream, "_preparing", False)
    monkeypatch.setattr(live_stream, "_failed_at", 0.0)
    monkeypatch.setattr(live_stream, "downloaded", lambda: True)

    def slow_load():
        time.sleep(0.2)
        return FakeSession([[1, 2]]), NAMES, VOCAB
    monkeypatch.setattr(live_stream, "_load", slow_load)
    shown = []
    stream = live_stream.start(16000, shown.append)
    stream.feed(np.zeros(live_stream.CHUNK, np.int16).tobytes())
    assert not shown
    deadline = time.monotonic() + 3
    while not shown and time.monotonic() < deadline:
        time.sleep(0.01)
    stream.close()
    assert shown == ["Hello"]


def test_no_stream_while_the_model_downloads(monkeypatch):
    monkeypatch.setattr(live_stream, "session", lambda: None)
    monkeypatch.setattr(live_stream, "_preparing", True)
    monkeypatch.setattr(live_stream, "downloaded", lambda: False)
    assert live_stream.start(16000, lambda _t: None) is None
