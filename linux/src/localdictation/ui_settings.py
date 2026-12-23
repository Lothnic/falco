"""The editable settings contract shared by the dashboard and its service bridge.

Only fields in this catalog are writable. Internal migration flags and update
timestamps stay owned by the service. Values are validated before downloading
anything or touching the saved configuration.
"""
import math
import re
from dataclasses import asdict, fields, replace

from . import config
from .recommend import LANGUAGES

# (section, heading): the fields under it, in the order they are shown. A field is
# (key, visible label, explanation, needs); the dataclass supplies value types.
# *needs* names the setting that has to be on, "key" or "key=value", for the field
# to matter ("|" between alternatives); the window hides it until then.
_FIELDS = {
    ("general", "Dictation key"): (
        ("hotkey", "Hold to talk", "Hold this key while you speak.", ""),
        ("toggle_hotkey", "Press to start and stop", "Press once to start and again to finish.", ""),
        ("mode", "Recording mode", "How the dictation key behaves.", ""),
    ),
    ("general", "Command Mode"): (
        ("command_mode", "Use Command Mode", "Speak an instruction to rewrite the selected text or draft something new. Wayland only. Downloads the local AI if it is missing.", ""),
        ("command_hotkey", "Command Mode shortcut", "Press once to start and again to finish.", "command_mode"),
    ),
    ("general", "Other shortcuts"): (
        ("paste_last_hotkey", "Paste the last dictation", "Types your newest dictation again.", ""),
        ("voice_commands_hotkey", "Show voice commands", "Opens the list of things you can say.", ""),
    ),
    ("general", "Starting and stopping"): (
        ("launch_at_login", "Start when you sign in", "Falco is ready as soon as your desktop is.", ""),
        ("auto_timeout_enabled", "Free memory when idle", "Unloads the speech model and the local AI after a while without dictation. The next one loads them again.", ""),
        ("auto_timeout_minutes", "Minutes before unloading", "Must be greater than zero.", "auto_timeout_enabled"),
    ),
    ("general", "Window"): (
        ("window_theme", "Theme", "How this window looks.", ""),
    ),
    ("speech", "Recognition"): (
        ("model", "Speech model", "Parakeet for English and 24 European languages. Whisper for Hindi and the rest.", ""),
        ("device", "Runs on", "The CPU works everywhere. Vulkan uses a graphics card; CUDA needs NVIDIA.", ""),
    ),
    ("speech", "Language"): (
        ("language", "Dictation language", "Choose the language you speak, or let Falco detect it.", ""),
        ("auto_languages", "Only detect these languages", "Language codes with commas between them, such as en,hi. Empty allows all.", "language="),
    ),
    ("audio", "Sound"): (
        ("mic", "Microphone", "System default follows the input your desktop uses.", ""),
        ("beeps", "Recording sounds", "A sound when recording starts and finishes.", ""),
        ("notify", "Desktop notifications", "These may show part of what you dictated.", ""),
    ),
    ("audio", "While you speak"): (
        ("type_live_words", "Type words as you speak", "English only. Each word goes in as you say it, and is tidied up when you pause. Downloads a 194 MB model once. Turn it off if an app's autocomplete gets in the way.", ""),
        ("chunked_dictation", "Type at pauses", "Types each phrase when you pause instead of waiting for the end. Experimental.", ""),
        ("chunk_pause_seconds", "Pause length (seconds)", "Between 0.3 and 3, and shorter than the silence that stops a recording.", "type_live_words|chunked_dictation"),
        ("chunk_context_marks", "Punctuate across phrases", "Looks at the phrases around a pause when choosing punctuation.", "type_live_words|chunked_dictation"),
        ("streaming_dictation", "Start typing sooner", "Listens to finished phrases while you are still talking. Parakeet on the CPU only.", ""),
    ),
    ("audio", "Stopping by itself"): (
        ("auto_stop_silence", "Stop after silence", "Finishes a press-to-start recording when you stop talking.", ""),
        ("auto_stop_seconds", "Silence before stopping (seconds)", "Between 0.5 and 10.", "auto_stop_silence"),
    ),
    ("audio", "Other sound"): (
        ("pause_media", "Pause music and video", "While you are recording.", ""),
        ("resume_media", "Resume afterwards", "Only the players Falco paused.", "pause_media"),
        ("duck_audio", "Lower other sound", "The volume goes back when recording ends.", ""),
    ),
    ("refiner", "Cleaning up"): (
        ("ai_corrections", "Refine dictation", "A local AI fixes punctuation and slips. A missing model downloads before this is saved.", ""),
        ("refiner_model", "Refiner model", "Automatic uses Phonon for English and Gemma for Hindi.", "ai_corrections|voice_editing|command_mode"),
        ("refiner_mode", "Writing style", "Your wording is kept; the style fits where the text goes.", "ai_corrections"),
        ("refiner_acceleration", "Faster Phonon", "An optional 215 MB download. Turn it off if it is slower on your computer.", "ai_corrections|voice_editing|command_mode"),
        ("learn_words", "Learn corrected names", "Remembers names the refiner keeps correcting.", "ai_corrections"),
    ),
    ("refiner", "Editing by voice"): (
        ("voice_editing", "Rewrite selected text", "Hold Shift with the dictation key and say what to change. Experimental.", ""),
    ),
    ("text", "Spacing and punctuation"): (
        ("auto_space", "Space after dictation", "Ready for the next phrase.", ""),
        ("auto_period", "End with punctuation", "Adds a full stop where one belongs.", ""),
        ("smart_quotes", "Curly quotes", "Uses typographic quotation marks.", ""),
    ),
    ("text", "Wording"): (
        ("remove_fillers", "Remove fillers and repeats", "Takes out um, uh and words said twice by accident.", ""),
        ("numbers_as_digits", "Write numbers as digits", "In the languages that support it.", ""),
        ("numbers_small_as_words", "Spell out one to nine", "When the number stands alone.", "numbers_as_digits"),
        ("swiss_spelling", "Swiss German spelling", "Writes ss instead of ß.", ""),
    ),
    ("text", "Apps and code"): (
        ("adapt_to_app", "Adapt to the app in use", "Plain text in terminals and code editors.", ""),
        ("developer_mode", "Developer mode", "Writes spoken file names, casing and symbols as code.", ""),
    ),
    ("text", "How text goes in"): (
        ("injection_mode", "Insert text by", "Automatic picks typing or pasting to suit the app.", ""),
        ("key_delay", "Typing delay (milliseconds)", "Between 1 and 50. Raise it if an app drops letters.", ""),
        ("restore_clipboard", "Restore the clipboard", "Puts back what you had copied before a dictation was pasted.", ""),
        ("press_enter_after", "Press Enter afterwards", "Sends the message in chat apps, so use it with care.", ""),
        ("press_enter_delay", "Wait before Enter (seconds)", "Between 0 and 4. Tap the dictation key to stop it.", "press_enter_after"),
    ),
    ("appearance", "Recording overlay"): (
        ("recording_indicator", "Show the overlay", "A small meter at the bottom of the screen while Falco listens.", ""),
        ("rune_live_preview", "Show a live transcript", "Above the overlay. Hidden while words are typed as you speak.", "recording_indicator"),
        ("live_preview_words", "Word by word", "Shows each word as you say it. English downloads a 194 MB model once; other languages use more CPU.", "rune_live_preview"),
        ("indicator_sensitivity", "Meter sensitivity", "Between 0.5 and 2. Used by the simple overlay.", "recording_indicator"),
    ),
    ("appearance", "Simple overlay"): (
        ("indicator_position", "Position", "The simple overlay is used only when the usual one can't be shown.", "recording_indicator"),
        ("indicator_size", "Size", "", "recording_indicator"),
        ("indicator_style", "Style", "", "recording_indicator"),
        ("indicator_color_mode", "Color", "", "recording_indicator"),
        ("indicator_color", "Custom color", "In #RRGGBB format.", "indicator_color_mode=custom"),
        ("indicator_follows_window", "Stay beside the focused window", "", "recording_indicator"),
        ("indicator_offset_x", "Move sideways (pixels)", "Negative values move it left.", "recording_indicator"),
        ("indicator_offset_y", "Move up or down (pixels)", "Negative values move it up.", "recording_indicator"),
    ),
    ("advanced", "Voice control"): (
        ("voice_navigation", "Move and select by voice", "Move the cursor and select text. Experimental.", ""),
        ("open_apps", "Control apps by voice", "Open apps, switch windows and point with the mouse grid. Experimental.", ""),
    ),
    ("advanced", "Troubleshooting"): (
        ("log_transcripts", "Write dictated text to the log", "Off for privacy. Turn it on only while tracking down a problem.", ""),
    ),
    ("stats", "Counting"): (
        ("usage_stats", "Keep usage counts", "Numbers only. What you say is never stored here.", ""),
        ("typing_wpm", "Your typing speed (words a minute)", "Between 10 and 200. Used to estimate the time saved.", "usage_stats"),
    ),
    ("updates", "Updates"): (
        ("auto_check_updates", "Check for updates automatically", "Once a day, when Falco starts.", ""),
    ),
}
# Section, key, visible label, explanation, heading, needs.
CATALOG = tuple((section, key, label, hint, heading, needs)
                for (section, heading), group in _FIELDS.items()
                for key, label, hint, needs in group)
# Shown with a key recorder rather than a plain text field.
SHORTCUTS = {"voice_commands_hotkey", "paste_last_hotkey", "command_hotkey"}

MANAGED = {"language_mode", "last_update_check", "dictation_language",
           "recommend_notice_shown", "parakeet_update_offered", "refiner_acceleration_offered", "vulkan_slower"}
CHOICES = {
    "hotkey": [("", "Not configured"), *[(x, x) for x in config.HOTKEY_CHOICES]],
    "toggle_hotkey": [("", "Disabled"), *[(x, x) for x in config.HOTKEY_CHOICES]],
    "mode": [("hold", "Hold to talk"), ("toggle", "Press to start and stop")],
    "model": [(x, "Parakeet Ultra v3" if x == "parakeet-v3" else "Whisper " + x)
              for x in sorted(config.VALID_MODELS, key=lambda x: (x != "parakeet-v3", x))],
    "device": [("cpu", "CPU"), ("vulkan", "GPU · Vulkan"), ("cuda", "NVIDIA · CUDA")],
    "language": [("", "Detect automatically"), *LANGUAGES],
    "refiner_model": [("auto", "Automatic"), ("phonon", "Phonon English · 1.7B"),
                      ("gemma-3-1b", "Gemma 3 · 1B"), ("llama-3.2-1b", "Llama 3.2 · 1B")],
    "refiner_mode": list(config.REFINER_MODES.items()),
    "developer_mode": list(config.DEVELOPER_MODES.items()),
    "injection_mode": [("auto", "Automatic"), ("type", "Type with keyboard"), ("paste", "Clipboard paste")],
    "window_theme": [("dark", "Dark"), ("light", "Light"), ("system", "Same as the desktop")],
    "indicator_position": [(x, x.replace("-", " ").title()) for x in sorted(config.VALID_INDICATOR_POSITIONS)],
    "indicator_size": [(x, x.title()) for x in ("small", "medium", "large")],
    "indicator_style": [(x, x.title()) for x in sorted(config.VALID_INDICATOR_STYLES)],
    "indicator_color_mode": [("system", "Desktop accent"), ("custom", "Custom color")],
}


def microphone_choices():
    from .microphones import _sound_devices
    return [("", "System default"), *[(d["name"], d["name"]) for d in _sound_devices() or []
                                      if d.get("max_input_channels", 0) > 0]]


def catalog(settings):
    """Fully typed, ordered form metadata. No defaults are mistaken for live status."""
    rows = []
    microphones = microphone_choices()
    for section, key, label, hint, group, needs in CATALOG:
        value = getattr(settings, key)
        options = microphones if key == "mic" else CHOICES.get(key, [])
        if options and str(value) not in {x[0] for x in options}:
            options = [*options, (str(value), str(value))]
        rows.append(dict(section=section, key=key, label=label, hint=hint, group=group, needs=needs,
                         datatype="bool" if isinstance(value, bool) else "int" if isinstance(value, int) else "float" if isinstance(value, float) else "str",
                         kind="bool" if isinstance(value, bool) else "choice" if options else "shortcut" if key in SHORTCUTS else "text",
                         value=str(value).lower() if isinstance(value, bool) else str(value),
                         choices=[dict(value=a, label=b) for a, b in options]))
    return rows


def checked_changes(settings, changes):
    """Return a validated candidate; reject unknown keys and type coercion traps."""
    if not isinstance(changes, dict) or not changes:
        raise ValueError("No settings changes to save.")
    allowed = {row[1]: row[2] for row in CATALOG}
    values = asdict(settings)
    for key, value in changes.items():
        if key not in allowed:
            raise ValueError("Unknown or read-only setting.")
        current = values[key]
        if isinstance(current, bool):
            if not isinstance(value, bool):
                raise ValueError(f"{key} must be on or off.")
        elif isinstance(current, int):
            if isinstance(value, bool) or not isinstance(value, int):
                raise ValueError(f"{key} must be a whole number.")
        elif isinstance(current, float):
            if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value):
                raise ValueError(f"{key} must be a finite number.")
        elif not isinstance(value, str) or len(value) > 4096:
            raise ValueError(f"{key} must be text of at most 4096 characters.")
    if "indicator_color" in changes and not re.fullmatch(r"#[0-9a-fA-F]{6}", changes["indicator_color"]):
        raise ValueError("Enter a color in #RRGGBB format.")
    for key in ("hotkey", "toggle_hotkey"):
        if key in changes and changes[key] and changes[key] not in config.HOTKEY_CHOICES:
            raise ValueError("Choose a supported dictation shortcut.")
    from .hotkey_keys import parse_hotkey_combo
    for key, example in (("voice_commands_hotkey", "Ctrl+Alt+V"),
                         ("paste_last_hotkey", "Ctrl+Alt+P"),
                         ("command_hotkey", "Ctrl+Alt+C")):
        if key in changes and changes[key] and parse_hotkey_combo(changes[key]) is None:
            raise ValueError(f"Use a shortcut such as {example}, or leave it empty to disable it.")
    shortcut_keys = ("hotkey", "toggle_hotkey", "voice_commands_hotkey", "paste_last_hotkey",
                     "command_hotkey")
    if (set(shortcut_keys) | {"command_mode"}) & changes.keys():
        active = changes.get("command_mode", values["command_mode"])
        shortcuts = [changes.get(key, values[key]).replace(" ", "").upper()
                     for key in shortcut_keys if key != "command_hotkey" or active]
        configured = [key for key in shortcuts if key]
        if len(configured) != len(set(configured)):
            raise ValueError("Choose a different shortcut for each action.")
    candidate = replace(settings, **changes)
    if {"model", "device"} & changes.keys() and candidate.model == "parakeet-v3" and candidate.device == "cuda":
        raise ValueError("Parakeet uses CPU or Vulkan. Choose Vulkan for GPU dictation, or Whisper for CUDA.")
    if "language" in changes:
        candidate.language_mode = "manual" if candidate.language else "auto"
    if not 10 <= candidate.typing_wpm <= 200:
        raise ValueError("Typing speed must be between 10 and 200.")
    if candidate.chunked_dictation and candidate.auto_stop_silence and candidate.chunk_pause_seconds >= candidate.auto_stop_seconds:
        raise ValueError("The phrase pause must be shorter than the auto-stop silence.")
    config.validate_config(candidate)
    return candidate


def assert_coverage():
    """A new setting must be deliberately exposed or classified as service-owned."""
    return {f.name for f in fields(config.Settings)} - {row[1] for row in CATALOG} - MANAGED
