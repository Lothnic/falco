"""A sound server is not needed to collect these tests.

Importing sounddevice initializes PortAudio, which raises when no
PulseAudio or ALSA server is reachable (CI has none). The modules under
test import it at module scope, so a stub keeps collection working. The
tests that exercise audio behaviour replace the parts they use.

The log goes to a folder of its own (logger._log_dir), set before any module
under test sets its logger up: the fake dictations, mock processes and
failures the tests make otherwise land in the user's real log.
"""
import os
import sys
import tempfile
from unittest.mock import MagicMock

os.environ["TUXTALK_LOG_DIR"] = tempfile.mkdtemp(prefix="tuxtalk-test-log-")

try:
    import sounddevice  # noqa: F401
except Exception:       # no audio server here; the stub is enough
    _stub = MagicMock()
    _stub.PortAudioError = type("PortAudioError", (Exception,), {})
    sys.modules["sounddevice"] = _stub
