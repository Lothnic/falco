"""Launch at login on install.sh's layout starts the service from the command
every update keeps current, without opening the window."""
import sys

from localdictation import autostart, cli, config, self_update


def test_managed_install_starts_the_stable_command_in_the_background(monkeypatch):
    monkeypatch.setattr(config, "DEV_MODE", False)
    monkeypatch.setattr(autostart, "_appimage_command", lambda _prefer: None)
    monkeypatch.setattr(self_update, "is_managed_install", lambda: True)
    monkeypatch.setattr(self_update, "launcher", lambda: "/home/me/.local/bin/falco")
    assert autostart.get_launch_command() == "/home/me/.local/bin/falco --background"


def test_background_starts_the_tray_with_no_arguments(monkeypatch):
    seen = []
    monkeypatch.setattr(sys, "argv", ["falco", "--background"])
    monkeypatch.setattr(cli, "_tray_main", lambda argv: seen.append((argv, list(sys.argv))))
    cli.main()
    assert seen == [([], ["falco"])]
