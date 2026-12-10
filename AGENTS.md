# AGENTS.md

`nate` is a Linux metronome with a per-bar tempo and meter map. Rust,
`eframe`/`egui`, direct ALSA playback. This file is the working contract for
agents picking up the repository.

## Quick start

```bash
cargo run --release          # app
cargo build                  # debug binary: target/debug/nate
cargo test                   # unit tests; ALSA tests use the "null" device
cargo clippy --all-targets
cargo fmt --check
```

Sequence state lives at `$XDG_STATE_HOME/nate/session.json` (fallback
`$HOME/.local/state/nate/session.json`). The selected device lives at
`$XDG_CONFIG_HOME/nate/config.json` (fallback
`$HOME/.config/nate/config.json`). For isolated runs and tests, set both
`XDG_CONFIG_HOME` and `XDG_STATE_HOME` to temporary directories.

The crate intentionally has few dependencies (`alsa`, `eframe`, `serde`,
`serde_json`). Avoid adding crates unless required.

## Data model and persistence

Source of truth: `src/model.rs`.

- Always call `Project::sanitize()` after loading or structurally changing a
  project. The sequence must never be empty, every bar's accent count must
  match its meter, and every bar's `repeats` count is clamped to `1..=99`.
- BPM denotes the meter's denominator note. This is intentional: odd/compound
  meters are counted by their written beat unit.
- Unknown JSON fields are ignored by serde; keep project files forward/backward
  compatible.
- `session.json` holds only bars and subdivision; `config.json` holds only the
  device.
- Save on the debounced edit timer, on `Ctrl+S`, and when the viewport requests
  close. Do not persist selection or playback state.
- Selecting an ALSA device respawns the audio thread and resumes playback if the
  UI intended it to be playing. An empty device name falls back to the default.

## Audio and timing invariants

- Playback is sample-clocked, not wall-clocked. `Renderer` advances integer
  frames; click events are scheduled at absolute frame positions.
- Keep the integer/rounding scheduling scheme (rounded bar lengths and
  beat/subdivision offsets). Do not replace it with accumulating float time.
- Playback loops forever. `Play` starts at bar 0; `Stop` halts playback.
- A bar's `repeats` count plays it that many times before the sequence advances.
  The repeat pass is part of `Position` and is published through `Status`.
  Changing the count while playing is decided at the next bar line; lowering it
  below the current pass clamps the displayed pass and advances at that line.
- Tempo, meter, accent, subdivision, and sequence-shape edits apply immediately
  while playing. The grid re-anchors on the last click, so the remainder of the
  current beat follows the new timing; a meter that ends before the current
  position starts the next bar at once.
- UI playhead is delay-compensated from `snd_pcm_delay()`, including
  previous-bar mapping for boundary lag. Preserve it.
- The audio thread owns the renderer; UI communicates over `std::sync::mpsc`,
  status through relaxed atomics. Keep the render loop free of locks,
  allocation, and blocking work.
- Request ALSA format defaults in `audio.rs`; use the actual values returned by
  the device. While stopped, keep the stream running with silence. Surface
  open/fatal errors via `Audio::error`.
- `Audio` joins its thread on drop; device changes replace the handle.
- Never play test audio on a real output device without consent. Use the
  `"null"` ALSA device for tests; it does not pace playback, can spin the audio
  thread, and is unsuitable for judging real-time behaviour.

## UI invariants

### Framework and theme

- eframe 0.38 uses `App::ui(&mut Ui, ...)`, not `update()`. Show panels on the
  root `Ui`; `CentralPanel` goes last.
- The bundled IBM Plex Sans is the UI font. Keep its license file.
- Use the single integer type scale defined in `apply_theme`. Do not add
  fractional or ad-hoc sizes; labels and controls sharing a row should share a
  text size so baselines align.
- Use the palette constants at the top of `ui.rs`; the theme is forced dark. Do
  not add a second color convention.
- No middot separators in user-facing strings. Use spacing, commas, or
  sentences.
- The top bar holds transport, Tap, meter, subdivision and the device selector,
  with the device picker right-aligned. There is no BPM control and no bottom
  status row; audio and save errors appear in the top bar when present.

### Bar strip

- Bar-strip geometry, gaps, and animation constants live in `ui.rs`. Reuse them;
  do not duplicate values.
- Bar cards are `132×184`. The 40 px footer below the beat dots shows the repeat
  count as plain centered text in the Body size: muted `×1`, `GOLD` `×N`, and
  `pass/total` while that bar is playing. The footer is wheel-only, with no
  divider, border, or editor. Center the text on its glyph ink bounds so the
  visible padding is equal above and below, regardless of font ascent/descent.
- Bars wrap into rows that fill the window width, inside a vertical scroll
  area with a solid scrollbar. Rows reserve `INSERT_GAP_GROWTH` so a hovered
  gap widens within its row instead of pushing a bar to the next row.
- Gaps between bars are interactive insert targets. After the pointer rests on
  a gap for `INSERT_HOVER_DELAY`, the gap widens while the insert control fades
  in at full size; the control must not overlap either neighbouring bar.
- Draw the insert plus with centered line segments, not a font glyph. The gap
  divider uses the `TEAL` highlight at full height, split into a segment above
  and below the control, and fades in with the control; it is hidden at rest.
  Request repaint while the hover delay and the animation run in either
  direction.
- The add cell uses the same resting spacing before it as inter-bar gaps.
- Clicking a gap inserts a copy of the bar before it and selects the new bar.
  The add cell appends a copy of the last bar. Keyboard `A` inserts a copy after
  the current selection.
- The wheel edits a bar when the pointer is over it and scrolls the rows
  everywhere else. Playback auto-centers the active bar.
- Selection is a contiguous range. Toolbar meter edits and the BPM keyboard
  shortcuts apply to the whole selection. Editing a beat dot or using the wheel
  selects one bar; gap insertion selects the new bar. The repeat footer is
  wheel-only and does not open an editor.
- Beat dots are clickable; clicking the dot band cycles that beat's accent and
  selects the bar. Show hover feedback and mark the currently playing beat while
  its bar is active.
- The sequence must never be empty; Delete is disabled when the selection
  covers all bars. Removal lives in the bar menu and on `Del`; the toolbar has
  no remove button.

### Wheel, tap, keyboard, editor

- Wheel over the meter edits the beat count; Shift changes the note value. Wheel
  over the tempo area makes fine steps; Shift makes coarse steps. Wheel over the
  dot area does nothing. Wheel over the repeat footer changes the count by 1,
  with Shift by 5.
- Hovering the meter or tempo area highlights a band centred on its value and
  shows up/down arrows at the band's right edge. Meter labels too wide to clear
  the arrows use the smaller fixed size `METER_FONT_SIZE_WIDE`. Clicking an
  arrow is one wheel notch, with the same Shift behaviour; arrow clicks never
  open the editor.
- Right-clicking a bar opens a menu with Edit, Duplicate and Delete. A
  right-click outside the selection selects that bar first; Delete removes the
  whole selection. Repeat counts are not in the menu.
- On the X11 backend, a wheel notch can be reported as button press plus
  release. `dedupe_wheel` and per-frame capping exist only for that case and
  must stay disabled on Wayland; do not infer Wayland behaviour from X11 test
  results.
- Tap tempo rounds its result to the nearest integer and resets after a pause.
  Manual tempo entry may stay fractional.
- Double-clicking a bar outside the dot and repeat bands opens the anchored
  exact-value editor. Escape or the close button dismisses it; keep it on the
  shared type scale.
- Shortcuts are ignored while any widget wants keyboard input. Keep shortcut
  behavior and the `SHORTCUTS` keycap row in sync.
- The hint panel at the bottom explains whatever the pointer is over (`Hover`,
  `hover_hint`). It is drawn before the bars, so it shows the previous frame's
  hover. Bar cards, gaps and the add cell have no tooltips; keep the hint in
  sync with what each area does.

## UI verification

The application targets Wayland. GNOME Wayland blocks scripted screenshots and
no Wayland input tools are installed, so tests run the app on X11 inside a
nested Xephyr server. Injected input stays inside the Xephyr window and leaves
the user's own pointer and keyboard alone. Never inject input into `:0`.

```bash
T=$(mktemp -d)                       # or a scratchpad directory
mkdir -p $T/cfg/nate $T/state/nate
echo '{"device":"null"}' > $T/cfg/nate/config.json
Xephyr :77 -screen 1100x640 -ac -nolisten tcp -br & XEPHYR=$!
XDG_CONFIG_HOME=$T/cfg XDG_STATE_HOME=$T/state WAYLAND_DISPLAY= DISPLAY=:77 \
  ./target/debug/nate & NATE=$!
sleep 3
DISPLAY=:77 scripts/xdrive.py $T "focus:nate — metronome" \
  move:230,190 wheel:1 click:3 wait:0.4 shot:menu
# inspect $T/menu.png, then:
kill $NATE $XEPHYR; rm -rf $T
```

- `scripts/xdrive.py` moves the pointer, clicks, sends wheel notches and keys,
  and saves screenshots. Its docstring lists the steps. It needs only
  `libXtst`, `xwininfo`, `xwd` and `ffmpeg`.
- Xephyr has no window manager. The app window sits at the top-left corner, so
  root and window coordinates match. Run `focus:` before any `key:` or Shift
  step; without it, keys go nowhere.
- Write a session file into the temporary state directory to start from a
  known sequence of bars.
- Wait about 0.6 s between two clicks on the same spot unless you mean a
  double-click.
- Use `"null"` for playback, or a `Loopback` card when you need a device
  switch. `"null"` does not pace playback, so the playhead runs ahead.
- An empty `WAYLAND_DISPLAY` makes winit use X11, so `dedupe_wheel` is on.
  X11 harness results do not show Wayland wheel behaviour.
- Stop Xephyr and the app by their PIDs and delete the temporary directory and
  screenshots afterwards. Do not leave debug hooks or `eprintln!` behind.

Run the application after UI changes and inspect the actual top bar, hint panel,
bar cells, insert gaps, and editor. Static checks alone are insufficient.

## Current scope / intentional omissions

- No count-in.
- No tempo ramps/accelerando, swing/shuffle, setlists, MIDI control, or per-beat
  custom click sounds. Tempo changes take effect from the last click.
- Device list is enumerated at startup; no hot-plug refresh.
- One global subdivision setting, not per bar.
- Repeat counts are per bar and wheel-only; there are no repeat groups or
  multi-bar repeat brackets.
- Compound meters are counted by their denominator note value, not by dotted
  beats.

## Verification checklist before handoff

1. `cargo fmt --check`
2. `cargo build`
3. `cargo test`
4. `cargo clippy --all-targets`
5. Run the binary in Xephyr with an isolated `XDG_CONFIG_HOME`, preferably on
   `"null"` audio, and visually verify the changed surface (see UI
   verification).
6. Remove temporary `XDG_CONFIG_HOME`/`XDG_STATE_HOME` directories, preview
   hooks, screenshots, and stray processes, Xephyr included.

Keep changes small and consistent with the existing palette, spacing, and type
scale. If a behavior is not represented in tests, verify it on the rendered
surface and report the observation precisely.
