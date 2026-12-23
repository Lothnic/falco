"""Auto mode types the mark between two phrases instead of pasting it."""
from types import SimpleNamespace
from unittest.mock import Mock

from localdictation import delivery


def test_only_marks():
    assert delivery.only_marks(". ")
    assert delivery.only_marks(",")
    assert delivery.only_marks("? ")
    assert not delivery.only_marks("")
    assert not delivery.only_marks("ok")
    assert not delivery.only_marks(".  . ")
    assert not delivery.only_marks("(")


def _deliver(monkeypatch, text):
    monkeypatch.setattr(delivery.keyboard_output, "is_wayland_session", lambda: True)
    monkeypatch.setattr(delivery, "pastes_broken", lambda _cls: False)
    paste, typed = Mock(return_value=True), Mock(return_value=(text, True))
    monkeypatch.setattr(delivery, "_paste_whole", paste)
    monkeypatch.setattr(delivery, "_type_all", typed)
    monkeypatch.setattr(delivery, "_remember_delivered", lambda t, ok: "ok")
    where = SimpleNamespace(password=False, wm_class="gedit")
    delivery.deliver_text(text, "auto", where=where)
    return paste, typed


def test_a_mark_is_typed_and_words_are_pasted(monkeypatch):
    paste, typed = _deliver(monkeypatch, ". ")
    paste.assert_not_called()
    typed.assert_called_once()
    paste, typed = _deliver(monkeypatch, "Then we went home.")
    paste.assert_called_once()
    typed.assert_not_called()
