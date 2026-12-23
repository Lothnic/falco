"""Per-word live transcript for the overlay: the words appear as they are spoken,
and the ones already settled stop changing.

Each pass re-hears the last WINDOW_S of the recording. A word two passes in
a row agree on becomes stable and is never redrawn; only the words after it
may still change (LocalAgreement-2, as in whisper_streaming). Once the
recording is longer than the window, a pass starts mid-speech and is lined
up with the stable words by streaming.splice().

Display only: what is typed still comes from the release's own pass.
Off unless live_preview_words is set in config.toml.
"""
import re

from .streaming import _join, splice, words

# How often a pass may start, and how much audio it hears. A pass of 8 s
# takes about 0.25 s on a desktop CPU with Parakeet int8; it runs only on an
# idle worker, so the most it can add to the release is one pass.
INTERVAL_S = 0.4
WINDOW_S = 8

_WORD = re.compile(r"\w+(?:['’-]\w+)*")

# Parakeet often hears nothing at all in a window that begins mid-word (11 of
# 40 sampled windows came back empty). Starting at the quietest moment of the
# window's first QUIET_SEARCH_S, after LEAD_SILENCE_S of silence, left 2 of 40.
QUIET_SEARCH_S = 2.0
LEAD_SILENCE_S = 0.3
_FRAME_S = 0.05


def from_a_quiet_start(audio, rate):
    """*audio* from its quietest moment near the start, after a short silence:
    a window cut mid-speech, made to start between words."""
    import numpy as np
    frame = int(rate * _FRAME_S)
    count = min(len(audio), int(rate * QUIET_SEARCH_S)) // frame
    start = 0
    if count > 1:
        energy = np.square(audio[:count * frame]).reshape(count, frame).mean(axis=1)
        start = int(energy.argmin()) * frame
    return np.concatenate([np.zeros(int(rate * LEAD_SILENCE_S), audio.dtype), audio[start:]])


def _after_words(text: str, count: int) -> str:
    """*text* after its first *count* words, with the space before the next."""
    matches = list(_WORD.finditer(text))
    if count <= 0:
        return text
    if count >= len(matches):
        return ""
    return text[matches[count - 1].end():]


def _upto_words(text: str, count: int) -> str:
    """*text*'s first *count* words, as written."""
    matches = list(_WORD.finditer(text))
    return text[:matches[count - 1].end()] if count else ""


def _after_stable_end(stable: str, heard: str):
    """*heard* after the last place the stable text's final words appear in
    it, or None when they don't. The window overlaps most of the stable text,
    so its end is somewhere inside the pass, not at its start."""
    said = words(stable)
    matches = list(_WORD.finditer(heard))
    found = [m.group().casefold() for m in matches]
    # ponytail: exact match of the last 4..2 words; one misheard word there
    # falls back to splice() until the next pass.
    for size in range(min(4, len(said)), 1, -1):
        end = said[-size:]
        for start in range(len(found) - size, -1, -1):
            if found[start:start + size] == end:
                return heard[matches[start + size - 1].end():]
    return None


class LiveWords:
    def __init__(self):
        self.stable = ""
        self._previous: list[str] = []

    def update(self, heard: str, slid: bool) -> str:
        """The text to show after a pass that heard *heard*; *slid* when the
        pass started after the recording's beginning."""
        heard = heard.strip()
        if slid:
            rest = _after_stable_end(self.stable, heard)
            full = _join(self.stable, rest).strip() if rest is not None \
                else splice(self.stable, heard)[0]
        else:
            # ponytail: the whole recording was heard, so its first words are
            # the stable ones, by position. A word split or merged there shifts
            # the preview by a word until the window slides; typing is unaffected.
            full = _join(self.stable, _after_words(heard, len(words(self.stable)))).strip()
        current = words(full)
        agreed = 0
        for a, b in zip(self._previous, current, strict=False):
            if a != b:
                break
            agreed += 1
        if agreed > len(words(self.stable)):
            self.stable = _upto_words(full, agreed)
        self._previous = current
        return full
