"""Word-by-word live transcript in English from a streaming speech model:
each word shows in the overlay about a tenth of a second after it is said, and a
word once shown never changes.

The model is NVIDIA's parakeet_realtime_eou_120m-v1 (NVIDIA Open Model
License; its LICENSE and NOTICE are downloaded beside it), in the int8 ONNX
export at imbcmdth/parakeet-realtime-eou-120m-onnx, held to one commit and
checked by SHA256 like every other download (hub_pins.py). It hears 160 ms
at a time and carries its state from one piece to the next, so it is fed
every block the microphone gives, in order, on a thread of its own: about
12 ms of one core per 160 ms of audio, where re-hearing a window with the
dictation's own engine (live_words.py) took 250 ms a pass.

Display only, like the other preview: the release's own pass, with the
refiner, writes what is typed. The text is lower case without punctuation
or digits; each utterance (the model marks its end) starts with a capital.
Other languages keep the windowed preview.
"""
import functools
import os
import queue
import shutil
import threading
import time

import numpy as np

from . import memory
from .logger import error_without_words, setup_logger

logger = setup_logger(__name__)

REPO = "imbcmdth/parakeet-realtime-eou-120m-onnx"
COMMIT = "974110555ac70906cbb1fe9f758cecde790d8645"
MODEL_FILE = "parakeet_realtime_eou_120m.int8.onnx"
# name: (bytes, sha256)
FILES = {
    MODEL_FILE: (194020988, "7dbdf3e4f539a78819c71d1fc8c0aaf0be8d34417661a16e643cd47e17c319fd"),
    "vocab.txt": (5207, "8fe6871fa1df0813fee690d5e5ba8dfd7a66f028b12fce32ab7d51a1d1704e6f"),
    "LICENSE": (10378, "65e8ba6069b1263ce3a473e2e466a07e68c8d85c6b4c3805616eb3e357af1008"),
    "NOTICE": (67, "5fc60716a9ba57f3792e71ed776b4065671c64d0c2db716698f4d646ad833eb1"),
}

# The same model with its weights in a file of their own, made here once from
# the download, which it replaces. The runtime maps such a file instead of
# copying it, so the weights are not memory of ours: the system can drop them
# and read them again. 60 MB held in place of 240, and loaded six times sooner.
MAPPED = "mapped"
MAPPED_FILE = "model.onnx"
WEIGHTS_FILE = "model.data"

RATE = 16000
CHUNK = 2560                    # 160 ms: every run of the graph takes exactly this
END_OF_UTTERANCE = (1024, 1025)  # <EOU>, <EOB>
BLANK = 1026
# A download or load that failed is tried again on a dictation after this long.
RETRY_S = 600
# The longest a recording waits for a downloaded model to load.
LOAD_WAIT_S = 15


def folder():
    from .config import get_data_dir
    return os.path.join(get_data_dir(), "live-words")


def _mapped_model():
    return os.path.join(folder(), MAPPED, MAPPED_FILE)


def _have(name) -> bool:
    return (os.path.isfile(os.path.join(folder(), name))
            or (name == MODEL_FILE and os.path.isfile(_mapped_model())))


def downloaded() -> bool:
    return all(map(_have, FILES))


def english(language: str) -> bool:
    return (language or "").lower().startswith("en")


_session = None                 # (onnxruntime session, output names, vocab)
_preparing = False
_prepared = threading.Event()   # the last download or load ended, either way
_failed_at = 0.0
_lock = threading.Lock()


def _download():
    from .download_utils import fetch_file, with_retries
    for name, (_size, sha) in FILES.items():
        path = os.path.join(folder(), name)
        if not _have(name):
            url = f"https://huggingface.co/{REPO}/resolve/{COMMIT}/{name}"
            with_retries(functools.partial(fetch_file, url, path, timeout=60,
                                           expected_sha256=sha), name, None)


def _options():
    import onnxruntime as ort
    options = ort.SessionOptions()
    # One core is four times faster than real time; the dictation's own
    # engine keeps the rest.
    options.intra_op_num_threads = 1
    options.inter_op_num_threads = 1
    return options


def _open(path, options):
    import onnxruntime as ort
    return ort.InferenceSession(path, options, providers=["CPUExecutionProvider"])


def _make_mapped():
    """Write the MAPPED model from the downloaded one. In a folder of its own
    that is renamed when whole, so one cut short is never loaded."""
    import onnxruntime as ort
    unfinished = os.path.join(folder(), MAPPED + ".part")
    shutil.rmtree(unfinished, ignore_errors=True)
    os.makedirs(unfinished)
    options = _options()
    # Extended, not all: the rest is specific to this processor.
    options.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_EXTENDED
    options.optimized_model_filepath = os.path.join(unfinished, MAPPED_FILE)
    options.add_session_config_entry(
        "session.optimized_model_external_initializers_file_name", WEIGHTS_FILE)
    options.add_session_config_entry(
        "session.optimized_model_external_initializers_min_size_in_bytes", "1024")
    _open(os.path.join(folder(), MODEL_FILE), options)
    for name in (MAPPED_FILE, WEIGHTS_FILE):
        with open(os.path.join(unfinished, name), "rb") as f:
            os.fsync(f.fileno())
    shutil.rmtree(os.path.join(folder(), MAPPED), ignore_errors=True)
    os.rename(unfinished, os.path.join(folder(), MAPPED))


def _open_mapped():
    options = _options()
    # Prepacking copies the weights, which is what mapping them avoids. It
    # costs 5 ms more per 160 ms of audio, and one word in a thousand.
    options.add_session_config_entry("session.disable_prepacking", "1")
    return _open(_mapped_model(), options)


def _load():
    original = os.path.join(folder(), MODEL_FILE)
    try:
        if not os.path.isfile(_mapped_model()):
            _make_mapped()
        sess = _open_mapped()
    except Exception as e:
        logger.info(f"The live words' model can't be mapped: {error_without_words(e)}")
        # Without the download beside it, the next try fetches that again.
        for name in (MAPPED, MAPPED + ".part"):
            shutil.rmtree(os.path.join(folder(), name), ignore_errors=True)
        sess = _open(original, _options())
    else:
        if os.path.isfile(original):
            os.remove(original)
    with open(os.path.join(folder(), "vocab.txt"), encoding="utf-8") as f:
        vocab = [line.rstrip("\n") for line in f]
    return sess, [o.name for o in sess.get_outputs()], vocab


def _prepare():
    global _session, _preparing, _failed_at
    try:
        if not downloaded():
            logger.info("Word-by-word live transcript: downloading its English model (194 MB)")
            _download()
        started = time.monotonic()
        loaded = _load()
        memory.give_back()              # what loading alone needed
        with _lock:
            _session = loaded
        logger.info(f"Word-by-word live transcript ready in {time.monotonic() - started:.2f}s")
    except Exception as e:
        _failed_at = time.monotonic()
        logger.warning("Word-by-word live transcript unavailable for now, the windowed "
                       f"preview stands in: {error_without_words(e)}")
    finally:
        _preparing = False
        _prepared.set()


def session():
    """The loaded model, or None while it downloads or loads (begun here, in
    the background, once; again RETRY_S after a failure)."""
    global _preparing
    with _lock:
        if _session is not None or _preparing:
            return _session
        if _failed_at and time.monotonic() - _failed_at < RETRY_S:
            return None
        _preparing = True
        _prepared.clear()
    threading.Thread(target=_prepare, daemon=True, name="tt-live-words").start()
    return None


def release():
    """Let go of the model (Power Saving); the next dictation loads it again."""
    global _session
    with _lock:
        _session = None


def _initial_state():
    return {
        "audio_cache": np.zeros([160], np.float32),
        "mel_cache": np.full([1, 128, 9], np.log(np.float32(2.0 ** -24)), np.float32),
        "cache_last_channel": np.zeros([1, 17, 70, 512], np.float32),
        "cache_last_time": np.zeros([1, 17, 512, 8], np.float32),
        "cache_last_channel_len": np.zeros([1], np.int64),
        "pred_h": np.zeros([1, 640], np.float32),
        "pred_c": np.zeros([1, 640], np.float32),
        "last_token": np.array([BLANK], np.int64),
    }


class Decoder:
    """One stream's words, from 160 ms pieces of 16 kHz audio fed in order."""

    def __init__(self, loaded):
        self._sess, self._names, self._vocab = loaded
        self._state = _initial_state()
        self._runs = 0
        # [seconds from the stream's start the word began, word, whether an
        # utterance ended on it]
        self.words = []

    def feed(self, chunk) -> bool:
        """Hear *chunk* (CHUNK float samples); whether the words changed."""
        out = dict(zip(self._names, self._sess.run(None, {**self._state, "audio": chunk}),
                       strict=True))
        for name in self._state:
            self._state[name] = out[name + "_out"]
        count = int(out["num_tokens"][0])
        for token, frame in zip(out["tokens"][:count], out["token_frames"][:count], strict=True):
            if token in END_OF_UTTERANCE:
                if self.words:
                    self.words[-1][2] = True
                continue
            piece = self._vocab[token]
            if piece.startswith("▁") or not self.words or self.words[-1][2]:
                self.words.append([(2 * self._runs + int(frame)) * 0.08, piece.lstrip("▁"), False])
            else:
                self.words[-1][1] += piece
        self._runs += 1
        return count > 0

    def text(self) -> str:
        """The words to show: each utterance starts with a capital and ends
        with a period."""
        out, starts = [], True
        for _start, word, ends in self.words:
            out.append((word[:1].upper() + word[1:] if starts else word) + ("." if ends else ""))
            starts = ends
        return " ".join(out)

    def settled(self) -> int:
        """How many words can't change any more: all but one still being
        heard, unless an utterance ended on it."""
        if self.words and self.words[-1][2]:
            return len(self.words)
        return max(0, len(self.words) - 1)


class Stream:
    """Feeds a recording's microphone blocks (int16 bytes at *rate*) to a
    Decoder on a thread of its own and hands each new text to *show*."""

    def __init__(self, loaded, rate, show, settle=None):
        # None: still loading, and the blocks wait in the queue (_run).
        self._decoder = Decoder(loaded) if loaded is not None else None
        self._rate = rate
        self._show = show
        # Given each run of words that can't change any more, as
        # [(start seconds, word)], when typing them as they are said.
        self._settle = settle
        self._settled = 0
        self._blocks = queue.SimpleQueue()
        threading.Thread(target=self._run, daemon=True, name="tt-live-stream").start()

    def feed(self, block: bytes):
        """From the audio callback: only a put, never a wait."""
        self._blocks.put(block)

    def close(self):
        self._blocks.put(None)

    def _run(self):
        from .resampling import resample
        # 160 ms at the microphone's rate; every common rate makes it whole.
        step = self._rate * CHUNK // RATE
        pending = np.zeros(0, np.float32)
        changed = False
        try:
            if self._decoder is None:
                _prepared.wait(LOAD_WAIT_S)
                loaded = session()
                if loaded is None:
                    return
                self._decoder = Decoder(loaded)
            while (block := self._blocks.get()) is not None:
                pending = np.concatenate(
                    [pending, np.frombuffer(block, np.int16).astype(np.float32) / 32768.0])
                while len(pending) >= step:
                    piece, pending = pending[:step], pending[step:]
                    changed |= self._decoder.feed(resample(piece, self._rate, RATE))
                # Behind (a busy processor): catch up before drawing.
                if changed and self._blocks.empty():
                    changed = False
                    self._show(self._decoder.text())
                    self._hand_on_settled()
        except Exception as e:
            logger.warning(f"Word-by-word live transcript stopped: {error_without_words(e)}")


    def _hand_on_settled(self):
        settled = self._decoder.settled()
        if self._settle is not None and settled > self._settled:
            self._settle([(start, word) for start, word, _ends
                          in self._decoder.words[self._settled:settled]])
            self._settled = settled


def start(rate, show, settle=None):
    """A Stream for a new recording, or None when the model can't be had for
    it: still downloading, or failed. One only loading (the first dictation,
    and the first after Power Saving) is waited for, then catches up."""
    loaded = session()
    if loaded is None and not (_preparing and downloaded()):
        return None
    return Stream(loaded, rate, show, settle)
