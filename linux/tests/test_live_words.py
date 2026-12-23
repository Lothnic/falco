import numpy as np

from localdictation.live_words import LiveWords, from_a_quiet_start


def test_a_window_starts_at_its_quietest_moment_after_a_short_silence():
    rate = 100
    loud, quiet = np.ones(50, np.float32), np.zeros(10, np.float32)
    audio = np.concatenate([loud, quiet, loud, loud])
    trimmed = from_a_quiet_start(audio, rate)
    lead = int(rate * 0.3)
    assert not trimmed[:lead].any()
    # The cut lands in the pause, so the words after it are kept whole.
    assert len(trimmed) - lead == len(audio) - 50


def test_words_two_passes_agree_on_stay_put_while_the_tail_moves():
    live = LiveWords()
    assert live.update("Meet me", slid=False) == "Meet me"
    assert live.stable == ""
    assert live.update("Meet me on Mon", slid=False) == "Meet me on Mon"
    assert live.stable == "Meet me"
    # A later pass rewording a stable word doesn't redraw it.
    assert live.update("Meat me on Monday at", slid=False) == "Meet me on Monday at"
    assert live.stable == "Meet me on"


def test_a_sliding_window_is_spliced_onto_the_stable_words():
    live = LiveWords()
    live.update("please send the report to the team", slid=False)
    live.update("please send the report to the team by", slid=False)
    assert live.stable == "please send the report to the team"
    # The window has moved on: it now starts mid-sentence.
    shown = live.update("the report to the team by Friday", slid=True)
    assert shown == "please send the report to the team by Friday"
    live.update("the report to the team by Friday morning", slid=True)
    assert live.stable == "please send the report to the team by Friday"


def test_a_window_overlapping_most_of_the_stable_words_continues_after_them():
    live = LiveWords()
    live.update("after early nightfall the lamps would light", slid=False)
    live.update("after early nightfall the lamps would light up", slid=False)
    assert live.stable == "after early nightfall the lamps would light"
    # The window lost only the first word; the stable end is mid-pass.
    shown = live.update("early nightfall the lamps would light up here. God", slid=True)
    assert shown == "after early nightfall the lamps would light up here. God"


def test_stable_words_never_shrink():
    live = LiveWords()
    live.update("one two three", slid=False)
    live.update("one two three four", slid=False)
    assert live.stable == "one two three"
    live.update("", slid=False)
    assert live.stable == "one two three"
