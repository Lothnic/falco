"""Keep Parakeet to Latin letters for someone who dictates in them.

Parakeet guesses the language from the sound and can't be told it. It knows
Russian, Ukrainian, Bulgarian and Greek, but not Hindi, so a Hindi word in an
English dictation can come out as the nearest Russian one ("आपका" as "апка").
Its vocabulary keeps those letters in pieces of their own, so the decoder is
stopped from choosing them: on the processor in its scores (parakeet_engine),
on the graphics chip in the model it loads (parakeet_gpu_worker), whose engine
has no setting for it.

This changes the letters, not what Parakeet understands: Hindi needs a model
that knows it.
"""
import ctypes
import mmap
import struct
import unicodedata

# Languages written in the blocked letters: someone who may speak one keeps them.
_CYRILLIC_OR_GREEK = frozenset({
    "be", "bg", "el", "kk", "ky", "mk", "mn", "ru", "sr", "tg", "uk"})

BLOCKED_SCORE = -1e4            # far below any score the model gives a piece

# The last layer's bias: one number added to each piece's score.
_SCORES_BIAS = b"joint.joint_net.2.bias"


def latin_only(cfg) -> bool:
    """Whether *cfg* belongs to someone who dictates only in other letters
    than Cyrillic and Greek. A language picked by hand decides. With automatic
    detection it's the one chosen at first run, unless the list detection is
    held to or the desktop's language is written in them; with none ever
    chosen, nothing is blocked."""
    from . import language_limit
    from .recommend import system_language
    if cfg.language_mode == "manual" and cfg.language:
        spoken = {cfg.language}
    else:
        spoken = {cfg.dictation_language, *language_limit.parse(cfg.auto_languages)} - {""}
        if not spoken:
            return False
        spoken.add(system_language())
    return not {code.lower()[:2] for code in spoken} & _CYRILLIC_OR_GREEK


def blocked_pieces(vocab) -> list:
    """The ids in *vocab* ({id: piece}) of the pieces with a Cyrillic or Greek letter."""
    return [i for i, piece in vocab.items()
            if any(unicodedata.name(c, "").startswith(("CYRILLIC", "GREEK")) for c in piece)]


def _model_vocab(data):
    """{id: piece} from a whisper.cpp Parakeet model file (parakeet_model_load)."""
    n_vocab, n_durations, n_mel, n_fb = (
        struct.unpack_from("<i", data, 4 * field)[0] for field in (1, 14, 16, 17))
    at = 4 * 18 + 4 * n_mel * n_fb                              # the mel filters
    at += 4 + 4 * struct.unpack_from("<i", data, at)[0]         # the window
    at += 4 * n_durations
    if struct.unpack_from("<i", data, at)[0] != n_vocab:
        raise ValueError("the vocabulary isn't where it should be")
    at += 4
    vocab = {}
    for i in range(n_vocab):
        size = struct.unpack_from("<I", data, at)[0]
        vocab[i] = data[at + 4:at + 4 + size].decode("utf-8", "replace")
        at += 4 + size
    return vocab


def block_in_model(data):
    """Block the pieces in *data*, a model file's bytes that can be written
    to. Raises ValueError or struct.error, with nothing changed, when it isn't
    laid out as expected."""
    vocab = _model_vocab(data)
    at = data.rfind(_SCORES_BIAS)
    # Before a tensor's name: its dimensions, its name's length, its type
    # (0: 32-bit floats), then its size.
    if at < 0 or struct.unpack_from("<3i", data, at - 16) != (1, len(_SCORES_BIAS), 0):
        raise ValueError("the last layer isn't where it should be")
    if struct.unpack_from("<i", data, at - 4)[0] <= len(vocab):
        raise ValueError("the last layer has too few scores")
    pieces = blocked_pieces(vocab)
    if not pieces:
        raise ValueError("no pieces to block")
    for piece in pieces:
        struct.pack_into("<f", data, at + len(_SCORES_BIAS) + 4 * piece, BLOCKED_SCORE)


def load_blocked(path, load):
    """load(address, size) with the model file *path* in memory and the pieces
    blocked. The mapping is private: the file stays as it is, and only the
    page that changed takes memory of its own."""
    with open(path, "rb") as f, mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_COPY) as data:
        block_in_model(data)
        buffer = (ctypes.c_char * len(data)).from_buffer(data)
        try:
            return load(ctypes.addressof(buffer), len(data))
        finally:
            del buffer          # or the mapping can't be closed
