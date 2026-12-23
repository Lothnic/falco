"""What Falco lets go of when nobody is dictating."""
import re
import threading
from types import SimpleNamespace
from unittest.mock import Mock

import pytest

from localdictation import ai_download, ai_server, engine, live_stream, memory


@pytest.fixture
def server(monkeypatch):
    """An AI server that starts at once, with a process that is only pretended."""
    cfg = SimpleNamespace(refiner_model="phonon", refiner_acceleration=False)
    monkeypatch.setattr("localdictation.config.load_config", lambda: cfg)
    monkeypatch.setattr(ai_download, "is_installed", lambda _model: True)
    monkeypatch.setattr(ai_download, "model_path", lambda _model: "/target.gguf")
    monkeypatch.setattr(ai_server, "kill_orphaned_engines", lambda: None)
    monkeypatch.setattr(ai_server.engine_process, "OutputTail", Mock())
    monkeypatch.setattr(ai_server.engine_process, "answers", lambda *_: True)
    monkeypatch.setattr(ai_server.engine_process, "stop", Mock())
    server = ai_server.AIServer([])
    server._launcher = SimpleNamespace(
        popen=Mock(side_effect=lambda *_, **__: Mock(poll=lambda: None)), close=Mock())
    server._post = Mock(return_value="answer")
    server.start()
    assert server._ready.wait(2)
    return server


def started(server):
    return server._launcher.popen.call_count


def test_a_resting_server_is_stopped_and_the_next_request_brings_it_back(server):
    proc = server._proc
    server.rest()
    ai_server.engine_process.stop.assert_called_once_with(proc)
    assert server._proc is None and started(server) == 1
    assert server.ask([], 10, 1, "test") == "answer"
    assert started(server) == 2


def test_waking_twice_starts_one_server(server):
    server.rest()
    server.wake()
    server.wake()
    assert server.is_ready()
    assert started(server) == 2


def test_a_server_that_is_answering_does_not_rest(server):
    asked, answer = threading.Event(), threading.Event()

    def post(*_, **__):
        asked.set()
        answer.wait(2)
        return "answer"
    server._post = post
    thread = threading.Thread(target=server.ask, args=([], 10, 1, "test"))
    thread.start()
    assert asked.wait(2)
    server.rest()
    assert server._proc is not None
    answer.set()
    thread.join()
    server.rest()
    assert server._proc is None


def test_a_stopped_server_stays_stopped(server):
    server.rest()
    server.stop()
    assert not server.is_ready()
    assert started(server) == 1


def test_a_server_that_does_not_come_back_is_not_waited_for(server, monkeypatch):
    server.rest()
    monkeypatch.setattr(ai_download, "is_installed", lambda _model: False)
    monkeypatch.setattr(ai_server, "_WAKE_WAIT_S", 0.2)
    assert server.ask([], 10, 1, "test") is None
    assert server._waking is False


def test_old_prompts_are_not_kept(server):
    command = server._launcher.popen.call_args.args[0]
    assert command[command.index("--cache-ram") + 1] == "0"


def test_power_saving_rests_everything(monkeypatch):
    rested = threading.Event()
    model, give_back = Mock(), Mock()
    monkeypatch.setattr(engine, "model", model)
    monkeypatch.setattr(engine.live, "ai_engine", SimpleNamespace(rest=rested.set))
    monkeypatch.setattr(live_stream, "_session", object())
    monkeypatch.setattr(memory, "give_back", give_back)
    engine.rest(5)
    model.close.assert_called_once()
    assert rested.wait(2)
    assert engine.model is None and live_stream._session is None
    give_back.assert_called_once()


def private_mb():
    with open("/proc/self/smaps_rollup") as f:
        return int(re.search(r"Private_Dirty:\s+(\d+)", f.read())[1]) / 1024


def test_freed_memory_goes_back_to_the_system():
    # Small pieces, as a model's are: large ones go back by themselves. The last
    # one stays, which is what holds the rest in place.
    pieces = [bytes(100_000) + b"x" for _ in range(1500)]
    last = pieces[-1]
    held = private_mb()
    del pieces
    memory.give_back()
    assert held - private_mb() > 100
    assert last


class TestMappedModel:
    @pytest.fixture(autouse=True)
    def files(self, tmp_path, monkeypatch):
        monkeypatch.setattr(live_stream, "folder", lambda: str(tmp_path))
        for name in live_stream.FILES:
            (tmp_path / name).write_text("a\nb\n")
        self.dir = tmp_path
        self.opened = []

        def make():
            (tmp_path / live_stream.MAPPED).mkdir()
            (tmp_path / live_stream.MAPPED / live_stream.MAPPED_FILE).write_text("graph")

        def open_model(path, _options):
            self.opened.append(path)
            return SimpleNamespace(get_outputs=lambda: [])
        # onnxruntime is not needed to check which files are kept.
        monkeypatch.setattr(live_stream, "_options", Mock())
        monkeypatch.setattr(live_stream, "_make_mapped", make)
        monkeypatch.setattr(live_stream, "_open", open_model)

    def test_it_takes_the_downloads_place(self):
        live_stream._load()
        assert self.opened == [live_stream._mapped_model()]
        assert not (self.dir / live_stream.MODEL_FILE).exists()
        assert live_stream.downloaded()

    def test_the_download_is_used_when_it_cannot_be_made(self, monkeypatch):
        monkeypatch.setattr(live_stream, "_make_mapped", Mock(side_effect=OSError("disk full")))
        live_stream._load()
        assert self.opened == [str(self.dir / live_stream.MODEL_FILE)]
        assert live_stream.downloaded()

    def test_a_broken_one_is_dropped_and_downloaded_again(self, monkeypatch):
        live_stream._load()

        def broken(path, _options):
            raise ValueError(path)
        monkeypatch.setattr(live_stream, "_open", broken)
        with pytest.raises(ValueError):
            live_stream._load()
        assert not live_stream.downloaded()
