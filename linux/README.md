# Falco

Current release: **0.3.0 — Major UI overhaul**. Falco is in active development and not
yet stable; version 1.0 will be the first stable release.

An experimental community Linux dictation app built on [TuxTalk](https://github.com/ronb1964/TuxTalk), using the separately distributed [Phonon refiner](https://huggingface.co/Infatoshi/phonon-refiner-1.7b) for local transcript cleanup. This is not an official Phonon or TuxTalk release. Its tray and service are adapted from TuxTalk, with a new dashboard and recording overlay.

[Website](https://falco.lothnic.dev) · [Main README](../README.md)

The default speech model is Parakeet Ultra v3 (about **670 MB**). Live typing in English adds a **194 MB** model. The optional Phonon refiner and its engine add about **1 GB** when enabled. The refiner is English-only. Falco uses the unrefined transcript until the refiner is ready. Processing is local after downloading.

With the refiner active, **Settings → Refiner → Writing style**
offers Minimal, Casual, Formal, AI prompt, and Match the focused app. App
matching uses the desktop's application ID and defaults to Minimal when
Falco can't identify the app.

## Falco 0.3.0 — Major UI overhaul

0.3.0 is newer than 2.7: the numbers go back to 0 because Falco is still in
development. The dashboard is rebuilt with
[GPUI](https://github.com/zed-industries/gpui), the recording overlay is new, and
Falco holds far less memory while it waits. One window holds Dictations,
Words, Commands and Settings, with your dictation key and Falco's state always in
view. It is dark unless you choose another theme in **Settings → General**. The
**Appearance** settings are now **Overlay**, and the **Recent** tab is now
**Dictations**.

[0.3.0 release notes](../docs/releases/v0.3.0.md)

## Falco 2.7.1 — No stray Russian letters

Hindi words, and sometimes unclear English ones, could be typed in Russian
letters. Falco now stops the speech model from choosing Russian or Greek letters
unless you use a language written in them.

[2.7.1 release notes](../docs/releases/v2.7.1.md)

## Falco 2.7.0 — Live typing

In English, each word is typed into the focused app as you say it, and each
phrase is replaced by its final text when you pause. On by default, including
after an upgrade; turn it off with **Settings → Audio → Type words as you
speak**. [How it works](#recording-overlay-and-live-typing)

The recording overlay is redesigned, login starts dictation without opening the
window, and the installer keeps only the new release and the previous one.

[2.7.0 release notes](../docs/releases/v2.7.0.md)

## Falco 2.6.2 — Spoken corrections

With **Settings → Refiner → Refine dictation** enabled, say the replacement in
the same recording: **“Meet on Monday, no, Tuesday”** → **“Meet on Tuesday.”**
**“Use red paint, not that, blue paint”** → **“Use blue paint.”** The prompt now
explicitly handles self-corrections, preserves ordinary negations and unrelated
details, and keeps your language and script.

Clear “no” and “not that” cues also work across pauses. Verified short
corrections can pass the normal length check, with bounded structural checks;
long dictations retain the existing guard. DFlash is optional and the feature
uses your existing refiner files. [Usage and limitations](../docs/spoken-corrections.md).

[2.6.2 release notes](../docs/releases/v2.6.2.md)

## Falco 2.6.1 — Faster refinement

After Phonon is ready, Falco offers an optional **215 MB** DFlash2 download when
you open the dashboard. **Not now**, Esc and Close remember your choice without
downloading. **Download & enable** runs a cancellable download, then enables the
drafter only after success. Restart dictation when ready to use it. Failed or
cancelled attempts keep acceleration off and can be retried in Settings → Refiner.
The offer waits for recordings, downloads and unsaved settings; it never opens
a second window or interrupts another app. Existing enabled choices are kept.

This patch fixes dashboard model downloads failing because their cancellation token
was missing `wait()`. Download errors now retain the underlying cause, and a
finished operation clears the stale “Working…” notice.

DFlash applies to Phonon refinement only. No compatible drafter was found for
Parakeet Ultra with Falco's current backends. [Primary-source research and
runtime alternatives](../docs/research/parakeet-acceleration-2.6.1.md).

[2.6.1 release notes](../docs/releases/v2.6.1.md)

## Falco 2.6.0 — Command Mode

Command Mode adds a dedicated shortcut for spoken edits and drafts. Select text,
press **Ctrl+Alt+C**, say **make this shorter**, and press it again to replace the
selection. With nothing selected, say what to write and the local AI drafts it at
the cursor. Voice commands such as **open Firefox** still run, and no text leaves
the machine.

Turn it on under **Settings → General** in the dashboard or GTK
Preferences. It is off by default, so existing dictation and voice editing keep
their current behaviour. Like voice editing, Command Mode needs a Wayland session
and does not automatically submit drafts.

The GTK compatibility interface is available with `FALCO_LEGACY_UI=1`.

[2.6.0 release notes](../docs/releases/v2.6.0.md)

### Spoken self-corrections

With **Settings → Refiner → Refine dictation** on, say the replacement in the
same recording: **“Use red paint, no wait, blue paint”** should become
**“Use blue paint.”** DFlash is not required. [Examples, behavior across pauses
and cue handling](../docs/spoken-corrections.md).

### Refiner edition features

**Settings → Refiner → Faster Phonon**
downloads a matching DFlash2 drafter (215 MB) beside the existing refiner.
It proposes blocks of tokens that Phonon verifies before using them. This
option is off by default and applies only to Phonon; Gemma and Llama keep
their usual decoding. Speed varies with the device and transcript length.
Turn it off if slower. A startup or warm-up failure retries with ordinary
decoding automatically.

With live typing off, **Show a live transcript** also shows the refiner's provisional
output during **Finishing…**. With **Start typing sooner** and CPU Parakeet,
refinement streams during speech pauses too. These previews can change as
more speech arrives. The focused app receives completed text after the usual
checks; a broken or truncated stream is never typed as a completed rewrite.
Previewing does not require the drafter.

Both weights stay pinned to the same Phonon revision and are checked against
their SHA256. Upgrading does not download either of them in the background.

In the initial Linux/Vulkan benchmark on an RTX 4060 Laptop GPU (8 GB), the
drafter reduced total refiner-request time by **32% (1.47× faster)** across
four synthetic prompts measured twice after warm-up. The 60-token output
took **198 ms versus 371 ms**, or **1.87× faster**, with identical output.
The shortest output changed little. These measurements exclude speech
recognition, cold loading, UI rendering and text insertion; CPU-only and
very long outputs have not been measured.

[Benchmark results, raw data and reproduction](../docs/benchmarks/README.md) ·
[2.5.0 release notes](../docs/releases/v2.5.0.md)

## Quick install

On a supported Linux desktop, the hosted installer handles the dependencies
and the app in one command:

```sh
curl -fsSL https://falco.lothnic.dev/install.sh | bash
```

It uses apt, dnf, pacman, or zypper for the system packages, then installs
Falco under `~/.local/share/falco-app` and adds `~/.local/bin/falco`. Linux
x86_64 gets a matching, checksum-verified dashboard and overlay (Ubuntu 24.04 / glibc
2.39 or newer). To build them locally instead (Rust 1.100.1), use:

```sh
curl -fsSL https://falco.lothnic.dev/install.sh | bash -s -- --with-ui
```

The installer uses the latest published release tag and falls back to the
preview from `main` until a release is published. Pass `--no-deps` to skip
system packages, or `--ref` to choose a branch, tag, or commit.

For a verified **0.1.0** installation, the installer removes the old app and
its owned launchers before a fresh install. Settings and models stay; other
versions use the normal upgrade path. A failed reinstall restores the old app.

Rerun the installer to upgrade, then quit and reopen Falco. The existing launcher stays active until the new release is
ready. Failed installs can be retried with the same command.

Once a day, at startup, Falco also checks GitHub for a newer release and
installs it by itself, then restarts. Your settings and downloaded models
live outside the release folder, so they are kept, and first-run setup is
not shown again. Install **Falco 2.1.0 or newer** to get this; an older
copy has to be upgraded once by running the installer.

If an older Phonon Linux prototype is installed, its settings and models
are carried over the first time Falco starts, so the upgrade does not ask
you to set everything up again.

### A .deb, for package-managed systems

`packaging/build-deb.sh` builds a `.deb` that installs under `/usr` and is
owned by your package manager, so upgrades and removal go through `apt`. Its
dependencies are declared, so `apt` names anything missing instead of the app
failing to start later.

```sh
./packaging/build-deb.sh          # add --with-ui once the dashboard is built
sudo apt install ./dist/falco_*.deb
```

The package carries a Python environment built on the machine that builds it,
so build it on the oldest distribution release it should run on (Ubuntu, per
above). Continuous integration builds and installs it on every push.

## Ubuntu setup

Install the system dependencies (package names vary on other distributions):

```sh
sudo apt install python3 python3-venv python3-pip python3-gi python3-gi-cairo python3-dbus python3-evdev gir1.2-gtk-3.0 gir1.2-ayatanaappindicator3-0.1 libportaudio2 wl-clipboard libxkbcommon-x11-0
```

Run `./install.sh` from this directory. It downloads the exact release's
dashboard bundle on Linux x86_64, then installs the source, Python dependencies,
command and application launcher in your user account. An unavailable or
incompatible bundle falls back to GTK. To build the dashboard locally, run
`./linux/packaging/build-ui-bundle.sh` from the repository root before installing.
Then start **Falco** from your applications. First-run setup configures typing
permissions, a hotkey and a speech model. In **Settings → Refiner**, enable
**Refine dictation** to download the local refiner. Avoid running an older
prototype at the same time, since both can listen for the same hotkeys.

For development, create a virtual environment with system site packages and run `python -m localdictation.tray`. The `localdictation` Python module name is an internal implementation detail.

## License and origin

The code in **this `linux/` directory** is based on TuxTalk, copyright 2024–2026 Ron Brand, and is available under the MIT license in this directory. The existing Phonon source elsewhere in this repository remains GPL-3.0 under the repository's root `LICENSE`; this directory does not relicense it.

Models and inference engines are downloaded separately and have their own licenses. The Phonon refiner uses the LFM Open License, which restricts commercial use by larger organizations; see its [model card and license](https://huggingface.co/Infatoshi/phonon-refiner-1.7b). Parakeet Ultra and its ONNX export are CC-BY-4.0. llama.cpp is MIT. Other bundled assets retain their own notices in `src/localdictation/fonts/LICENSE` and `src/localdictation/models/LICENSE`.

## Status

This is an early source package. Its transcription and cleanup components have been tested on Ubuntu, but the packaged application still needs broader end-to-end testing across desktop environments. The experimental type-at-pause and voice-editing features do not provide the full Phonon refinement pipeline.

## Recording overlay and live typing

While the microphone is on, a small blue meter at the bottom of the primary
display follows your voice. It turns black, with moving dots, while a dictation is
processed, and carries the word **Command** in Command Mode. It never takes focus,
and clicks pass through it. If it cannot start or cannot be shown, the GTK
recording indicator is used instead.

In English, **Type words as you speak** (**Settings → Audio**) types each word
into the focused app as you say it, and replaces the phrase with its cleaned-up
text when you pause. It is on by default and downloads a 194 MB speech model
the first time you dictate; until that is ready, dictation works without live
words. Turn it off if an app's autocomplete gets in the
way. It does nothing when the insertion method is set to paste.
With automatic language detection, Falco goes by the language chosen at setup,
or your desktop's. Speech in another language then shows wrong words until you
pause, so turn this off if you mix languages.

Your words stay on screen until the cleaned-up text is ready, and only the part
that differs is replaced. With Parakeet on a graphics card, cleanup starts a
quarter of a second into a pause, before the phrase ends.

With that off, or in another language, the overlay can show provisional words
while recording instead: enable **Show a live transcript** under **Settings →
Overlay**. This setting is off by default. It uses Parakeet on the CPU and works alongside Type at pause as
well as with dictations inserted at release. The overlay keeps a short draft
in memory for the current recording. Falco runs the usual full transcription
and optional refinement at release.

The installer stores the dashboard and overlay under
`~/.local/share/falco-app/ui/<version>` and links each release to its matching
copy. It never reuses an older one. Without compatible binaries, the launcher uses
the GTK tray.

Search your session's dictations in the dashboard's **Dictations** tab.

## Start typing sooner

Long dictations can be heard while you speak instead of after you stop, so the
wait at release does not grow with how long you talked. Enable **Start typing
sooner** under **Settings → Audio**. It is off by default.

What happens: at each pause you make, the phrase so far is transcribed and
kept. At release only the audio after the last pause is transcribed, and the
two are joined. Pauses, not volume, decide the cuts, so no word is split. The
release hears a little before the last pause as well, and the words it hears
twice are dropped by lining the two sides up.

When the two sides can't be lined up — a phrase heard very differently with and
without the words after it, or a failed intermediate pass — the whole
recording is transcribed as before. A slower dictation is preferred to a
wrongly joined one, and the log says which happened.

It needs the CPU Parakeet model: Whisper and the GPU engine have no
in-recording recognition, so their dictations are transcribed whole at
release. It also stays off with **Type at pause**, which types each phrase as
it is cut, and for voice edits.

With the refiner on, the refined text is worked out during the recording too
(`refiner_prefetch.py`): the transcript so far is refined in the background at
each pause, and at release the answer is reused when it was made for exactly
the finished transcript, character for character, with the same writing mode,
engine and vocabulary. If that exact request is still running, release reuses
its result instead of queuing a duplicate. Otherwise the release refines as usual.

## Background music

Under **Settings → Audio**, **Pause music
and videos** stops the players that are playing so the microphone hears only
you. **Resume it after dictating** starts them again when the dictation ends;
turn it off to leave them paused. If a browser accepts the play request but
stays paused, Falco checks once and toggles it to recover.

## Developer mode

Under **Settings → Text → Developer mode**, spoken code is written as
code instead of prose. Choose **In code apps** (the default: code editors and
terminals) or **Always**.

- File names: "open main dot py" → `open main.py`; "edit src slash components
  slash button dot tsx" → `edit src/components/button.tsx`.
- Casing: "camel case get user id" → `getUserId`; "snake case get user id" →
  `get_user_id`; also pascal, kebab, constant, upper and lower.
- Symbols: "use backtick npm run build backtick" → ``use `npm run build` ``;
  "wrap it in open paren x close paren" → `wrap it in (x)`; "a fat arrow b" →
  `a => b`.
- Common developer spellings: GitHub, TypeScript, Node.js, Postgres,
  Kubernetes, T3 Code and more.

Code dictation keeps the transcript exact: the prose refiner and AI cleanup
are skipped so they cannot rewrite code. A word the model still mishears can
be taught in **Your words**.

## A dictionary that learns

**Your words → Learned automatically** shows the names Falco taught
itself. With **Learn names from the refiner** on, a word the refiner fixes
only in spelling or capitals, in the middle of a dictation ("github" →
"GitHub", "tux talk" → "TuxTalk"), is counted; on the second sighting it joins
Your Words, so the engine is steered towards it and the spelling pass gets it
right before the refiner is asked.

Rewrites ("gonna" → "going to") and a sentence's first capital are ignored,
so the list gains proper nouns, not grammar. **Clear learned words** forgets
them; Your Words itself is never changed.

## Refiner models and Hindi

**Settings → Refiner → Refiner model** chooses which local model cleans up
a transcript:

- **Automatic** (default): Phonon 1.7B for English, Gemma 3 1B when the
  dictation language is Hindi.
- **Phonon English** (1.7B, 1.0 GB).
- **Gemma 3 1B** or **Llama 3.2 1B** (both 0.8 GB, Hindi and other languages).

Only one model runs at a time, and the 1B models use less memory than Phonon.
Choosing a model downloads it; **Automatic** needs Gemma 3 1B downloaded once
before Hindi dictation uses it.

Hindi dictation also needs a **Whisper** speech model — Parakeet does not support
Hindi. Set the language to Hindi in **Settings → Speech**. The refiner keeps
the transcript's language and script and never translates it.

Parakeet knows Russian, Ukrainian, Bulgarian and Greek, and can mistake a Hindi
word for one of theirs. Falco stops it writing those letters in dictation when
your language uses others. With automatic language detection, that goes by the
language chosen at setup, and nothing is blocked if your desktop's language or
your **Limit automatic detection** list includes one written in them. The Hindi
is still misheard, so use Whisper for it. File transcription is not affected.

## The command line

`falco` is more than the launcher. `falco transcribe` turns a file into text
without a window and without the app running, so it works in a script or over
SSH:

```sh
falco transcribe talk.mp3                    # the text, to standard output
falco transcribe talk.mp4 -o talk.txt        # to a file
falco transcribe talk.mp4 --srt              # subtitles
falco transcribe talk.mp4 --clean            # ums and repeats removed
falco transcribe a.wav b.m4a                 # several files, in order
```

It reads WAV, MP3, M4A, OGG, FLAC and the sound of MP4, MKV and WebM videos,
using the model you dictate with. Nothing is sent anywhere. `--quiet` drops the
progress line, and progress always goes to standard error so standard output
stays the transcript.

`falco --toggle`, `--start`, `--stop`, `--open NAME` and `--quit` control a
running Falco, as before. With no arguments it starts the app.

The entry point is `cli.py`, which answers `transcribe` without importing GTK
and hands everything else to the tray unchanged. That is why it works over SSH
and in a container with no display.

## Building the dashboard and overlay

Both are in one Rust crate, `linux/falco-ui`. The dashboard uses GPUI. The overlay
draws its own pixels, so that a program which waits all day holds about 1 MB instead
of a graphics driver. `rustup` picks up the
pinned Rust 1.100.1 when you run it from that folder:

```sh
cd linux/falco-ui
cargo build --release --locked
# Try them with an existing installation. Quit the running copy first.
PHONON_UI_BINARY="$PWD/target/release/phonon-window" \
PHONON_OVERLAY="$PWD/target/release/phonon-overlay" falco
```

The overlay uses XWayland when a `DISPLAY` is present, which keeps it from taking
focus on GNOME Wayland, and the layer shell on Wayland desktops without one. It sits at the bottom of the primary display. The position,
style and size under **Settings → Overlay → Simple overlay** apply only to the GTK
indicator. If the window does not open on your graphics driver, start Falco with
`FALCO_LEGACY_UI=1` to use the GTK one.
