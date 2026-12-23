from types import SimpleNamespace
from unittest.mock import Mock

from localdictation import recording, recording_state


def test_live_preview_limits_extra_recognition_to_the_recent_window(monkeypatch):
    rec = recording_state.Recording(samplerate=10, preview_generation=4)
    rec.frames = [b"\x01\x00" * 10] * 6
    overlay = Mock()
    submit = Mock()
    monkeypatch.setattr(recording, "indicator", overlay)
    monkeypatch.setattr(recording.dictation_worker, "idle", lambda: True)
    monkeypatch.setattr(recording.dictation_worker, "submit", submit)
    render = Mock()
    monkeypatch.setattr(recording, "_render_preview", render)

    recording._queue_preview(rec, 10)
    submit.assert_not_called()
    recording._queue_preview(rec, 10)
    submit.assert_called_once()
    submit.call_args.args[0]()
    render.assert_called_once_with(rec, overlay, 4, rec.frames[-4:],
                                   recording.PREVIEW_WINDOW_S, True)
    assert len(rec.frames) == 6


def test_per_word_preview_refreshes_sooner_over_a_longer_window(monkeypatch):
    from localdictation import live_words
    rec = recording_state.Recording(samplerate=10, preview_generation=4)
    rec.live_words = live_words.LiveWords()
    rec.frames = [b"\x01\x00" * 10] * 3
    submit = Mock()
    monkeypatch.setattr(recording, "indicator", Mock())
    monkeypatch.setattr(recording.dictation_worker, "idle", lambda: True)
    monkeypatch.setattr(recording.dictation_worker, "submit", submit)
    render = Mock()
    monkeypatch.setattr(recording, "_render_preview", render)

    recording._queue_preview(rec, 4)    # 0.4 s at 10 Hz
    submit.call_args.args[0]()
    # The whole recording fits the window: the pass hears it from the start.
    assert render.call_args.args[3:] == (rec.frames, live_words.WINDOW_S, False)


def test_per_word_preview_shows_the_stable_words_and_the_moving_tail(monkeypatch):
    from localdictation import live_words
    rec = recording_state.Recording(preview_generation=4)
    rec.live_words = live_words.LiveWords()
    monkeypatch.setattr(recording.rs, "state", SimpleNamespace(is_recording=True, current=rec))
    monkeypatch.setattr(recording.focused_window, "is_password", lambda: False)
    heard = iter(["Meet me", "Meet me on Mon", "Meat me on Monday"])
    monkeypatch.setattr(recording.engine, "preview_transcript", lambda _audio: next(heard))
    overlay = Mock()
    for _ in range(3):
        recording._render_preview(rec, overlay, 4, [b"\x01\x00"], live_words.WINDOW_S, False)
    assert overlay.set_preview.call_args.args == (4, "Meet me on Monday")


def test_live_preview_drops_results_after_recording_ends(monkeypatch):
    rec = recording_state.Recording(preview_generation=4)
    state = SimpleNamespace(is_recording=True, current=rec)
    monkeypatch.setattr(recording.rs, "state", state)
    monkeypatch.setattr(recording.focused_window, "is_password", lambda: False)
    overlay = Mock()

    def finish_during_preview(_audio):
        state.is_recording = False
        return "An old draft"

    monkeypatch.setattr(recording.engine, "preview_transcript", finish_during_preview)
    recording._render_preview(rec, overlay, 4, [b"\x01\x00"])
    overlay.set_preview.assert_not_called()


def test_prefetch_resolves_app_mode_before_starting_refinement(monkeypatch):
    from localdictation import dictation_text, refiner_prefetch
    rec = recording_state.Recording()
    rec.streamer = SimpleNamespace(committed='the report is ready')
    rec.stream_serial = 9
    monkeypatch.setattr(recording.live, 'ai_corrections', True)
    monkeypatch.setattr(recording.live, 'ai_engine', Mock())
    monkeypatch.setattr(recording.live, 'refiner_mode', 'auto')
    monkeypatch.setattr(recording.focused_window, 'window_class', lambda: 'com.slack.Slack')
    offer, refine = Mock(), Mock()
    monkeypatch.setattr(refiner_prefetch, 'offer', offer)
    monkeypatch.setattr(dictation_text, 'refine', refine)
    recording._prefetch_refinement(rec)
    args, kwargs = offer.call_args
    assert args[0] == 'the report is ready'
    assert args[2] == 9
    assert kwargs['key'] == dictation_text.refinement_key('formal')
    args[1](args[0])
    refine.assert_called_once_with('the report is ready', 'formal', on_preview=None)


def test_english_word_by_word_streams_from_the_first_block(monkeypatch):
    """With the streaming model ready, it takes the preview's place, even on
    an engine that can't preview (Parakeet on the graphics card), and hears
    what the microphone caught before the overlay came up."""
    rec = recording_state.Recording(samplerate=16000)
    rec.frames = [b"a", b"b"]
    stream = Mock()
    monkeypatch.setattr(recording.live, "live_preview_words", True)
    monkeypatch.setattr(recording.live, "numbers_language", "en")
    monkeypatch.setattr(recording.live_stream, "start", lambda rate, show, settle=None: stream)
    monkeypatch.setattr(recording.engine, "can_preview", lambda: False)
    recording._start_preview(rec, 4)
    assert rec.live_stream is stream and rec.preview_generation is None
    assert [c.args[0] for c in stream.feed.call_args_list] == [b"a", b"b"]
    recording.stop_stream_safely(rec)
    stream.close.assert_called_once()
    assert rec.live_stream is None


def test_word_by_word_falls_back_while_the_model_downloads(monkeypatch):
    rec = recording_state.Recording()
    monkeypatch.setattr(recording.live, "live_preview_words", True)
    monkeypatch.setattr(recording.live, "numbers_language", "en")
    monkeypatch.setattr(recording.live_stream, "start", lambda rate, show, settle=None: None)
    monkeypatch.setattr(recording.engine, "can_preview", lambda: True)
    recording._start_preview(rec, 4)
    assert rec.live_stream is None and rec.preview_generation == 4
    assert rec.live_words is not None
