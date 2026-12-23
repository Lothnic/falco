"""Small, explicit bridge between the dashboard window and the dictation service.

Requests are JSON on stdin and replies are JSON on stdout. Dictated text is
never placed in command-line arguments or logs.

With --serve it answers one request a line until stdin closes, so the window
keeps a single process instead of starting Python for every update.
"""
import functools
import hashlib
import html
import json
import os
import re
import sys

from . import __version__, ai_download, config, custom_words, history
from .dbus_service import DBUS_INTERFACE, DBUS_NAME, DBUS_PATH


def _service():
    import dbus
    bus = dbus.SessionBus()
    obj = bus.get_object(DBUS_NAME, DBUS_PATH, introspect=False)
    return dbus.Interface(obj, DBUS_INTERFACE)


def _plain(text):
    return html.unescape(re.sub(r"<[^>]*>", "", text)).replace("Preferences → Advanced", "Settings → Advanced")


@functools.cache
def _voice_commands():
    """The command reference as plain text. It never changes while running."""
    from . import commands_reference
    return [dict(group=section.group, section=section.title, phrase=" / ".join(command.said),
                 detail=_plain(command.result),
                 note=_plain(" ".join(x for x in (section.labs, section.note, command.note) if x)))
            for section in commands_reference.SECTIONS for command in section.commands]


def _usage(cfg):
    """Usage counts as the Usage page shows them: three periods and daily words."""
    from . import stats
    summary = stats.summary(stats.load(), typing_wpm=getattr(cfg, "typing_wpm", 40))

    def period(name):
        counts = summary[name]
        return dict(words=counts["words"], dictations=counts["dictations"],
                    time=stats.format_duration(counts["seconds"]),
                    saved=stats.format_duration(counts["saved"]))
    return dict(today=period("today"), week=period("week"), all=period("all"),
                streak=summary["streak"], wpm=summary["wpm"] or 0,
                daily=[dict(day=day.strftime("%a"), date=f"{day.day} {day:%b}", words=words)
                       for day, words in summary["daily"]])


def snapshot():
    from . import learned_words, refiner_offer, secure_input, settings_backup, ui_jobs, ui_settings, vocabulary
    cfg = config.load_config()
    data = {
        "version": __version__,
        "connected": False,
        "running": False,
        "recording": False,
        "engine": "",
        "error": "",
        "hotkey": cfg.hotkey,
        "toggle_hotkey": cfg.toggle_hotkey,
        "refiner": bool(cfg.ai_corrections),
        "refiner_installed": ai_download.is_installed(),
        "recent": history.get_timed_entries(),
        "settings": ui_settings.catalog(cfg),
        "job": ui_jobs.status(),
        "refiner_offer": refiner_offer.eligible(cfg),
        "usage": _usage(cfg),
        "commands": _voice_commands(),
    }
    rows, snippets = vocabulary.split_commands(custom_words.load(), config.load_custom_commands())
    data["words"] = [dict(word=word, phrases=phrases) for word, phrases in rows]
    data["snippets"] = [dict(phrase=phrase, text=text) for phrase, text in snippets.items()]
    data["learned_words"] = learned_words.words()
    data["restore_points"] = [dict(label=settings_backup.when_label(point.when), path=point.path)
                              for point in settings_backup.restore_points()]
    data["typing_access"] = bool(secure_input.is_installed())
    data["hotkey_helper"] = secure_input.running_version() or ""
    try:
        status = _service().GetStatus(timeout=1.5)
        data.update(connected=True, running=bool(status.get("service_running")),
                    recording=bool(status.get("recording")),
                    engine=str(status.get("engine", "")))
    except Exception:
        data["error"] = "Falco isn't running. Open it from your apps."
    return data


def execute(request):
    action = request.get("action", "snapshot")
    if action == "snapshot":
        return snapshot()
    if action == "refiner_offer":
        from . import refiner_offer, ui_jobs
        accept = request.get("accept")
        if not isinstance(accept, bool):
            raise ValueError("Choose Download or Not now.")
        if not accept:
            return refiner_offer.dismiss()
        if not refiner_offer.eligible(config.load_config()):
            raise ValueError("Your refiner setup changed. Check Settings → Refiner.")
        return ui_jobs.start("enable_refiner_acceleration")
    if action in ("start_service", "stop_service", "restart_service"):
        service = _service()
        if action == "start_service":
            service.StartService(timeout=2)
        elif action == "stop_service":
            service.StopService(timeout=2)
        else:
            service.RestartService(timeout=2)
        return {"ok": True}
    if action in ("save_settings", "download_models", "check_updates", "install_update",
                  "backup", "restore", "microphone_test", "hotkey_test", "setup_keyboard"):
        from . import ui_jobs, ui_settings
        if action == "save_settings":
            ui_settings.checked_changes(config.load_config(), request.get("changes"))
        return ui_jobs.start(action, {key: value for key, value in request.items() if key != "action"})
    if action == "cancel_job":
        from . import ui_jobs
        return ui_jobs.cancel()
    if action == "save_word":
        from . import vocabulary
        word, phrases, old = request.get("word"), request.get("phrases", []), request.get("old")
        if (not isinstance(word, str) or not isinstance(phrases, list)
                or not all(isinstance(x, str) for x in phrases)
                or old is not None and not isinstance(old, str)):
            raise ValueError("Enter a word and its alternate pronunciations.")
        vocabulary.save_word(word, phrases, old=old)
        return {"ok": True, "message": "Word saved."}
    if action == "remove_word":
        from . import vocabulary
        if not isinstance(request.get("word"), str):
            raise ValueError("Choose the word to remove.")
        vocabulary.remove_word(request["word"])
        return {"ok": True, "message": "Word removed."}
    if action in ("save_snippet", "remove_snippet"):
        from . import vocabulary
        commands = config.load_custom_commands()
        if config.custom_commands_unreadable():
            raise ValueError("Your snippets could not be read. Nothing was changed.")
        phrase, text = request.get("phrase"), request.get("text", "")
        if not isinstance(phrase, str) or not phrase.strip() or not isinstance(text, str):
            raise ValueError("Enter a trigger phrase and replacement text.")
        phrase = " ".join(phrase.split()).lower()
        if action == "save_snippet":
            old = request.get("old")
            if old is not None and not isinstance(old, str):
                raise ValueError("Choose the snippet to edit.")
            if phrase in commands and old != phrase:
                raise ValueError("This phrase is already in use. Edit its existing word or snippet first.")
            if vocabulary.is_risky(phrase):
                raise ValueError("Choose a more distinctive trigger than an everyday word.")
            if not text.strip():
                raise ValueError("Enter the text the snippet should type.")
            if old and old != phrase:
                commands.pop(old, None)
            commands[phrase] = text
        else:
            commands.pop(phrase, None)
        config.save_custom_commands(commands)
        return {"ok": True, "message": "Snippet saved." if action == "save_snippet" else "Snippet removed."}
    if action in ("clear_history", "clear_learned", "reset_stats", "clear_log"):
        if request.get("confirmed") is not True:
            raise ValueError("Confirm this action first.")
        if action == "clear_history":
            history.clear()
        elif action == "clear_learned":
            from . import learned_words
            learned_words.clear()
        elif action == "clear_log":
            from .logger import clear_log
            if not clear_log():
                raise RuntimeError("The log could not be cleared. Check file permissions and retry.")
        else:
            from . import stats
            stats.reset()
        return {"ok": True, "message": "Cleared."}
    if action == "copy":
        from .clipboard import copy_text
        text = request.get("text")
        if not isinstance(text, str) or not copy_text(text):
            raise RuntimeError("Couldn't copy the dictation to the clipboard.")
        return {"ok": True}
    raise ValueError("Unknown action")


def answer(request):
    """The reply to one request; an error becomes a reply too."""
    try:
        return execute(request)
    except Exception as exc:
        # The error is displayed to the user; avoid including transcript text.
        return {"ok": False, "error": str(exc) or "The action failed."}


def _sound_cards():
    try:
        with open("/proc/asound/cards", encoding="utf-8") as f:
            return f.read()
    except OSError:
        return ""


def _relist_microphones():
    """PortAudio lists devices once per process; have it look again."""
    try:
        import sounddevice
        sounddevice._terminate()
        sounddevice._initialize()
    except Exception:       # no PortAudio: the list stays "System default"
        pass


def serve(requests, replies):
    """Answer one JSON request a line until *requests* ends.

    "poll" is a snapshot that is left out when nothing changed since the
    "rev" the window already has, so an idle window has nothing to redraw."""
    cards = _sound_cards()
    for line in requests:
        try:
            request = json.loads(line)
            if not isinstance(request, dict):
                raise ValueError("Unknown action")
        except ValueError:
            reply = {"ok": False, "error": "The request could not be read."}
        else:
            if request.get("action") == "poll":
                if (now := _sound_cards()) != cards:
                    cards = now
                    _relist_microphones()
                reply = answer({"action": "snapshot"})
                if "version" in reply:
                    text = json.dumps(reply, ensure_ascii=False, sort_keys=True)
                    rev = hashlib.blake2b(text.encode("utf-8", "replace"), digest_size=8).hexdigest()
                    reply = {"same": True} if request.get("rev") == rev else {**reply, "rev": rev}
            else:
                reply = answer(request)
        replies.write(json.dumps(reply) + "\n")
        replies.flush()


def main():
    if "--serve" in sys.argv[1:]:
        # Only replies may reach the window's pipe: anything a library prints,
        # from Python or C, goes to stderr instead.
        with os.fdopen(os.dup(1), "w", encoding="utf-8") as replies:
            os.dup2(2, 1)
            sys.stdout = sys.stderr
            serve(sys.stdin, replies)
        return
    try:
        request = json.load(sys.stdin)
    except ValueError:
        response = {"ok": False, "error": "The request could not be read."}
    else:
        response = answer(request)
    print(json.dumps(response, ensure_ascii=False))


if __name__ == "__main__":
    main()
