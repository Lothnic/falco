# Falco design

How the Linux window and recording overlay look, and why. The code is
`linux/falco-ui`; colors live in `src/theme.rs`, shared pieces in `src/ui.rs`.

## Idea

A falcon is black and white, with a barred chest. The interface is black and white,
the mark is that barring, and one color, the website's blue, is kept for one thing.

**Blue means the key you hold, or a live microphone.** Never use it for selection,
warnings, links, charts or decoration.

## Color

| Token | Light | Dark | Used for |
| --- | --- | --- | --- |
| `ground` | `#FFFFFF` | `#17181A` | The page |
| `panel` | `#F3F4F5` | `#0F1011` | The left panel |
| `line` | `#E2E4E7` | `#2C2E31` | Rules between rows |
| `edge` | `#8A9097` | `#6E747B` | Edges of controls, 3:1 on the page |
| `hover` | `#EDEEF0` | `#232528` | Hovered and selected items |
| `ink` | `#15171A` | `#F1F2F3` | Text, primary buttons, switches that are on |
| `muted` | `#5A6068` | `#A6ABB1` | Explanations and times |
| `danger` | `#B3261E` | `#FF8A80` | Errors and deleting |
| `bar` | `#15171A` | `#2E3135` | The bar floating over the page |

Blue is `#83B2FF` with `#15171A` on it, in both themes. The window is dark
unless Settings → General → Theme says light, or the same as the desktop.

## Type

Atkinson Hyperlegible Next, bundled in Regular, SemiBold and Bold. Text is often read
at a glance or by people who dictate because typing is hard, so letters that look
alike must not. One static file per weight: GPUI does not move along a variable
font's axes. Other scripts, such as Devanagari, use the desktop's fonts.

Body text is 16 px, explanations 14, section headings 17, and the current state 24.
Nothing is smaller than 13.

## Layout

- **Left panel:** the dictation key, what Falco is doing, and the four things that
  decide how it hears you. Always visible.
- **Top:** Dictations, Words, Commands, Settings, and one search box that searches
  the page you are on.
- **Settings:** an index beside the list. A setting is a name, a plain sentence and
  its control. Hide a setting that would have no effect.
- **Floating bar:** running jobs, unsaved changes and notices, one at a time.
- Rows are divided by rules, not put in cards. Corners are 8 px on controls, 12 on
  the window, 14 or more on the key.
- Below 1000 px wide the panel and index narrow. The minimum window is 900 × 640.

## Recording overlay

A capsule at the bottom of the primary display. Thirteen black bars on blue while
the microphone is on; dots moving on near-black while Falco finishes. Command Mode
adds the word "Command". A draft appears above it only when words are not being typed
into the app. It never takes focus, and clicks pass through it. When the desktop turns
animations off, nothing moves but the bars.

It is drawn by hand in `src/bin/phonon-overlay/paint.rs`, not with GPUI: it runs all
day, and a graphics driver would hold 60 MB for thirteen bars. Its two colors are
repeated there from `src/theme.rs`; change both.

## Words

Say what a thing does, in the words a person would use. Name settings by their
effect, and state the cost, such as a download size, before the choice.

## Checking a change

`FALCO_SCREENS=/tmp/falco-screens cargo test --locked --test screens` saves every
screen in both themes and two widths. Look at them.
