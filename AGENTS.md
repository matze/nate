# AGENTS.md

`nate` is a Linux metronome with a per-bar tempo and meter map, written in
Rust with `eframe`/`egui` and direct ALSA playback.

## Commands

```bash
cargo run --release
cargo test                   # ALSA tests use the "null" device
cargo clippy --all-targets
cargo fmt --check
```

Add a crate only when the task cannot be done without it.

## State files

The sequence lives in `$XDG_STATE_HOME/nate/session.json` and the device in
`$XDG_CONFIG_HOME/nate/config.json`. Point both variables at temporary
directories for test runs. Never persist selection or playback state.

## Model

- Call `Project::sanitize()` after loading or restructuring a project. It keeps
  the sequence non-empty and each bar's accent count equal to its meter.
- BPM counts the meter's denominator note, also in compound meters.
- Keep `session.json` forward and backward compatible.

## Audio and timing

- The renderer schedules clicks at integer frame positions from rounded bar
  and beat offsets. Never replace this scheme with accumulated float time.
- Edits apply while playing. The renderer re-anchors the grid on the last
  click and ends a bar at its bar line, so an edit in the last beat still
  changes that bar.
- Send every project update with a `SequenceEdit` that describes how the bars
  moved. The renderer uses it to stay on the playing bar.
- `bar_start` is signed because a slower tempo can anchor a bar before the
  stream's first frame.
- Keep the render loop free of locks, allocation and blocking calls. The UI
  sends commands over `mpsc` and reads the position from relaxed atomics.
- Preserve the delay compensation of the playhead and its mapping of lagging
  frames to the previous bar.
- Never play test audio on a real output device without consent. Use the
  `"null"` device, which does not pace playback.

## UI

- eframe 0.38 uses `App::ui(&mut Ui, ...)`. Show panels on the root `Ui` and
  the `CentralPanel` last.
- Use the type scale from `apply_theme`, the palette and geometry constants at
  the top of `ui.rs`, and no middots in user-facing strings.
- Keep the `SHORTCUTS` keycap row and `hover_hint` in sync with the behaviour
  they describe.
- `dedupe_wheel` works around X11 reporting one wheel notch twice. Keep it off
  on Wayland. X11 results do not show Wayland wheel behaviour.

## UI verification

The app targets Wayland, but GNOME Wayland blocks scripted input and
screenshots. Run the app on X11 in a nested Xephyr server instead. Never inject
input into `:0`.

```bash
T=$(mktemp -d)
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

- The docstring of `scripts/xdrive.py` lists its steps.
- Xephyr has no window manager, so root and window coordinates match.
- Run `focus:` before any `key:` or Shift step.
- Wait about 0.6 s between two clicks on one spot, unless you want a
  double-click.
- Write a session file into the state directory to start from known bars.

## Before handoff

1. Run `cargo fmt --check`, `cargo test` and `cargo clippy --all-targets`.
2. After UI changes, inspect the changed surface in Xephyr.
3. Stop Xephyr and the app by PID. Delete temporary directories, screenshots
   and debug output.
