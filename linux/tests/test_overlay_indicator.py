"""The optional overlay must not leave dictation without an indicator."""
import json
from threading import Lock
from unittest.mock import Mock

from localdictation.overlay_indicator import OverlayIndicator


def indicator(recording=True, generation=4):
    result = OverlayIndicator.__new__(OverlayIndicator)
    result._lock = Lock()
    result._recording = recording
    result._generation = generation
    result._checked_generation = -1
    result._available_generation = -1
    result._fallback_generation = -1
    result.fallback = Mock()
    return result


def test_old_availability_response_cannot_hide_current_fallback():
    overlay = indicator()
    overlay._hide_fallback_if_current(3)
    overlay.fallback.hide_indicator.assert_not_called()
    overlay._fallback_generation = 4
    overlay._hide_fallback_if_current(4)
    overlay.fallback.hide_indicator.assert_called_once()


def test_failed_overlay_restores_gtk_only_while_recording():
    overlay = indicator()
    overlay._restore_fallback_if_current(4)
    overlay.fallback.show_at_position.assert_called_once()
    overlay.fallback.start_recording.assert_called_once()
    overlay._recording = False
    overlay._restore_fallback_if_current(4)
    assert overlay.fallback.show_at_position.call_count == 1


def test_processing_never_hides_a_newer_recording():
    overlay = indicator(recording=False)
    overlay._send = Mock(return_value=True)
    token = overlay.begin_processing()
    assert token == 5
    overlay._recording = True
    overlay._generation += 1
    overlay.end_processing(token)
    assert [call.args[0] for call in overlay._send.call_args_list] == ["show", "processing"]


def test_processing_finishes_when_no_recording_overtook_it():
    overlay = indicator(recording=False)
    overlay._send = Mock(return_value=True)
    token = overlay.begin_processing()
    overlay.end_processing(token)
    assert [call.args[0] for call in overlay._send.call_args_list] == ["show", "processing", "hide"]


def test_start_does_not_flash_gtk_while_the_overlay_is_starting(monkeypatch):
    overlay = indicator(recording=False)
    overlay._send = Mock(return_value=True)
    overlay._available_generation = -1
    overlay._fallback_generation = -1
    monkeypatch.setattr('localdictation.overlay_indicator.GLib.timeout_add', lambda *args: 1)
    overlay.show_at_position()
    overlay.start_recording()
    overlay.fallback.show_at_position.assert_not_called()
    overlay.fallback.start_recording.assert_not_called()
    overlay._restore_fallback_if_current(overlay._generation)
    overlay.fallback.show_at_position.assert_called_once()


def test_a_slow_or_missing_overlay_gets_one_gtk_fallback():
    overlay = indicator(recording=True)
    overlay._fallback_after_timeout(4)
    overlay._fallback_after_timeout(4)
    overlay.fallback.show_at_position.assert_called_once()
    overlay.fallback.start_recording.assert_called_once()


def test_a_ready_overlay_does_not_show_fallback_after_timeout():
    overlay = indicator(recording=True)
    overlay._available_generation = 4
    overlay._fallback_after_timeout(4)
    overlay.fallback.show_at_position.assert_not_called()


def test_failed_sidecar_immediately_uses_fallback():
    overlay = indicator(recording=False)
    overlay._send = Mock(return_value=False)
    overlay.show_at_position()
    overlay.fallback.show_at_position.assert_called_once()
    overlay.fallback.start_recording.assert_called_once()


def test_preview_uses_the_current_generation_and_a_single_protocol_line():
    overlay = indicator()
    overlay._send = Mock()
    overlay._available_generation = 4
    draft = 'It said "hide"\nshow'
    overlay.set_preview(3, draft)
    overlay.set_preview(4, draft)
    overlay._recording = False
    overlay.set_preview(4, draft)
    overlay._send.assert_called_once()
    line = overlay._send.call_args.args[0]
    assert "\n" not in line
    assert json.loads(line.removeprefix("preview ")) == draft


def test_processing_preview_cannot_overwrite_a_new_recording_or_job():
    overlay = indicator(recording=False, generation=5)
    overlay._send = Mock()
    overlay.set_processing_preview(4, 'Old job')
    overlay.set_processing_preview(5, 'Current job')
    overlay._recording = True
    overlay.set_processing_preview(5, 'Recording started')
    overlay._send.assert_called_once_with('preview "Current job"')


def test_the_overlay_goes_through_xwayland_when_there_is_an_x_display(monkeypatch):
    from localdictation import overlay_indicator
    monkeypatch.setenv("WAYLAND_DISPLAY", "wayland-0")
    started = Mock()
    monkeypatch.setattr(overlay_indicator.subprocess, "Popen", started)
    monkeypatch.setattr(overlay_indicator.threading, "Thread", Mock())
    monkeypatch.setattr(overlay_indicator.atexit, "register", Mock())
    monkeypatch.setenv("DISPLAY", ":0")
    OverlayIndicator(Mock(), "phonon-overlay")
    assert "WAYLAND_DISPLAY" not in started.call_args.kwargs["env"]
    monkeypatch.delenv("DISPLAY")
    OverlayIndicator(Mock(), "phonon-overlay")
    assert started.call_args.kwargs["env"]["WAYLAND_DISPLAY"] == "wayland-0"
