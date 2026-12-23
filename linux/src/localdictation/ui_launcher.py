"""Route desktop and tray entry points into the same versioned dashboard window."""
import os
from pathlib import Path
import subprocess
import sys

from . import __version__


def binary():
    explicit = os.environ.get("PHONON_UI_BINARY")
    if explicit and os.access(explicit, os.X_OK):
        return explicit
    directory = Path(sys.prefix).parent / "bin"
    try:
        matches = (directory / "VERSION").read_text().strip() == __version__
    except OSError:
        matches = False
    executable = directory / "phonon-window"
    return str(executable) if matches and os.access(executable, os.X_OK) else None


def open_dashboard(page="settings", section=None):
    """The binary's private session socket raises an existing window if open."""
    if os.environ.get("FALCO_LEGACY_UI") == "1":
        return None
    executable = binary()
    if not executable:
        return None
    command = [executable, "--page", page]
    if section:
        command += ["--section", section]
    try:
        return subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL, start_new_session=True,
                                env={**os.environ, "PHONON_PYTHON": sys.executable,
                                     "PHONON_BRIDGE_MODULE": "localdictation.ui_bridge"})
    except OSError:
        return None
