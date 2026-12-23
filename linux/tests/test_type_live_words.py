"""Type words as you speak: the streaming model's words go in as they are
said and make way for their phrase's own text."""
from unittest.mock import Mock

import pytest

from localdictation import recording, recording_state, type_at_pause, virtual_keyboard

WHERE = ("kate", ("tray", "7"))


@pytest.fixture
def keys(monkeypatch):
    backend = Mock()
    backend.type_text.return_value = True
    backend.backspaces.return_value = True
    monkeypatch.setattr(type_at_pause.keyboard_output, "output_backend", lambda: backend)
    monkeypatch.setattr(type_at_pause.focused_window, "look", lambda: WHERE)
    return backend


def test_words_go_in_and_are_taken_back_before_the_phrase(keys):
    rec = recording_state.Recording(live_typing=True)
    type_at_pause.type_live_words(rec, ["meet", "me"])
    type_at_pause.type_live_words(rec, ["at"])
    assert [c.args[0] for c in keys.type_text.call_args_list] == ["Meet me", " at"]
    type_at_pause.take_back_live_words(rec.message)
    keys.backspaces.assert_called_once_with(len("meet me at"))
    assert rec.message.live_typed == ""
    # Once only: the next phrase starts afresh, after the held-back mark.
    type_at_pause.take_back_live_words(rec.message)
    assert keys.backspaces.call_count == 1


def test_a_later_phrase_starts_with_a_space(keys):
    rec = recording_state.Recording(live_typing=True, chunks_submitted=1)
    type_at_pause.type_live_words(rec, ["then"])
    assert keys.type_text.call_args.args[0] == " then"


def test_nothing_typed_once_captured_or_cancelled(keys):
    rec = recording_state.Recording(live_typing=True, captured=True)
    type_at_pause.type_live_words(rec, ["late"])
    rec = recording_state.Recording(live_typing=True)
    rec.message.cancelled = True
    type_at_pause.type_live_words(rec, ["late"])
    keys.type_text.assert_not_called()


def test_left_in_place_when_another_window_has_the_focus(keys, monkeypatch):
    rec = recording_state.Recording(live_typing=True)
    type_at_pause.type_live_words(rec, ["hello"])
    monkeypatch.setattr(type_at_pause.focused_window, "look", lambda: ("firefox", ("tray", "9")))
    type_at_pause.take_back_live_words(rec.message)
    keys.backspaces.assert_not_called()


def test_partly_typed_words_are_never_taken_back(keys):
    """How many went in isn't known: erasing could eat the speaker's text."""
    keys.type_text.side_effect = virtual_keyboard.StoppedPartway("3 of 5", "a key failed")
    rec = recording_state.Recording(live_typing=True)
    type_at_pause.type_live_words(rec, ["hello", "there"])
    type_at_pause.take_back_live_words(rec.message)
    keys.backspaces.assert_not_called()
    assert rec.live_typing is False


def test_words_heard_before_the_last_cut_are_not_typed(monkeypatch):
    submit = Mock()
    monkeypatch.setattr(recording.dictation_worker, "submit", submit)
    rec = recording_state.Recording(samplerate=16000, live_typing=True, cut_samples=32000)
    recording._type_live(rec, [(1.7, "three"), (2.2, "no")])
    job = submit.call_args.args[0]
    assert job.args == (rec, ["no"])
    recording._type_live(rec, [(1.9, "late")])
    assert submit.call_count == 1


def test_esc_takes_the_words_back(monkeypatch):
    jobs = []
    monkeypatch.setattr(recording.dictation_worker, "submit", jobs.append)
    monkeypatch.setattr(recording, "indicator", None)
    monkeypatch.setattr(recording.tray_link, "notify_recording_state", lambda _on: 0)
    monkeypatch.setattr(recording, "_leave_held_send_unsent", lambda _rec: None)
    monkeypatch.setattr(recording.beeps, "beep", lambda *_a: None)
    rec = recording_state.Recording(live_typing=True)
    recording.cancel_recording(rec, False, False)
    assert jobs and jobs[0].func is type_at_pause.take_back_live_words
