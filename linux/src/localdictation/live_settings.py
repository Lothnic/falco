"""The dictation service's options that change without a restart: read
from config.toml at startup and again whenever Preferences saves it
(apply), with Your Words and the snippets, each from its own file. The
service reads them here at the moment it uses them, as live_settings.X."""
import os
import threading

from . import config as config_module
from . import send_countdown
from .config import load_custom_commands
from .logger import redact_text, setup_logger

logger = setup_logger(__name__)

# Whether the full text of transcriptions may be written to the on-disk log.
# Off by default so dictation never persists in plain text; refreshed from
# config at startup and by the live-settings reload, so the Preferences toggle
# takes effect on the next utterance without a restart.
log_transcripts = False

# Whether each dictation is counted in the usage stats (stats.py, Preferences >
# Stats). Numbers only; the text itself is never stored.
usage_stats = True

# Put the user's clipboard back after pasting a dictation (config
# restore_clipboard, issue #7); refreshed with the other live settings.
restore_clipboard = False

# Pause music and videos while recording (config pause_media, media_pause.py).
# Off until the service reads config at startup, so tests that call the real
# start_recording never pause anyone's music; refreshed with the live settings.
pause_media = False

# Start the players pause_media paused again when the dictation ends (config
# resume_media, media_pause.py). On until the service reads config, like
# pause_media, so a pause is always undone in tests.
resume_media = True

# Turn other apps' sound down while recording (config duck_audio, audio_duck.py).
# Off until the service reads config, for the same reason as pause_media.
duck_audio = False

# The Paste Last Dictation combo (config paste_last_hotkey), for the "couldn't
# type that" notice; refreshed with the live settings. "" when turned off.
paste_last_hotkey = ""

# Command Mode (config command_mode), and its shortcut, read by the hotkey
# loop; refreshed with the live settings.
command_mode = False
command_hotkey = ""


def loggable(text):
    """Render transcribed text for a log line, redacted unless the user opted in."""
    return redact_text(text, reveal=log_transcripts)


# Dictation cleanup (Preferences). remove_fillers enables the "um"/"uh" and
# repeated-word rules. It and the options below follow config through apply(),
# at startup and on every live-settings reload.
remove_fillers = False
swiss_spelling = False     # ß -> ss in the finished text (Swiss Standard German)

# Spoken numbers as digits: None (off), "all" or "small_as_words" (one to nine
# stay words), and the language to read them in. See spoken_numbers.py.
numbers_mode = None
numbers_language = "en"

# Select and move by voice (TuxTalk Labs, voice_navigation.py).
voice_navigation = False

# Open apps by voice (TuxTalk Labs, open_app.py). Off in the Flatpak, whose
# Labs are hidden: a backup from another install can't turn it on there.
open_apps = False

# Plain text in terminals and code editors (app_kind, plain_for_app).
adapt_to_app = True

# Press Enter after every dictation, as if each ended with "press enter"
# (key_commands.py).
press_enter_after = False      # after send_countdown's wait

# The languages auto-detect may pick from, () for any (language_limit.py).
auto_languages = ()
# Parakeet may write no Cyrillic or Greek (parakeet_script.py).
latin_only = False

# The local AI engine (ai_cleanup.py), and which of the two features using it
# are on. The engine runs while either is; each checks its own flag first.
ai_engine = None
ai_corrections = False
refiner_mode = "minimal"
# Spoken file names, casing and symbols become code (code_dictation.py).
developer_mode = "auto"
# Add the names the refiner's spelling/capital fixes reveal (learned_words.py).
learn_words = True
rune_live_preview = False
live_preview_words = False
# Type words as you speak (type_at_pause.type_live_words) is on and works with
# the language and typing method chosen. The overlay's transcript stays hidden then:
# the words are already in the app.
type_live_words = False
# Hear a dictation in phrases while the speaker talks (streaming.py), so the
# release only transcribes the last one.
streaming_dictation = False
voice_editing = False

# Seconds of silence that end a toggle recording (0 = auto-stop off).
auto_stop_seconds = 0.0

# Seconds of silence that end a chunk (0 = chunked dictation off), and the live
# settings object middle chunks read beeps, quotes and language from.
chunk_pause_seconds = 0.0
chunk_cfg = None

# Type at pause fine-tuning (Preferences → Advanced → TuxTalk Labs).
chunk_context_marks = True


def apply(cfg):
    """Bring every live option in line with *cfg*, at startup and on each
    settings reload; start or stop the AI engine."""
    global remove_fillers, ai_engine, auto_stop_seconds, ai_corrections, voice_editing
    global swiss_spelling, numbers_mode, numbers_language, voice_navigation, adapt_to_app
    global open_apps
    global auto_languages, latin_only, press_enter_after
    global chunk_pause_seconds, chunk_cfg, chunk_context_marks
    global log_transcripts, usage_stats, restore_clipboard, pause_media, duck_audio
    global resume_media
    global paste_last_hotkey, command_mode, command_hotkey
    global refiner_mode, rune_live_preview, live_preview_words, type_live_words
    global developer_mode
    global learn_words
    global streaming_dictation
    log_transcripts = cfg.log_transcripts
    usage_stats = cfg.usage_stats
    restore_clipboard = cfg.restore_clipboard
    pause_media = cfg.pause_media
    resume_media = cfg.resume_media
    duck_audio = cfg.duck_audio
    paste_last_hotkey = cfg.paste_last_hotkey
    command_mode = bool(getattr(cfg, "command_mode", False))
    command_hotkey = getattr(cfg, "command_hotkey", "")
    auto_stop_seconds = float(cfg.auto_stop_seconds) if cfg.auto_stop_silence else 0.0
    chunk_cfg = cfg
    chunk_context_marks = bool(cfg.chunk_context_marks)
    from .recommend import effective_language
    numbers_language = effective_language(cfg)
    # In effect only where it can work: the streaming model hears English, and
    # someone who chose "paste" has apps or a layout that typing fails in. It
    # needs the pauses, where each phrase replaces its words.
    type_live_words = bool(cfg.type_live_words and cfg.injection_mode.lower() != "paste"
                           and numbers_language.lower().startswith("en"))
    pause = (float(cfg.chunk_pause_seconds) if cfg.chunked_dictation or type_live_words
             else 0.0)
    if pause > 0 and auto_stop_seconds > 0 and pause >= auto_stop_seconds:
        # A pause as long as auto-stop's would end the recording instead of
        # the chunk, so the chunk pause gives way.
        clamped = max(0.3, auto_stop_seconds - 0.2)
        logger.warning(f"chunk_pause_seconds {pause} is not below auto_stop_seconds "
                       f"{auto_stop_seconds}; using {clamped}")
        pause = clamped
    chunk_pause_seconds = pause
    remove_fillers = bool(cfg.remove_fillers)
    swiss_spelling = bool(cfg.swiss_spelling)
    voice_navigation = bool(cfg.voice_navigation)
    open_apps = bool(cfg.open_apps) and not os.environ.get("FLATPAK_ID")
    adapt_to_app = bool(cfg.adapt_to_app)
    press_enter_after = bool(cfg.press_enter_after)
    send_countdown.configure(cfg)
    from . import language_limit
    auto_languages = language_limit.parse(cfg.auto_languages)
    from . import parakeet_script
    latin_only = parakeet_script.latin_only(cfg)
    if cfg.numbers_as_digits:
        numbers_mode = "small_as_words" if cfg.numbers_small_as_words else "all"
    else:
        numbers_mode = None
    ai_corrections = bool(cfg.ai_corrections)
    refiner_mode = cfg.refiner_mode
    developer_mode = cfg.developer_mode
    learn_words = bool(cfg.learn_words)
    rune_live_preview = cfg.rune_live_preview
    live_preview_words = bool(cfg.live_preview_words)
    streaming_dictation = bool(cfg.streaming_dictation)
    voice_editing = bool(cfg.voice_editing)
    # Command Mode rewrites and drafts through the same local AI.
    want_ai = ai_corrections or voice_editing or command_mode
    if want_ai and ai_engine is None:
        from . import ai_cleanup, ai_download
        if ai_download.is_installed():
            ai_engine = ai_cleanup.CorrectionEngine()
            ai_engine.start()
        else:
            logger.warning("The AI is on but not downloaded; "
                           "turn the option off and on in Preferences")
    elif not want_ai and ai_engine is not None:
        stopping, ai_engine = ai_engine, None
        # stop() can wait up to 5 s for the server to exit. This runs on the
        # input thread, which must keep reading the hotkeys meanwhile.
        threading.Thread(target=stopping.stop, daemon=True, name="tt-ai-stop").start()


# Global custom commands (loaded from config in main)
commands: dict[str, str] = {}

# Your Words (custom_words.py): names and terms to spell the user's way. Told
# to Whisper before it listens, and fixed in every engine's output afterwards.
# Empty until main() loads them; reloaded when custom_words.txt changes.
words: list[str] = []

_last_words_mtime = None

# mtime of the config file as of the last check. None means "not yet seen".
_last_config_mtime = None

# Same, for custom_commands.toml. It is a separate file, so it needs its own
# mtime — config.toml's says nothing about whether the commands changed.
_last_commands_mtime = None


def config_file_changed() -> bool:
    """Whether config.toml's mtime has moved since the last check.

    Returns True on the very first call once the file exists, so a service that
    starts before the file is written still picks it up. A missing or unreadable
    file is not a change — there is nothing new to apply.
    """
    global _last_config_mtime
    try:
        mtime = os.path.getmtime(config_module.CONFIG_PATH)
    except OSError:
        return False

    if mtime == _last_config_mtime:
        return False

    _last_config_mtime = mtime
    return True


def commands_file_changed() -> bool:
    """Whether custom_commands.toml's mtime has moved since the last check.

    Custom commands live in their own file, so config.toml's mtime says nothing
    about them; this is what makes an edit in the Commands tab take effect.

    Same contract as config_file_changed(): True once per change, and a missing
    or unreadable file is not a change.
    """
    global _last_commands_mtime
    try:
        mtime = os.path.getmtime(config_module.CUSTOM_COMMANDS_PATH)
    except OSError:
        return False

    if mtime == _last_commands_mtime:
        return False

    _last_commands_mtime = mtime
    return True


def reload_commands() -> None:
    """Re-read custom_commands.toml into the running service.

    A damaged file leaves the commands already in force untouched. load_config's
    reload follows the same rule: a bad file must never degrade a live dictation
    session, and load_custom_commands() returns {} on a read failure, which would
    otherwise silently disable every command mid-session.
    """
    global commands
    try:
        fresh = load_custom_commands()
        if config_module.custom_commands_unreadable():
            logger.warning("Custom commands unreadable, keeping the current ones")
            return
        commands = fresh
        logger.info(f"Reloaded {len(commands)} custom voice command(s)")
    except Exception as e:
        logger.warning(f"Could not reload custom commands, keeping current: {e}")


def words_file_changed() -> bool:
    """Whether custom_words.txt or the learned words changed since the last
    check. Same contract as commands_file_changed()."""
    global _last_words_mtime
    from . import custom_words, learned_words

    def mtime(path):
        try:
            return os.path.getmtime(path)
        except OSError:
            return 0.0

    mtimes = (mtime(custom_words.path()), mtime(learned_words.path()))
    if mtimes == _last_words_mtime:
        return False
    _last_words_mtime = mtimes
    return True


def reload_words() -> None:
    """Re-read custom_words.txt and the learned words into the running
    service. A file that can't be read keeps the words already in force, like
    reload_commands."""
    global words
    from . import custom_words, learned_words
    try:
        fresh = custom_words.load(strict=True)
    except (OSError, UnicodeDecodeError) as e:
        logger.warning(f"Could not reload your words, keeping the current ones: {e}")
        return
    words = learned_words.merge(fresh)
    logger.info(f"Reloaded your words ({len(words)})")
