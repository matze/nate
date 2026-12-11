# nate

A metronome for Linux where every bar has its own tempo and time signature.
Build a sequence such as 4/4 at 120, 7/8 at 140, 3/4 at 96, and nate loops it.
Clicks are timed by the audio clock and play directly through ALSA.

![nate playing a nine-bar sequence](assets/screenshot.png)

In the screenshot:

- Bar 4 is playing its third and last pass, outlined in gold, with its current
  beat circled. Bar 5, outlined in green, plays next.
- Bars 7 and 8 are selected (lighter fill); the toolbar edits them.
- The pointer is on bar 2's tempo, which shows the up/down arrows. The status
  bar at the bottom lists what the wheel and clicks do there.
- The dots under each bar are its accents: gold strong, grey normal, hollow
  muted. Below them is the repeat count, in gold when the bar repeats.
- The subdivision is set to 8ths.

## Build

You need Rust 1.88 or newer, `pkg-config` and the ALSA headers
(`libasound2-dev` on Debian and Ubuntu, `alsa-lib-devel` on Fedora).

```bash
cargo run --release
```

## Use

- `Space` plays and stops. Playback always starts at the first bar.
- Click a bar to select it, Shift-click to select a range. The toolbar edits
  the selected bars.
- Over a bar, the mouse wheel or the arrows change the tempo (top) or the beats
  (below it). Hold Shift for steps of 5 BPM or the note value.
- Click a beat dot to cycle its accent: strong, normal, muted.
- Double-click a bar to type exact values; right-click it to duplicate or
  delete it.
- `T` taps the tempo. `A` adds a bar, `Del` deletes the selection.
- The slider in the top bar sets the master volume; 100% is the loudest.

The line at the bottom explains whatever the pointer is over. `?` or `F1`
lists all keyboard shortcuts.

The sequence is saved automatically to `$XDG_STATE_HOME/nate/session.json`
and the output device and volume to `$XDG_CONFIG_HOME/nate/config.json`.

## License

MIT. The bundled IBM Plex Sans font is under the SIL Open Font License; see
`assets/IBMPlexSans-LICENSE.txt`.
