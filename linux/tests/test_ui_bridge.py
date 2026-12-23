"""The bridge between the dashboard window and the service only performs the
requested local operations, and tells the window what is really the case."""
import io
import json
from unittest.mock import Mock

import pytest

from localdictation import __version__, ui_bridge


@pytest.fixture
def service(monkeypatch):
    """A quiet setup with one word and one dictation, and a service to answer."""
    from localdictation import config, learned_words, secure_input, stats, ui_jobs
    cfg = config.Settings(hotkey="F8", toggle_hotkey="", ai_corrections=True)
    monkeypatch.setattr("localdictation.microphones._sound_devices", lambda: [])
    monkeypatch.setattr(ui_jobs, "status", lambda: {})
    monkeypatch.setattr(learned_words, "words", lambda: [])
    monkeypatch.setattr(stats, "load", lambda: {})
    monkeypatch.setattr("localdictation.settings_backup.restore_points", lambda: [])
    monkeypatch.setattr(secure_input, "running_version", lambda: None)
    monkeypatch.setattr(secure_input, "is_installed", lambda: False)
    monkeypatch.setattr(config, "load_custom_commands", lambda: {"para keet": "Parakeet", "sign off": "Bye,\nSam"})
    monkeypatch.setattr(ui_bridge.config, "load_config", lambda: cfg)
    monkeypatch.setattr(ui_bridge.ai_download, "is_installed", lambda model=None: False)
    monkeypatch.setattr(ui_bridge.custom_words, "load", lambda: ["Parakeet"])
    monkeypatch.setattr(ui_bridge.history, "get_timed_entries", lambda: [{"text": "Example", "at": 5}])
    monkeypatch.setattr(ui_bridge, "_sound_cards", lambda: "")
    service = Mock()
    service.GetStatus.return_value = {"service_running": True, "recording": False, "engine": "CPU"}
    monkeypatch.setattr(ui_bridge, "_service", lambda: service)
    return service


def test_snapshot_uses_service_and_reports_actual_refiner_state(service):
    data = ui_bridge.snapshot()
    assert data["version"] == __version__
    assert data["connected"] and data["running"]
    assert data["refiner"] and not data["refiner_installed"]
    assert data["recent"] == [{"text": "Example", "at": 5}]
    assert data["words"] == [{"word": "Parakeet", "phrases": ["para keet"]}]
    assert data["snippets"] == [{"phrase": "sign off", "text": "Bye,\nSam"}]
    assert (data["hotkey"], data["toggle_hotkey"]) == ("F8", "")
    assert len(data["usage"]["daily"]) == 14 and data["usage"]["all"]["words"] == 0


def test_a_missing_service_is_never_reported_as_running(service):
    service.GetStatus.side_effect = OSError("no bus")
    data = ui_bridge.snapshot()
    assert not data["connected"] and not data["running"] and not data["recording"]
    assert "isn't running" in data["error"]


def replies(*requests):
    out = io.StringIO()
    lines = [request if isinstance(request, str) else json.dumps(request) for request in requests]
    ui_bridge.serve(lines, out)
    return [json.loads(line) for line in out.getvalue().splitlines()]


def test_the_serving_bridge_sends_a_snapshot_only_when_it_changed(service):
    first = replies({"action": "poll", "rev": ""})[0]
    assert first["connected"] and first["rev"]
    assert replies({"action": "poll", "rev": first["rev"]}) == [{"same": True}]
    service.GetStatus.return_value = {"service_running": True, "recording": True, "engine": "CPU"}
    changed = replies({"action": "poll", "rev": first["rev"]})[0]
    assert changed["recording"] and changed["rev"] != first["rev"]


def test_a_bad_request_gets_an_error_and_the_bridge_keeps_serving(service):
    answers = replies("not json", "[1]", {"action": "dance"}, {"action": "clear_history"}, {"action": "poll"})
    assert [answer.get("ok") for answer in answers] == [False, False, False, False, None]
    assert all(answer["error"] for answer in answers[:4])
    assert answers[4]["version"] == __version__


def test_only_known_settings_can_change(service, monkeypatch):
    start = Mock()
    monkeypatch.setattr("localdictation.ui_jobs.start", start)
    for changes in (None, {"nonsense": 1}):
        with pytest.raises(ValueError):
            ui_bridge.execute({"action": "save_settings", "changes": changes})
    start.assert_not_called()


def test_words_are_checked_before_they_are_saved(monkeypatch):
    save = Mock()
    monkeypatch.setattr("localdictation.vocabulary.save_word", save)
    assert ui_bridge.execute({"action": "save_word", "word": "Parakeet"})["ok"]
    save.assert_called_once_with("Parakeet", [], old=None)
    with pytest.raises(ValueError):
        ui_bridge.execute({"action": "save_word", "word": None})
