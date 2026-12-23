"""Words typed as they were said stay on screen until their phrase's own text
is ready, and only what differs is replaced."""
from types import SimpleNamespace
from unittest.mock import Mock

import pytest

from localdictation import (
    delivery,
    pipeline,
    recording,
    recording_state,
    refiner_prefetch,
    type_at_pause,
    virtual_keyboard,
)

WHERE = ("kate", ("tray", "7"))


@pytest.fixture
def box(monkeypatch):
    """A text box behind the keyboard: what is in it, and each key's kind."""
    box = SimpleNamespace(text="", keys=[], gives_up=None)

    def type_text(text):
        if box.gives_up:
            raise virtual_keyboard.GaveUp(box.gives_up)
        box.text += text
        box.keys.append(("type", text))
        return True

    def backspaces(count):
        box.text = box.text[:-count] if count else box.text
        box.keys.append(("erase", count))
        return True

    def send_keys(events, **_kw):
        if box.gives_up:
            raise virtual_keyboard.GaveUp(box.gives_up)
        return backspaces(len(events) // 2)

    def paste_text(text):
        box.keys.append(("clipboard", box.text))
        action = delivery.keyboard_output.this_thread.before_paste
        if action is not None:
            action()
        box.text += text
        box.keys.append(("paste", text))
        return True

    keyboard = delivery.keyboard_output
    backend = SimpleNamespace(type_text=type_text, backspaces=backspaces, typeable=lambda t: t)
    monkeypatch.setattr(keyboard, "output_backend", lambda: backend)
    monkeypatch.setattr(keyboard, "send_keys", send_keys)
    monkeypatch.setattr(keyboard, "paste_text", paste_text)
    monkeypatch.setattr(keyboard, "is_wayland_session", lambda: True)
    monkeypatch.delenv("FLATPAK_ID", raising=False)
    window = delivery.focused_window
    monkeypatch.setattr(window, "look", lambda *_a: WHERE)
    monkeypatch.setattr(window, "is_password", lambda *_a: False)
    monkeypatch.setattr(delivery.rs, "state", recording_state.RecordingState())
    return box


def live(box, words, owed=""):
    message = recording_state.Message(live_typed=words, live_where=WHERE, live_owed=owed)
    box.text += words
    return message


def test_only_what_differs_is_replaced(box):
    box.text = "Before. "
    message = live(box, "Meet me on friday")
    assert delivery.inject_text("Meet me on Friday. ", "auto", message=message) == "ok"
    assert box.text == "Before. Meet me on Friday. "
    assert box.keys == [("erase", 6), ("type", "Friday. ")]
    assert (message.live_typed, message.live_owed) == ("", "")
    assert delivery.rs.state.last_inserted_text == "Meet me on Friday. "


def test_the_mark_owed_before_them_goes_in_with_the_text(box):
    box.text = "It works"
    message = live(box, ", but slowly", owed=", ")
    delivery.inject_text("but slowly on battery", "auto", message=message)
    assert box.text == "It works, but slowly on battery"
    assert box.keys == [("type", " on battery")]
    # Undo takes back this phrase, not the mark.
    assert delivery.rs.state.last_inserted_text == "but slowly on battery"


def test_long_text_is_pasted_and_the_words_stay_until_it_is_ready(box):
    message = live(box, "so this is what we said")
    final = "This is what we said, and then quite a lot more was heard after it."
    delivery.inject_text(final, "auto", message=message)
    assert box.text == final
    assert box.keys[0] == ("clipboard", "so this is what we said")


def test_lines_go_in_the_ordinary_way_after_the_words_are_gone(box, monkeypatch):
    deliver = Mock(return_value="ok")
    monkeypatch.setattr(delivery, "deliver_text", deliver)
    message = live(box, "one two")
    delivery.inject_text("One\nTwo", "auto", message=message)
    assert box.text == ""
    assert deliver.call_args.args[0] == "One\nTwo"


def test_esc_before_anything_changed_still_takes_the_words_back(box):
    message = live(box, "meet me")
    message.cancelled, box.gives_up = True, "cancelled"
    assert delivery.inject_text("meet me there", "auto", message=message) == "cancelled"
    box.gives_up = None
    type_at_pause.take_back_live_words(message)
    assert box.text == ""


def test_taken_back_the_phrase_before_still_gets_its_mark(box):
    box.text = "It works"
    message = live(box, " undo that", owed=". ")
    delivery.rs.state.last_inserted_text = "It works. "
    type_at_pause.take_back_live_words(message)
    assert box.text == delivery.rs.state.last_inserted_text == "It works. "


@pytest.mark.parametrize("raw, stays", [
    ("Meet me on Friday.", True), ("Delete the last sentence.", False),
    ("Send it, press enter.", False), (None, False)])
def test_a_command_finds_the_words_gone(box, raw, stays):
    message = live(box, "said")
    pipeline._clear_for_a_command(raw, SimpleNamespace(message=message))
    assert box.text == ("said" if stays else "")


@pytest.mark.parametrize("mark, shown", [
    (".", ". He tells us"), (",", ", he tells us"), ("", " he tells us")])
def test_the_mark_before_live_words_shows_early(box, monkeypatch, mark, shown):
    monkeypatch.setattr(type_at_pause.engine, "on_graphics_card", lambda: True)
    monkeypatch.setattr(type_at_pause, "_heard_in_context", lambda *_a: (mark, ""))
    monkeypatch.setattr(type_at_pause.live, "chunk_cfg", SimpleNamespace(language=None))
    rec = recording_state.Recording(live_typing=True, chunks_submitted=1, frames=[b"\0\0"])
    rec.message.held_mark = {"mark": ".", "chunk": 1}
    type_at_pause.type_live_words(rec, ["he", "tells"])
    assert box.text == " he tells"
    type_at_pause.type_live_words(rec, ["us"])
    assert box.text == rec.message.live_typed == shown


def test_live_words_are_written_as_their_text_will_be(box):
    rec = recording_state.Recording(live_typing=True)
    type_at_pause.type_live_words(rec, ["well", "i", "think", "i'm", "in"])
    assert box.text == "Well I think I'm in"
    # "us, " ended on its own space.
    delivery.rs.state.last_inserted_text = "before us, "
    rec = recording_state.Recording(live_typing=True, chunks_submitted=1)
    type_at_pause.type_live_words(rec, ["then"])
    assert box.text.endswith("inthen")


def test_a_phrase_is_refined_once_in_its_pause(monkeypatch):
    started = []
    monkeypatch.setattr(recording.threading, "Thread",
                        lambda **kw: SimpleNamespace(start=lambda: started.append(kw)))
    monkeypatch.setattr(recording.engine, "on_graphics_card", lambda: True)
    monkeypatch.setattr(recording.live, "ai_corrections", True)
    monkeypatch.setattr(recording.live, "ai_engine", object())
    rec = recording_state.Recording(frames=[b"\0\0"])
    for silence in (0.0, 0.2, 0.3, 0.4, 0.0, 0.3):
        recording._guess_at_pause(rec, SimpleNamespace(silence_time=silence, speech_time=1.0))
    assert len(started) == 2


def test_the_guess_is_used_only_for_the_same_text(monkeypatch):
    monkeypatch.setattr(recording.live, "ai_corrections", True)
    monkeypatch.setattr(recording.live, "ai_engine", object())
    monkeypatch.setattr(recording.live, "refiner_mode", "minimal")
    monkeypatch.setattr(recording.engine, "transcribe", lambda *_a: "Meet me on friday.")
    from localdictation import dictation_text
    monkeypatch.setattr(dictation_text, "refine", lambda *_a, **_k: "Meet me on Friday.")
    rec = recording_state.Recording(frames=[b"\0\0" * 100], stream_serial=refiner_prefetch.begin())
    recording._guess_refinement(rec, rec.frames)
    key = dictation_text.refinement_key("minimal")
    take = refiner_prefetch.take
    assert take("Meet me on friday.", rec.stream_serial, key=key, wait=5) == "Meet me on Friday."
    assert take("Meet me on friday then.", rec.stream_serial, key=key) is None
