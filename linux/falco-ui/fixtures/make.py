"""Write snapshot.json: what the bridge would report on a computer in ordinary
use. The window's tests and screenshots are drawn from it.

    PYTHONPATH=linux/src python linux/falco-ui/fixtures/make.py
"""
import json
from pathlib import Path

from localdictation import __version__, config, ui_bridge, ui_settings


def snapshot():
    # Not this computer's microphones: the file must come out the same anywhere.
    ui_settings.microphone_choices = lambda: [("", "System default"), ("USB Microphone", "USB Microphone")]
    # Nor whether it has a battery, which decides if memory is freed when idle.
    cfg = config.Settings(hotkey="F8", toggle_hotkey="F9", ai_corrections=True, auto_timeout_enabled=True)
    day = 24 * 3600
    now = 1_766_500_000
    words = [310, 0, 0, 82, 455, 120, 0, 640, 96, 0, 214, 819, 309, 651]
    names = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"]
    return {
        "version": __version__, "connected": True, "running": True, "recording": False,
        "engine": "Parakeet on the CPU", "error": "", "hotkey": "F8", "toggle_hotkey": "F9",
        "refiner": True, "refiner_installed": True, "refiner_offer": False,
        "typing_access": True, "hotkey_helper": "",
        "recent": [
            {"text": "Let's move the design review to Friday morning, so everyone has time to read the draft first.", "at": now},
            {"text": "Could you send me the notes from yesterday's call?", "at": now - 420},
            {"text": "Milk\nCoffee\nTwo lemons", "at": now - 3900},
            {"text": "The build fails because the cache still has the old header. Clear it, run the tests again, and tell me if the third one passes this time.", "at": now - 9000},
            {"text": "मीटिंग कल सुबह दस बजे है।", "at": now - 12000},
            {"text": "Thanks, that works for me.", "at": now - day},
            {"text": "Remind me to water the plants before we leave.", "at": now - day - 900},
            {"text": "I think the second option reads better.", "at": None},
        ],
        "words": [
            {"word": "Falco", "phrases": ["falcon", "fall co"]},
            {"word": "Parakeet", "phrases": []},
            {"word": "PostgreSQL", "phrases": ["post grass", "postgres q l"]},
        ],
        "snippets": [
            {"phrase": "my address", "text": "12 Example Street, Springfield"},
            {"phrase": "sign off", "text": "Best regards,\nSam"},
        ],
        "learned_words": ["Vulkan", "Wayland", "Aiko"],
        "settings": ui_settings.catalog(cfg),
        "job": {},
        "usage": {
            "today": {"words": 651, "dictations": 78, "time": "5 min", "saved": "10 min"},
            "week": {"words": 2089, "dictations": 186, "time": "15 min", "saved": "37 min"},
            "all": {"words": 8741, "dictations": 581, "time": "1 hr 13 min", "saved": "2 hr 25 min"},
            "streak": 4, "wpm": 119,
            "daily": [{"day": names[i % 7], "date": f"{10 + i} Dec", "words": n} for i, n in enumerate(words)],
        },
        "restore_points": [
            {"label": "Today at 14:02", "path": "/example/1"},
            {"label": "Yesterday at 09:30", "path": "/example/2"},
        ],
        "commands": ui_bridge._voice_commands(),
    }


if __name__ == "__main__":
    text = json.dumps(snapshot(), ensure_ascii=False, indent=1) + "\n"
    Path(__file__).with_name("snapshot.json").write_text(text, encoding="utf-8")
