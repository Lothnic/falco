"""Type words as you speak: on by default where it works, with no transcript
bar above the overlay while it is on."""
from types import SimpleNamespace
from unittest.mock import Mock

import pytest

from localdictation import config, live_settings, recording, recording_state, refiner_preview


@pytest.fixture
def applied(monkeypatch):
    for name, value in vars(live_settings).copy().items():
        if not name.startswith("__"):
            monkeypatch.setattr(live_settings, name, value)
    monkeypatch.setattr(live_settings.send_countdown, "configure", lambda _cfg: None)

    def apply(**changes):
        live_settings.apply(config.Settings(
            **{"dictation_language": "en", "ai_corrections": False, **changes}))
        return live_settings.type_live_words, live_settings.chunk_pause_seconds
    return apply


@pytest.mark.parametrize("changes, expected", [
    ({}, (True, 0.8)),                                  # brings its own pauses
    ({"type_live_words": False}, (False, 0.0)),
    ({"type_live_words": False, "chunked_dictation": True}, (False, 0.8)),
    ({"dictation_language": "hi"}, (False, 0.0)),       # the model hears English
    ({"injection_mode": "paste"}, (False, 0.0)),        # typing was turned down
])
def test_on_by_default_only_where_it_works(applied, changes, expected):
    assert applied(**changes) == expected


@pytest.mark.parametrize("typing", [True, False])
def test_the_bar_shows_only_without_live_typing(monkeypatch, typing):
    monkeypatch.setattr(recording.live, "type_live_words", typing)
    monkeypatch.setattr(recording.live, "rune_live_preview", True)
    for name, stand_in in {
            "open_input_stream": lambda *_a: None, "follow_system_default": lambda idx: idx,
            "pause_media_players": lambda: None, "indicator": Mock(),
            "engine": SimpleNamespace(model=object()), "tray_link": Mock(),
            "type_at_pause": Mock(), "beeps": Mock(),
            "_start_preview": Mock(), "_start_live_stream": Mock()}.items():
        monkeypatch.setattr(recording, name, stand_in)
    recording.tray_link.notify_recording_state.return_value = 0
    monkeypatch.setattr(recording.send_countdown, "recording_begins", lambda: (1, None))
    monkeypatch.setattr(recording.focused_window, "is_password", lambda: False)
    monkeypatch.setattr(recording.rs, "state", recording_state.RecordingState())
    rec = recording.start_recording(False, False, None)
    assert recording._start_preview.called is not typing
    if typing:
        recording._start_live_stream.assert_called_once_with(rec, None)

    overlay = Mock()
    with refiner_preview.processing(overlay, 5, rec.message):
        assert (refiner_preview.current() is None) is typing
