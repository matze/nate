use crate::audio::{Audio, Command, DeviceOption};
use crate::engine::{Position, SequenceEdit};
use crate::model::{Accent, Bar, MAX_BEATS, MAX_BPM, MIN_BPM, Meter, Paths, Project, Subdivision};
use eframe::egui;
use std::sync::Arc;
use std::time::{Duration, Instant};

const BG: egui::Color32 = egui::Color32::from_rgb(0x0f, 0x12, 0x16);
const PANEL: egui::Color32 = egui::Color32::from_rgb(0x15, 0x19, 0x1f);
const SURFACE: egui::Color32 = egui::Color32::from_rgb(0x1d, 0x23, 0x2b);
const SURFACE_HOVER: egui::Color32 = egui::Color32::from_rgb(0x26, 0x2e, 0x39);
const SURFACE_ACTIVE: egui::Color32 = egui::Color32::from_rgb(0x2f, 0x39, 0x46);
const BORDER: egui::Color32 = egui::Color32::from_rgb(0x2b, 0x33, 0x3e);
const TEXT: egui::Color32 = egui::Color32::from_rgb(0xec, 0xe7, 0xde);
const TEXT_WEAK: egui::Color32 = egui::Color32::from_rgb(0x8d, 0x97, 0xa3);
const GOLD: egui::Color32 = egui::Color32::from_rgb(0xe2, 0xb0, 0x5e);
const TEAL: egui::Color32 = egui::Color32::from_rgb(0x67, 0xb3, 0xaf);
const EMERALD: egui::Color32 = egui::Color32::from_rgb(0x2a, 0x6b, 0x55);
const RED: egui::Color32 = egui::Color32::from_rgb(0xb0, 0x4e, 0x48);
/// Faint highlight of the bar zone under the pointer.
const ZONE_HOVER: egui::Color32 = egui::Color32::from_rgba_premultiplied(10, 10, 10, 10);
const BAR_GAP: f32 = 30.0;
/// Extra width the hovered gap gains while the insert control is open.
const INSERT_GAP_GROWTH: f32 = 16.0;
/// Vertical space between rows of bars.
const BAR_ROW_GAP: f32 = 16.0;
/// Radius of the insert control at full size; it stays inside the gap.
const INSERT_RADIUS: f32 = 10.0;
/// Half-length of the insert plus at full size.
const INSERT_PLUS_ARM: f32 = 7.0;
/// Distance of the gap divider from the top and bottom of the bar row.
const INSERT_DIVIDER_INSET: f32 = 14.0;
/// Clear space between the divider and the insert control.
const INSERT_DIVIDER_CLEARANCE: f32 = 3.0;
const BAR_SIZE: egui::Vec2 = egui::vec2(132.0, 184.0);
/// Height of the top bar's single row, and of the transport button in it.
const TRANSPORT_HEIGHT: f32 = 36.0;
/// Width of the volume slider's rail.
const VOLUME_SLIDER_WIDTH: f32 = 160.0;
/// Width of the volume control, label and slider together.
const VOLUME_GROUP_WIDTH: f32 = 200.0;
/// Width of the device control, label and combo together.
const DEVICE_GROUP_WIDTH: f32 = 260.0;
/// Inset of the top bar, bar strip and hints, shared with the transport button.
const PANEL_MARGIN: egui::Margin = egui::Margin::symmetric(14, 12);
/// Inset of the one-line status bar at the bottom.
const STATUS_MARGIN: egui::Margin = egui::Margin::symmetric(14, 8);
/// Height of the tempo area at the top of a bar; the wheel edits the tempo
/// there.
const TEMPO_ZONE_HEIGHT: f32 = 70.0;
/// Horizontal inset of the beat-dot row inside a bar.
const DOT_INSET: f32 = 10.0;
/// Distance of the beat-dot row from the bottom of a bar.
const DOT_ROW_OFFSET: f32 = 54.0;
/// How far above the dot row clicks and the wheel still count as the dot band.
const DOT_BAND_REACH: f32 = 15.0;
/// Footer row under the beat dots that edits the bar's repeat count.
const REPEAT_ROW_HEIGHT: f32 = 40.0;
/// BPM step for Shift with the arrow keys and the wheel.
const COARSE_BPM_STEP: f64 = 5.0;
/// Repeat-count step for Shift with the wheel.
const COARSE_REPEAT_STEP: i32 = 5;
/// Distance of the nudge arrows' centre from the right edge of the value band.
const ARROW_INSET: f32 = 9.0;
const ARROW_HIT_WIDTH: f32 = 20.0;
const ARROW_HIT_HEIGHT: f32 = 14.0;
/// Half the width of a nudge arrow triangle.
const ARROW_SIZE: f32 = 4.5;
const ARROW_HEIGHT: f32 = 6.0;
/// Size of the tempo value, and of values too wide for it such as 180.5.
const TEMPO_FONT_SIZE: f32 = 34.0;
const TEMPO_FONT_SIZE_WIDE: f32 = 28.0;
/// Horizontal offset of the second pass that emboldens the tempo value.
const TEMPO_BOLD_OFFSET: f32 = 0.8;
/// Size of the meter label below the tempo.
const METER_FONT_SIZE: f32 = 18.0;
/// Visual centre of the tempo value and the meter label, from the top of a
/// bar. The hover band and the nudge arrows centre on these.
const TEMPO_VALUE_Y: f32 = 45.0;
const METER_VALUE_Y: f32 = 92.0;
const TEMPO_BAND_HEIGHT: f32 = 46.0;
const METER_BAND_HEIGHT: f32 = 30.0;
const REPEAT_BAND_HEIGHT: f32 = 28.0;
/// How long the pointer rests on a gap before the insert control grows.
const INSERT_HOVER_DELAY: f64 = 0.15;
/// Duration of the insert gap and control animation.
const INSERT_ANIM_SECS: f32 = 0.08;
/// Duration of the slide-in of a new bar.
const APPEAR_SECS: f32 = 0.2;
/// How far left of its place a new bar starts, as a share of one bar slot.
const APPEAR_OFFSET: f32 = 0.5;

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "plex".to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/IBMPlexSans-Variable.ttf"
        ))),
    );
    fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .expect("default proportional font family")
        .insert(0, "plex".to_owned());
    ctx.set_fonts(fonts);
}

fn apply_theme(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(egui::ThemePreference::Dark);

    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = PANEL;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = BG;
    visuals.faint_bg_color = SURFACE;
    visuals.override_text_color = Some(TEXT);
    visuals.weak_text_alpha = 0.62;
    visuals.selection.bg_fill = SURFACE_ACTIVE;
    visuals.selection.stroke = egui::Stroke::new(1.0, GOLD);
    visuals.hyperlink_color = TEAL;
    visuals.warn_fg_color = GOLD;
    visuals.error_fg_color = RED;

    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = PANEL;
    widgets.noninteractive.weak_bg_fill = PANEL;
    widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER);
    widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, TEXT_WEAK);
    widgets.inactive.bg_fill = SURFACE;
    widgets.inactive.weak_bg_fill = SURFACE;
    widgets.inactive.bg_stroke = egui::Stroke::new(1.0, BORDER);
    widgets.inactive.fg_stroke = egui::Stroke::new(1.0, TEXT);
    widgets.hovered.bg_fill = SURFACE_HOVER;
    widgets.hovered.weak_bg_fill = SURFACE_HOVER;
    widgets.hovered.bg_stroke = egui::Stroke::new(1.0, TEAL);
    widgets.hovered.fg_stroke = egui::Stroke::new(1.0, TEXT);
    widgets.active.bg_fill = SURFACE_ACTIVE;
    widgets.active.weak_bg_fill = SURFACE_ACTIVE;
    widgets.active.bg_stroke = egui::Stroke::new(1.0, GOLD);
    widgets.active.fg_stroke = egui::Stroke::new(1.0, TEXT);
    for widget in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.corner_radius = egui::CornerRadius::same(6);
    }

    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(10.0, 6.0);
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(16.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(16.0));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, egui::FontId::proportional(22.0));
        style
            .text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, egui::FontId::monospace(16.0));
    });
}

pub struct NateApp {
    project: Project,
    paths: Paths,
    audio: Audio,
    selected: usize,
    anchor: usize,
    last_scroll_bar: Option<usize>,
    taps: Vec<Instant>,
    dirty_since: Option<Instant>,
    save_error: Option<String>,
    devices: Vec<DeviceOption>,
    want_playing: bool,
    editing_bar: Option<(usize, egui::Pos2)>,
    wheel_guard: Option<(Instant, i32)>,
    dedupe_wheel: bool,
    hover: Option<Hover>,
    /// The bar inserted last and when, so it can slide in.
    appearing: Option<(usize, Instant)>,
    shortcut_sheet: Sheet,
}

/// Whether the shortcut sheet is shown.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sheet {
    Open,
    Closed,
}

impl NateApp {
    pub fn new(cc: &eframe::CreationContext, mut project: Project, paths: Paths) -> Self {
        project.sanitize();
        apply_theme(&cc.egui_ctx);
        let audio = Audio::spawn(project.device.clone(), Arc::new(project.clone()));
        let mut devices = crate::audio::playback_devices();
        if !devices.iter().any(|device| device.name == project.device) {
            devices.insert(
                0,
                DeviceOption {
                    name: project.device.clone(),
                    description: Some("configured device".into()),
                },
            );
        }
        Self {
            project,
            paths,
            audio,
            selected: 0,
            anchor: 0,
            last_scroll_bar: None,
            taps: Vec::new(),
            dirty_since: None,
            save_error: None,
            devices,
            want_playing: false,
            editing_bar: None,
            wheel_guard: None,
            hover: None,
            appearing: None,
            shortcut_sheet: Sheet::Closed,
            // winit's X11 backend can report one wheel notch as both a button
            // press and release. Wayland delivers discrete axis events, one per
            // notch, so debouncing there would swallow fast scrolling. winit
            // treats an empty WAYLAND_DISPLAY as unset and runs on X11.
            dedupe_wheel: std::env::var_os("WAYLAND_DISPLAY")
                .is_none_or(|display| display.is_empty()),
        }
    }

    fn range(&self) -> (usize, usize) {
        let a = self.selected.min(self.anchor);
        let b = self.selected.max(self.anchor);
        (a, b)
    }

    /// Marks the project for saving and sends it to the audio thread. `edit`
    /// says how the bars moved, so playback stays on the same bar.
    fn touch(&mut self, edit: SequenceEdit) {
        self.dirty_since = Some(Instant::now());
        self.appearing = match edit {
            SequenceEdit::Inserted(at) => Some((at, Instant::now())),
            SequenceEdit::Removed(_) => None,
            SequenceEdit::InPlace => self.appearing,
        };
        self.audio
            .send(Command::Update(Arc::new(self.project.clone()), edit));
    }

    fn save(&mut self) {
        match self.project.save(&self.paths) {
            Ok(()) => {
                self.save_error = None;
                self.dirty_since = None;
            }
            Err(err) => {
                self.save_error = Some(format!("could not save: {err}"));
                self.dirty_since = None;
            }
        }
    }

    fn toggle_play(&mut self) {
        self.last_scroll_bar = None;
        self.want_playing = !self.want_playing;
        self.audio.send(if self.want_playing {
            Command::Play
        } else {
            Command::Stop
        });
    }

    fn select(&mut self, index: usize, extend: bool) {
        let index = index.min(self.project.bars.len() - 1);
        self.selected = index;
        if !extend {
            self.anchor = index;
        }
    }

    fn set_bpm(&mut self, bpm: f64) {
        let (lo, hi) = self.range();
        let bpm = bpm.clamp(MIN_BPM, MAX_BPM);
        for bar in &mut self.project.bars[lo..=hi] {
            bar.bpm = bpm;
        }
        self.touch(SequenceEdit::InPlace);
    }

    fn set_meter(&mut self, meter: Meter) {
        let (lo, hi) = self.range();
        for bar in &mut self.project.bars[lo..=hi] {
            bar.set_meter(meter);
        }
        self.touch(SequenceEdit::InPlace);
    }

    fn add_bar(&mut self) {
        let at = self.range().1 + 1;
        let source = self.project.bars[self.selected].clone();
        self.project.bars.insert(at, source);
        self.selected = at;
        self.anchor = at;
        self.touch(SequenceEdit::Inserted(at));
    }

    fn append_bar(&mut self) {
        let source = self.project.bars[self.project.bars.len() - 1].clone();
        self.project.bars.push(source);
        self.selected = self.project.bars.len() - 1;
        self.anchor = self.selected;
        self.touch(SequenceEdit::Inserted(self.selected));
    }

    fn remove_bars(&mut self) {
        let (lo, hi) = self.range();
        if hi - lo + 1 >= self.project.bars.len() {
            return;
        }
        self.project.bars.drain(lo..=hi);
        let index = lo.min(self.project.bars.len() - 1);
        self.selected = index;
        self.anchor = index;
        self.touch(SequenceEdit::Removed(lo..hi + 1));
    }

    fn tap(&mut self) {
        let now = Instant::now();
        if let Some(last) = self.taps.last()
            && now.duration_since(*last) > Duration::from_secs(2)
        {
            self.taps.clear();
        }
        self.taps.push(now);
        if self.taps.len() > 6 {
            self.taps.remove(0);
        }
        if self.taps.len() >= 2 {
            let intervals: Vec<f64> = self
                .taps
                .windows(2)
                .map(|pair| pair[1].duration_since(pair[0]).as_secs_f64())
                .collect();
            let mean = intervals.iter().sum::<f64>() / intervals.len() as f64;
            if mean > 0.0 {
                self.set_bpm((60.0 / mean).clamp(MIN_BPM, MAX_BPM).round());
            }
        }
    }

    fn keyboard(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }

        let (help, escape) = ctx.input(|input| {
            (
                input.key_pressed(egui::Key::Questionmark) || input.key_pressed(egui::Key::F1),
                input.key_pressed(egui::Key::Escape),
            )
        });

        // The open sheet takes the keyboard; Escape or the help key closes it.
        if self.shortcut_sheet == Sheet::Open {
            if help || escape {
                self.shortcut_sheet = Sheet::Closed;
            }

            return;
        }

        if help {
            self.shortcut_sheet = Sheet::Open;
            return;
        }

        let (space, left, right, up, down, shift, tap, add, delete, save) = ctx.input(|input| {
            (
                input.key_pressed(egui::Key::Space),
                input.key_pressed(egui::Key::ArrowLeft),
                input.key_pressed(egui::Key::ArrowRight),
                input.key_pressed(egui::Key::ArrowUp),
                input.key_pressed(egui::Key::ArrowDown),
                input.modifiers.shift,
                !input.modifiers.command && input.key_pressed(egui::Key::T),
                !input.modifiers.command && input.key_pressed(egui::Key::A),
                input.key_pressed(egui::Key::Delete) || input.key_pressed(egui::Key::Backspace),
                input.modifiers.command && input.key_pressed(egui::Key::S),
            )
        });

        if save {
            self.save();
        }
        // Escape closes the bar editor first; only without one does it stop.
        if escape && self.editing_bar.take().is_none() {
            self.want_playing = false;
            self.audio.send(Command::Stop);
        }
        if space {
            self.toggle_play();
        }
        if left {
            self.select(self.selected.saturating_sub(1), shift);
        }
        if right {
            self.select(self.selected + 1, shift);
        }
        if up || down {
            let step = if shift { COARSE_BPM_STEP } else { 1.0 };
            let delta = if down { -step } else { step };
            let bpm = (self.project.bars[self.selected].bpm + delta).clamp(MIN_BPM, MAX_BPM);
            self.set_bpm(bpm);
        }
        if tap {
            self.tap();
        }
        if add {
            self.add_bar();
        }
        if delete {
            self.remove_bars();
        }
    }

    fn transport(&mut self, ui: &mut egui::Ui, position: &Position, error: Option<&str>) {
        let mut play_clicked = false;
        let mut meter_change = None;
        let mut tap_clicked = false;
        let mut subdivision_change = None;
        let mut device_change = None;
        let mut volume_change = None;

        let meter = self.project.bars[self.selected].meter;
        let subdivision = self.project.subdivision;
        let device = self.project.device.clone();
        let devices = &self.devices;
        let save_error = self.save_error.as_deref();

        ui.horizontal_wrapped(|ui| {
            let playing = position.is_some();
            let (label, fill) = if playing {
                ("STOP", RED)
            } else {
                ("PLAY", EMERALD)
            };
            let play = egui::Button::new(egui::RichText::new(label).strong().color(TEXT))
                .min_size(egui::vec2(88.0, TRANSPORT_HEIGHT))
                .fill(fill);
            if ui.add(play).clicked() {
                play_clicked = true;
            }

            ui.separator();

            if ui.button("Tap").on_hover_text("T").clicked() {
                tap_clicked = true;
            }

            ui.separator();

            ui.label(egui::RichText::new("Meter").weak());
            let mut beats = meter.beats;
            if ui
                .add(egui::DragValue::new(&mut beats).range(1..=MAX_BEATS))
                .changed()
            {
                meter_change = Some(Meter::new(beats, meter.unit));
            }
            ui.label("/");
            let mut unit = meter.unit;
            egui::ComboBox::from_id_salt("meter_unit")
                .width(54.0)
                .selected_text(unit.to_string())
                .show_ui(ui, |ui| {
                    for option in Meter::UNITS {
                        if ui
                            .selectable_value(&mut unit, option, option.to_string())
                            .clicked()
                        {
                            meter_change = Some(Meter::new(beats, option));
                        }
                    }
                });

            ui.separator();

            ui.label(egui::RichText::new("Subdiv").weak());
            let mut selected_subdivision = subdivision;
            egui::ComboBox::from_id_salt("subdivision")
                .width(92.0)
                .selected_text(subdivision.label())
                .show_ui(ui, |ui| {
                    for option in Subdivision::ALL {
                        if ui
                            .selectable_value(&mut selected_subdivision, option, option.label())
                            .clicked()
                        {
                            subdivision_change = Some(option);
                        }
                    }
                });

            ui.separator();

            ui.allocate_ui_with_layout(
                egui::vec2(VOLUME_GROUP_WIDTH, TRANSPORT_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(egui::RichText::new("Vol").weak());
                    let widgets = &mut ui.style_mut().visuals.widgets;
                    for widget in [
                        &mut widgets.inactive,
                        &mut widgets.hovered,
                        &mut widgets.active,
                    ] {
                        widget.corner_radius = egui::CornerRadius::same(3);
                    }
                    let mut percent = (self.project.volume * 100.0).round() as u32;
                    if ui
                        .add_sized(
                            [VOLUME_SLIDER_WIDTH, TRANSPORT_HEIGHT],
                            egui::Slider::new(&mut percent, 0..=100).suffix("%"),
                        )
                        .on_hover_text("Master volume")
                        .changed()
                    {
                        volume_change = Some(percent as f32 / 100.0);
                    }
                },
            );

            ui.separator();

            ui.allocate_ui_with_layout(
                egui::vec2(DEVICE_GROUP_WIDTH, TRANSPORT_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(egui::RichText::new("device").weak());
                    let mut selected_device = device.clone();
                    egui::ComboBox::from_id_salt("device")
                        .width(200.0)
                        .selected_text(selected_device.clone())
                        .show_ui(ui, |ui| {
                            for device in devices {
                                let response = ui.selectable_value(
                                    &mut selected_device,
                                    device.name.clone(),
                                    device.name.as_str(),
                                );
                                if let Some(description) = &device.description {
                                    response.on_hover_text(description);
                                }
                            }
                        });

                    if selected_device != device {
                        device_change = Some(selected_device);
                    }
                },
            );

            if let Some(error) = error {
                let text = format!("audio: {error}");
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(text.clone()).color(ui.visuals().error_fg_color),
                    )
                    .truncate(),
                )
                .on_hover_text(text);
            }

            if let Some(error) = save_error {
                ui.add(
                    egui::Label::new(egui::RichText::new(error).color(ui.visuals().warn_fg_color))
                        .truncate(),
                )
                .on_hover_text(error);
            }
        });

        if play_clicked {
            self.toggle_play();
        }
        if let Some(meter) = meter_change {
            self.set_meter(meter);
        }
        if let Some(subdivision) = subdivision_change {
            self.project.subdivision = subdivision;
            self.touch(SequenceEdit::InPlace);
        }
        if let Some(device) = device_change {
            self.set_device(device);
        }
        if let Some(volume) = volume_change {
            self.set_volume(volume);
        }
        if tap_clicked {
            self.tap();
        }
    }

    fn set_volume(&mut self, volume: f32) {
        self.project.volume = volume.clamp(0.0, 1.0);
        self.audio.send(Command::Volume(self.project.volume));
        self.dirty_since = Some(Instant::now());
    }

    fn set_device(&mut self, device: String) {
        self.project.device = device;
        if !self
            .devices
            .iter()
            .any(|option| option.name == self.project.device)
        {
            self.devices.push(DeviceOption {
                name: self.project.device.clone(),
                description: None,
            });
        }
        self.audio
            .reopen(self.project.device.clone(), Arc::new(self.project.clone()));
        self.last_scroll_bar = None;
        if self.want_playing {
            self.audio.send(Command::Play);
        }
        self.touch(SequenceEdit::InPlace);
    }

    /// Shows the bars and returns what the pointer is over.
    fn bar_strip(&mut self, ui: &mut egui::Ui, position: &Position) -> Option<Hover> {
        let (lo, hi) = self.range();
        let playing_bar = position.map(|bar| bar.index);
        let next_bar = position
            .filter(|bar| bar.pass >= bar.passes)
            .map(|bar| (bar.index + 1) % self.project.bars.len());
        let mut clicked = None;
        let mut scroll_target = None;
        let mut add_clicked = false;
        let mut insert_after = None;
        let mut accent_edit: Option<(usize, usize)> = None;
        let mut wheel_edit: Option<(usize, BarZone, i32)> = None;
        let mut arrow_edit: Option<(usize, BarZone, i32)> = None;
        let mut edit_request: Option<(usize, egui::Pos2)> = None;
        let mut menu_action: Option<(usize, BarAction)> = None;
        let mut hover = None;
        let bar_count = self.project.bars.len();
        let step_size = ui.input(|input| StepSize::from_shift(input.modifiers.shift));
        let cap_wheel = self.dedupe_wheel;
        let appearing = self.appearing.and_then(|(index, since)| {
            let progress = since.elapsed().as_secs_f32() / APPEAR_SECS;
            (progress < 1.0).then_some((index, progress))
        });

        if appearing.is_some() {
            ui.ctx().request_repaint();
        }

        // A solid scrollbar stays visible whenever rows overflow, so cut-off
        // rows read as scrollable.
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Rows reserve room for one grown gap, so a hovered gap widens
                // within its row and the add cell counts as one more cell.
                let per_row =
                    (((ui.available_width() - INSERT_GAP_GROWTH) / (BAR_SIZE.x + BAR_GAP))
                        as usize)
                        .max(1);
                ui.spacing_mut().item_spacing.y = BAR_ROW_GAP;
                for row_start in (0..=bar_count).step_by(per_row) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        for index in row_start..(row_start + per_row).min(bar_count + 1) {
                            if index == bar_count {
                                let add_cell = add_bar_cell(ui);
                                if add_cell.hovered() {
                                    hover = Some(Hover::AddCell);
                                }

                                if add_cell.clicked() {
                                    add_clicked = true;
                                }

                                continue;
                            }

                            let bar = &self.project.bars[index];
                            let selected = index >= lo && index <= hi;
                            let selection = if selected {
                                Selection::Selected
                            } else {
                                Selection::Unselected
                            };
                            let state = match position {
                                Some(playing) if playing.index == index => BarState::Playing {
                                    beat: playing.beat,
                                    pass: playing.pass,
                                },
                                _ if next_bar == Some(index) => BarState::Next,
                                _ => BarState::Idle,
                            };
                            // Ease out, so the new bar settles into its place.
                            let shown = appearing
                                .filter(|&(appearing_index, _)| appearing_index == index)
                                .map_or(1.0, |(_, progress)| 1.0 - (1.0 - progress).powi(3));
                            let slide = egui::emath::TSTransform::from_translation(egui::vec2(
                                -(1.0 - shown) * APPEAR_OFFSET * (BAR_SIZE.x + BAR_GAP),
                                0.0,
                            ));
                            let cell = ui
                                .with_visual_transform(slide, |ui| {
                                    ui.multiply_opacity(shown);
                                    bar_cell(ui, bar, selection, state)
                                })
                                .inner;
                            let response = cell.response;
                            hover = hover.or(cell.hover);
                            let handled_click = cell.accent.is_some() || cell.nudge.is_some();
                            let over_repeat = response
                                .hover_pos()
                                .is_some_and(|pos| repeat_row(response.rect).contains(pos));
                            let editor_pos = response.rect.left_bottom() + egui::vec2(10.0, 8.0);

                            if let Some(beat) = cell.accent {
                                accent_edit = Some((index, beat));
                            } else if let Some((zone, direction)) = cell.nudge {
                                arrow_edit = Some((index, zone, direction));
                            } else if response.clicked() {
                                clicked = Some((index, ui.input(|input| input.modifiers.shift)));
                            } else if response.secondary_clicked() && !selected {
                                // The menu acts on the selection, so a right-click
                                // outside it selects the bar first.
                                clicked = Some((index, false));
                            }
                            if response.hovered() {
                                // The wheel edits bars; it scrolls only elsewhere.
                                ui.input_mut(|input| input.smooth_scroll_delta = egui::Vec2::ZERO);
                            }

                            if response.hovered()
                                && let Some(pos) = response.hover_pos()
                            {
                                let steps = ui.input(|input| wheel_steps(input, cap_wheel));
                                if steps != 0 {
                                    wheel_edit = Some((index, bar_zone(response.rect, pos), steps));
                                }
                            }
                            if response.double_clicked() && !handled_click && !over_repeat {
                                edit_request = Some((index, editor_pos));
                            }

                            response.context_menu(|ui| {
                                if ui
                                    .add(egui::Button::new("Edit…").shortcut_text("Double-click"))
                                    .clicked()
                                {
                                    menu_action = Some((index, BarAction::Edit(editor_pos)));
                                }

                                if ui
                                    .add(egui::Button::new("Duplicate").shortcut_text("A"))
                                    .clicked()
                                {
                                    menu_action = Some((index, BarAction::Duplicate));
                                }

                                let removing = hi - lo + 1;
                                let label = match removing {
                                    1 => "Delete".to_owned(),
                                    count => format!("Delete {count} bars"),
                                };
                                if ui
                                    .add_enabled(
                                        removing < bar_count,
                                        egui::Button::new(label).shortcut_text("Del"),
                                    )
                                    .clicked()
                                {
                                    menu_action = Some((index, BarAction::Delete));
                                }
                            });
                            if playing_bar == Some(index) && self.last_scroll_bar != Some(index) {
                                ui.scroll_to_rect(response.rect, Some(egui::Align::Center));
                                scroll_target = Some(index);
                            }
                            if index + 1 < self.project.bars.len() {
                                let gap = insert_gap(ui, index, response.rect);
                                if gap.hovered() {
                                    hover = Some(Hover::Gap);
                                }

                                if gap.clicked() {
                                    insert_after = Some(index);
                                }
                            } else {
                                ui.add_space(BAR_GAP);
                            }
                        }
                    });
                }
            });

        if let Some(index) = scroll_target {
            self.last_scroll_bar = Some(index);
        }
        if let Some((index, extend)) = clicked {
            self.select(index, extend);
        }
        if let Some((bar, beat)) = accent_edit
            && let Some(accent) = self.project.bars[bar].accents.get_mut(beat)
        {
            *accent = accent.cycle();
            self.selected = bar;
            self.anchor = bar;
            self.touch(SequenceEdit::InPlace);
        }
        if let Some((index, zone, steps)) = wheel_edit {
            let sign = steps.signum();
            let now = Instant::now();
            let duplicate = self.dedupe_wheel
                && self.wheel_guard.is_some_and(|(last, last_sign)| {
                    last_sign == sign && now.duration_since(last) < Duration::from_millis(20)
                });
            if !duplicate {
                self.wheel_guard = Some((now, sign));
                self.nudge_bar(index, zone, steps, step_size);
            }
        }

        if let Some((index, zone, direction)) = arrow_edit {
            self.nudge_bar(index, zone, direction, step_size);
        }

        if let Some((index, pos)) = edit_request {
            self.select(index, false);
            self.editing_bar = Some((index, pos));
        }

        if let Some((index, action)) = menu_action {
            match action {
                BarAction::Edit(pos) => {
                    self.select(index, false);
                    self.editing_bar = Some((index, pos));
                }
                BarAction::Duplicate => self.insert_bar_after(index),
                BarAction::Delete => self.remove_bars(),
            }
        }
        if let Some(index) = insert_after {
            self.insert_bar_after(index);
        }
        if add_clicked {
            self.append_bar();
        }

        hover
    }

    /// Changes the meter, tempo or repeat count of one bar by `steps` and
    /// selects it.
    fn nudge_bar(&mut self, index: usize, zone: BarZone, steps: i32, step_size: StepSize) {
        let bar = &mut self.project.bars[index];
        match (zone, step_size) {
            (BarZone::Meter, StepSize::Coarse) => {
                let current = Meter::UNITS
                    .iter()
                    .position(|&candidate| candidate == bar.meter.unit)
                    .unwrap_or(1) as i32;
                let len = Meter::UNITS.len() as i32;
                let next = (current + steps.signum()).rem_euclid(len);
                bar.set_meter(Meter::new(bar.meter.beats, Meter::UNITS[next as usize]));
            }
            (BarZone::Meter, StepSize::Fine) => {
                let beats =
                    (i32::from(bar.meter.beats) + steps).clamp(1, i32::from(MAX_BEATS)) as u8;
                bar.set_meter(Meter::new(beats, bar.meter.unit));
            }
            (BarZone::Tempo, _) => {
                let step = match step_size {
                    StepSize::Fine => 1.0,
                    StepSize::Coarse => COARSE_BPM_STEP,
                };
                bar.bpm = (bar.bpm + f64::from(steps) * step).clamp(MIN_BPM, MAX_BPM);
            }
            (BarZone::Repeat, _) => {
                let step = match step_size {
                    StepSize::Fine => 1,
                    StepSize::Coarse => COARSE_REPEAT_STEP,
                };
                bar.repeats = bar.repeats.step(steps * step);
            }
            (BarZone::Dots, _) => return,
        }

        self.select(index, false);
        self.touch(SequenceEdit::InPlace);
    }

    fn insert_bar_after(&mut self, index: usize) {
        let index = index.min(self.project.bars.len() - 1);
        let source = self.project.bars[index].clone();
        self.project.bars.insert(index + 1, source);
        self.selected = index + 1;
        self.anchor = self.selected;
        self.touch(SequenceEdit::Inserted(self.selected));
    }

    fn shortcut_sheet(&mut self, ctx: &egui::Context) {
        if self.shortcut_sheet == Sheet::Closed {
            return;
        }

        let modal = egui::Modal::new(egui::Id::unique("shortcut_sheet"))
            .frame(
                egui::Frame::popup(&ctx.global_style())
                    .fill(PANEL)
                    .inner_margin(egui::Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.heading("Keyboard shortcuts");
                ui.add_space(12.0);

                for (title, shortcuts) in SHORTCUTS {
                    ui.label(egui::RichText::new(title).small().color(TEXT_WEAK));
                    ui.add_space(4.0);
                    egui::Grid::new(title)
                        .num_columns(2)
                        .spacing(egui::vec2(16.0, 6.0))
                        .min_col_width(96.0)
                        .show(ui, |ui| {
                            for (keys, action) in shortcuts {
                                keycap(ui, keys);
                                ui.label(*action);
                                ui.end_row();
                            }
                        });
                    ui.add_space(14.0);
                }
            });

        if modal.should_close() {
            self.shortcut_sheet = Sheet::Closed;
        }
    }

    fn bar_editor(&mut self, ctx: &egui::Context) {
        let Some((index, pos)) = self.editing_bar else {
            return;
        };
        if index >= self.project.bars.len() {
            self.editing_bar = None;
            return;
        }
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.editing_bar = None;
            return;
        }

        let mut open = true;
        let mut changed = false;
        egui::Window::new(format!("Bar {}", index + 1))
            .fixed_pos(pos)
            .resizable(false)
            .collapsible(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Meter").color(TEXT_WEAK));
                    let mut beats = self.project.bars[index].meter.beats;
                    if ui
                        .add(egui::DragValue::new(&mut beats).range(1..=MAX_BEATS))
                        .changed()
                    {
                        let unit = self.project.bars[index].meter.unit;
                        self.project.bars[index].set_meter(Meter::new(beats, unit));
                        changed = true;
                    }
                    ui.label("/");
                    let mut unit = self.project.bars[index].meter.unit;
                    let mut new_unit = None;
                    egui::ComboBox::from_id_salt("bar_editor_unit")
                        .width(58.0)
                        .selected_text(unit.to_string())
                        .show_ui(ui, |ui| {
                            for option in Meter::UNITS {
                                if ui
                                    .selectable_value(&mut unit, option, option.to_string())
                                    .clicked()
                                {
                                    new_unit = Some(option);
                                }
                            }
                        });
                    if let Some(option) = new_unit {
                        let beats = self.project.bars[index].meter.beats;
                        self.project.bars[index].set_meter(Meter::new(beats, option));
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Tempo").color(TEXT_WEAK));
                    let mut bpm = self.project.bars[index].bpm;
                    if ui
                        .add(
                            egui::DragValue::new(&mut bpm)
                                .range(MIN_BPM..=MAX_BPM)
                                .speed(0.5)
                                .max_decimals(1)
                                .min_decimals(0),
                        )
                        .changed()
                    {
                        self.project.bars[index].bpm = bpm.clamp(MIN_BPM, MAX_BPM);
                        changed = true;
                    }
                    ui.label("BPM");
                });
                ui.label(
                    egui::RichText::new("Wheel the bar to nudge tempo. Esc closes.")
                        .small()
                        .color(TEXT_WEAK),
                );
            });

        if changed {
            self.touch(SequenceEdit::InPlace);
        }
        if !open {
            self.editing_bar = None;
        }
    }
}

impl eframe::App for NateApp {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        if ctx.input(|input| input.viewport().close_requested()) {
            self.save();
        }

        self.keyboard(&ctx);
        let position = self.audio.status.position();
        let info = self.audio.info.lock().unwrap().clone();
        let error = self.audio.error.lock().unwrap().clone();

        egui::Panel::top("transport")
            .frame(egui::Frame::new().inner_margin(PANEL_MARGIN).fill(PANEL))
            .show(root, |ui| {
                self.transport(ui, &position, error.as_deref());
            });

        // Drawn before the bars, so the hint uses the previous frame's hover.
        egui::Panel::bottom("hints")
            .frame(egui::Frame::new().inner_margin(STATUS_MARGIN).fill(PANEL))
            .show(root, |ui| {
                if hints(ui, self.hover).clicked() {
                    self.shortcut_sheet = Sheet::Open;
                }
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(PANEL_MARGIN).fill(PANEL))
            .show(root, |ui| {
                self.hover = self.bar_strip(ui, &position);
            });

        self.bar_editor(&ctx);
        self.shortcut_sheet(&ctx);

        if let Some(since) = self.dirty_since {
            let delay = Duration::from_millis(400);
            match delay.checked_sub(since.elapsed()) {
                Some(remaining) => ctx.request_repaint_after(remaining),
                None => self.save(),
            }
        }

        if error.is_some() && position.is_none() {
            self.want_playing = false;
        }
        if position.is_some() || self.want_playing {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if info.rate == 0 {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

/// Keyboard shortcuts for the shortcut sheet, as titled groups of
/// (keys, action).
const SHORTCUTS: [(&str, &[(&str, &str)]); 4] = [
    (
        "Playback",
        &[
            ("Space", "Play or stop"),
            ("Esc", "Stop"),
            ("T", "Tap the tempo"),
        ],
    ),
    (
        "Tempo of the selection",
        &[("↑ ↓", "BPM ±1"), ("Shift ↑ ↓", "BPM ±5")],
    ),
    (
        "Bars",
        &[
            ("← →", "Select"),
            ("Shift ← →", "Extend selection"),
            ("A", "Add a copy after the selection"),
            ("Del", "Delete the selection"),
        ],
    ),
    ("General", &[("Ctrl S", "Save"), ("? or F1", "Shortcuts")]),
];

/// Shows what the pointer can do where it is, and the entry to the shortcut
/// sheet. Returns the entry's response.
fn hints(ui: &mut egui::Ui, hover: Option<Hover>) -> egui::Response {
    ui.style_mut().override_text_style = Some(egui::TextStyle::Small);
    ui.horizontal(|ui| {
        let (note, gestures) = hover_hints(hover);

        if let Some(note) = note {
            ui.label(note);
            ui.add_space(8.0);
        }

        for (gesture, action) in gestures {
            keycap(ui, gesture);
            ui.label(egui::RichText::new(*action).color(TEXT_WEAK));
            ui.add_space(10.0);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Weak at rest, so the label brightens on hover like a link.
            ui.visuals_mut().override_text_color = None;
            ui.visuals_mut().widgets.inactive.fg_stroke.color = TEXT_WEAK;
            let label = ui.add(egui::Button::new("Shortcuts").frame(false));
            let key = keycap(ui, "?").interact(egui::Sense::click());
            let entry = label | key;

            if entry.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }

            entry
        })
        .inner
    })
    .inner
}

fn keycap(ui: &mut egui::Ui, keys: &str) -> egui::Response {
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, BORDER))
        .corner_radius(egui::CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| ui.label(egui::RichText::new(keys).color(TEXT)))
        .response
}

fn wheel_steps(input: &egui::InputState, cap_one: bool) -> i32 {
    let mut lines = 0.0f32;
    for event in &input.events {
        if let egui::Event::MouseWheel { unit, delta, .. } = event {
            lines += match unit {
                egui::MouseWheelUnit::Line => delta.y,
                egui::MouseWheelUnit::Point => delta.y / 50.0,
                egui::MouseWheelUnit::Page => delta.y,
            };
        }
    }
    let steps = lines.round() as i32;
    if cap_one {
        steps.signum()
    } else {
        steps.clamp(-8, 8)
    }
}

/// An entry of a bar's right-click menu.
#[derive(Clone, Copy)]
enum BarAction {
    Edit(egui::Pos2),
    Duplicate,
    Delete,
}

/// The areas of a bar card. The wheel changes the meter, the tempo or the
/// repeat count, the nudge arrows the meter or the tempo; clicks in the dot
/// row cycle accents.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BarZone {
    Meter,
    Tempo,
    Dots,
    Repeat,
}

/// How far one wheel notch or arrow click moves a value.
#[derive(Clone, Copy)]
enum StepSize {
    Fine,
    Coarse,
}

impl StepSize {
    fn from_shift(shift: bool) -> Self {
        if shift { Self::Coarse } else { Self::Fine }
    }
}

fn bar_zone(rect: egui::Rect, pos: egui::Pos2) -> BarZone {
    if pos.y >= repeat_row(rect).top() {
        BarZone::Repeat
    } else if pos.y < rect.top() + TEMPO_ZONE_HEIGHT {
        BarZone::Tempo
    } else if pos.y < meter_zone_bottom(rect) {
        BarZone::Meter
    } else {
        BarZone::Dots
    }
}

fn meter_zone_bottom(rect: egui::Rect) -> f32 {
    dot_row_y(rect) - DOT_BAND_REACH
}

fn repeat_row(rect: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(rect.left(), rect.bottom() - REPEAT_ROW_HEIGHT),
        rect.right_bottom(),
    )
}

/// The band around a zone's value that is highlighted on hover and holds the
/// nudge arrows.
fn value_band(rect: egui::Rect, zone: BarZone) -> Option<egui::Rect> {
    let (center, height) = match zone {
        BarZone::Tempo => (TEMPO_VALUE_Y, TEMPO_BAND_HEIGHT),
        BarZone::Meter => (METER_VALUE_Y, METER_BAND_HEIGHT),
        BarZone::Dots | BarZone::Repeat => return None,
    };
    Some(band_around(rect, rect.top() + center, height))
}

/// A band across the bar, short of its edges, centred at `center_y`.
fn band_around(rect: egui::Rect, center_y: f32, height: f32) -> egui::Rect {
    egui::Rect::from_center_size(
        egui::pos2(rect.center().x, center_y),
        egui::vec2(rect.width() - 8.0, height),
    )
}

/// The up and down arrow hit areas at the right edge of a value band.
fn nudge_arrows(band: egui::Rect) -> [(egui::Rect, i32); 2] {
    let x = band.right() - ARROW_INSET;
    let y = band.center().y;
    let size = egui::vec2(ARROW_HIT_WIDTH, ARROW_HIT_HEIGHT);
    [
        (
            egui::Rect::from_center_size(egui::pos2(x, y - ARROW_HIT_HEIGHT / 2.0), size),
            1,
        ),
        (
            egui::Rect::from_center_size(egui::pos2(x, y + ARROW_HIT_HEIGHT / 2.0), size),
            -1,
        ),
    ]
}

fn paint_arrow(painter: &egui::Painter, hit: egui::Rect, direction: i32, color: egui::Color32) {
    let center = hit.center();
    let tip = -(direction as f32) * ARROW_HEIGHT;
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(center.x, center.y + tip / 2.0),
            egui::pos2(center.x + ARROW_SIZE, center.y - tip / 2.0),
            egui::pos2(center.x - ARROW_SIZE, center.y - tip / 2.0),
        ],
        color,
        egui::Stroke::NONE,
    ));
}

fn fmt_bpm(bpm: f64) -> String {
    if (bpm - bpm.round()).abs() < 0.05 {
        format!("{bpm:.0}")
    } else {
        format!("{bpm:.1}")
    }
}

/// Whether a bar is in the selection.
#[derive(Clone, Copy)]
enum Selection {
    Selected,
    Unselected,
}

/// A bar's part in playback.
#[derive(Clone, Copy)]
enum BarState {
    Idle,
    /// Plays after the current bar.
    Next,
    /// Plays now, at this beat and one-based pass.
    Playing {
        beat: u32,
        pass: u32,
    },
}

fn bar_cell(ui: &mut egui::Ui, bar: &Bar, selection: Selection, state: BarState) -> BarCell {
    let (rect, response) = ui.allocate_exact_size(BAR_SIZE, egui::Sense::click());
    let beats = bar.accents.len();
    let hover_pos = response.hover_pos();
    let hovered_beat = hover_pos.and_then(|pos| dot_at(rect, beats, pos));
    let hovered_repeat = hover_pos.is_some_and(|pos| repeat_row(rect).contains(pos));
    let hovered_zone = hover_pos.and_then(|pos| {
        let zone = bar_zone(rect, pos);
        value_band(rect, zone).map(|band| (zone, band))
    });
    let arrow_at = |pos: egui::Pos2| {
        hovered_zone.and_then(|(zone, band)| {
            nudge_arrows(band)
                .into_iter()
                .find(|(hit, _)| hit.contains(pos))
                .map(|(_, direction)| (zone, direction))
        })
    };
    let hovered_arrow = hover_pos.and_then(arrow_at);
    let clicked_pos = response
        .clicked()
        .then(|| response.interact_pointer_pos())
        .flatten();
    let accent = clicked_pos.and_then(|pos| dot_at(rect, beats, pos));
    let nudge = clicked_pos.and_then(arrow_at);

    if hovered_beat.is_some() || hovered_arrow.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let fill = match selection {
            Selection::Selected => SURFACE_HOVER,
            Selection::Unselected => SURFACE,
        };
        let stroke = match state {
            BarState::Playing { .. } => egui::Stroke::new(2.0, GOLD),
            BarState::Next => egui::Stroke::new(2.0, EMERALD),
            BarState::Idle => egui::Stroke::new(1.0, BORDER),
        };
        let playing_beat = match state {
            BarState::Playing { beat, .. } => Some(beat),
            BarState::Next | BarState::Idle => None,
        };

        let painter = ui.painter();
        painter.rect_filled(rect, egui::CornerRadius::same(10), fill);
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(10),
            stroke,
            egui::StrokeKind::Inside,
        );

        if let Some((_, band)) = hovered_zone {
            painter.rect_filled(band, egui::CornerRadius::same(7), ZONE_HOVER);

            for (hit, direction) in nudge_arrows(band) {
                let color = if hovered_arrow.is_some_and(|(_, hovered)| hovered == direction) {
                    TEXT
                } else {
                    TEXT_WEAK
                };
                paint_arrow(painter, hit, direction, color);
            }
        }

        let x = rect.center().x;
        let tempo_text = fmt_bpm(bar.bpm);
        let tempo_label = |size| {
            painter.layout_no_wrap(tempo_text.clone(), egui::FontId::proportional(size), TEXT)
        };
        let free_width = rect.width() - 2.0 * (DOT_INSET + ARROW_INSET + ARROW_SIZE);
        let full_size = tempo_label(TEMPO_FONT_SIZE);
        // A narrower label keeps the centre of the full-size one, so it stays
        // level with the nudge arrows.
        let center = egui::pos2(x, rect.top() + TEMPO_VALUE_Y);
        let label = if full_size.size().x <= free_width {
            full_size
        } else {
            tempo_label(TEMPO_FONT_SIZE_WIDE)
        };

        // The variable font's weight axis is not selectable through egui, so
        // paint the value twice at a slight offset to embolden it.
        for bold_offset in [-TEMPO_BOLD_OFFSET, TEMPO_BOLD_OFFSET] {
            let anchor = egui::Align2::CENTER_CENTER
                .anchor_size(center + egui::vec2(bold_offset, 0.0), label.size())
                .min;
            painter.galley(anchor, label.clone(), TEXT);
        }

        painter.text(
            egui::pos2(x, rect.top() + METER_VALUE_Y),
            egui::Align2::CENTER_CENTER,
            bar.meter.label(),
            egui::FontId::proportional(METER_FONT_SIZE),
            TEXT,
        );

        if beats > 0 {
            let (start, spacing) = dot_layout(rect, beats);
            let y = dot_row_y(rect);
            let normal_dot = if playing_beat.is_some() {
                TEXT
            } else {
                TEXT_WEAK
            };
            let hover_bg = egui::Color32::from_rgba_unmultiplied(0xec, 0xe7, 0xde, 32);
            for (beat, accent) in bar.accents.iter().enumerate() {
                let center = egui::pos2(start + spacing * beat as f32, y);
                if hovered_beat == Some(beat) {
                    painter.circle_filled(center, 8.5, hover_bg);
                }
                let current = playing_beat == Some(beat as u32);
                let boost = if current { 1.4 } else { 0.0 };
                match accent {
                    Accent::Strong => {
                        painter.circle_filled(center, 3.2 + boost, GOLD);
                    }
                    Accent::Normal => {
                        painter.circle_filled(center, 2.1 + boost, normal_dot);
                    }
                    Accent::Muted => {
                        painter.circle_stroke(
                            center,
                            2.1 + boost,
                            egui::Stroke::new(if current { 2.0 } else { 1.2 }, normal_dot),
                        );
                    }
                }
                if current {
                    painter.circle_stroke(center, 6.6, egui::Stroke::new(1.6, TEXT));
                }
            }
        }

        let repeat_center = repeat_row(rect).center();
        if hovered_repeat {
            painter.rect_filled(
                band_around(rect, repeat_center.y, REPEAT_BAND_HEIGHT),
                egui::CornerRadius::same(7),
                ZONE_HOVER,
            );
        }

        let repeats = bar.repeats.count();
        // The pass comes from the audio thread and can lag a lowered count.
        let label = match state {
            BarState::Playing { pass, .. } if repeats > 1 => {
                format!("{}/{repeats}", pass.min(repeats))
            }
            _ => format!("×{repeats}"),
        };
        let color = if repeats > 1 {
            GOLD
        } else if hovered_repeat {
            TEXT
        } else {
            TEXT_WEAK
        };
        let galley =
            painter.layout_no_wrap(label, egui::TextStyle::Body.resolve(ui.style()), color);
        let ink = galley.mesh_bounds;
        painter.galley(
            egui::pos2(
                repeat_center.x - ink.center().x,
                repeat_center.y - ink.center().y,
            ),
            galley,
            color,
        );
    }

    let hover = if hovered_repeat {
        Some(Hover::Repeat)
    } else {
        match (hovered_beat, hovered_zone) {
            (Some(beat), _) => bar
                .accents
                .get(beat)
                .map(|&accent| Hover::Beat(beat, accent)),
            (None, Some((BarZone::Meter, _))) => Some(Hover::Meter),
            (None, Some((BarZone::Tempo, _))) => Some(Hover::Tempo),
            (None, _) => None,
        }
    };
    BarCell {
        response,
        accent,
        nudge,
        hover,
    }
}

/// The part of the bar strip under the pointer, for the hint line.
#[derive(Clone, Copy)]
enum Hover {
    Meter,
    Tempo,
    Beat(usize, Accent),
    Repeat,
    Gap,
    AddCell,
}

/// Pointer gestures and keys as (gesture, action).
type Gestures = &'static [(&'static str, &'static str)];

/// What the pointer can do where it is: a note on the hovered part, if it
/// needs one, and the gestures that apply there.
fn hover_hints(hover: Option<Hover>) -> (Option<String>, Gestures) {
    const VALUE_MENU: [(&str, &str); 2] = [("Double-click", "Edit"), ("Right-click", "Menu")];
    match hover {
        Some(Hover::Meter) => (
            None,
            &[
                ("Wheel", "Beats"),
                ("Shift Wheel", "Note value"),
                VALUE_MENU[0],
                VALUE_MENU[1],
            ],
        ),
        Some(Hover::Tempo) => (
            None,
            &[
                ("Wheel", "BPM ±1"),
                ("Shift Wheel", "BPM ±5"),
                VALUE_MENU[0],
                VALUE_MENU[1],
            ],
        ),
        Some(Hover::Beat(beat, accent)) => (
            Some(format!("Beat {} is {}", beat + 1, accent.label())),
            &[("Click", "Cycle strong, normal, muted")],
        ),
        Some(Hover::Repeat) => (
            None,
            &[("Wheel", "Repeats ±1"), ("Shift Wheel", "Repeats ±5")],
        ),
        Some(Hover::Gap) => (None, &[("Click", "Insert a copy of the bar on the left")]),
        Some(Hover::AddCell) => (None, &[("Click", "Add a copy of the last bar")]),
        None => (
            None,
            &[
                ("Space", "Play or stop"),
                ("Click", "Select a bar"),
                ("Shift-click", "Select a range"),
                ("Right-click", "Bar menu"),
            ],
        ),
    }
}

/// What happened to a bar card this frame.
struct BarCell {
    response: egui::Response,
    /// The beat whose dot was clicked.
    accent: Option<usize>,
    /// A click on a nudge arrow: the zone and the direction, +1 or -1.
    nudge: Option<(BarZone, i32)>,
    hover: Option<Hover>,
}

fn dot_at(rect: egui::Rect, beats: usize, pos: egui::Pos2) -> Option<usize> {
    if beats == 0 {
        return None;
    }
    if pos.y < dot_row_y(rect) - DOT_BAND_REACH || pos.y >= repeat_row(rect).top() {
        return None;
    }
    let (start, spacing) = dot_layout(rect, beats);
    if spacing <= 0.0 {
        return None;
    }
    let index = ((pos.x - start) / spacing).round();
    if !index.is_finite() {
        return None;
    }
    Some((index.max(0.0) as usize).min(beats - 1))
}

fn dot_row_y(rect: egui::Rect) -> f32 {
    rect.bottom() - DOT_ROW_OFFSET
}

/// The x of the first beat dot and the spacing between dots.
fn dot_layout(rect: egui::Rect, beats: usize) -> (f32, f32) {
    let spacing = (rect.width() - 2.0 * DOT_INSET) / beats as f32;
    (rect.left() + DOT_INSET + spacing / 2.0, spacing)
}

fn insert_gap(ui: &mut egui::Ui, after: usize, neighbor: egui::Rect) -> egui::Response {
    let id = ui.scope_id().with(("insert_gap", after));
    let previous_open_fraction = ui
        .ctx()
        .data(|data| data.get_temp::<f32>(id.with("width")).unwrap_or(0.0));
    let open_width = BAR_GAP + INSERT_GAP_GROWTH * previous_open_fraction;
    let hit = ui
        .input(|input| input.pointer.hover_pos())
        .is_some_and(|pos| {
            pos.x >= neighbor.right()
                && pos.x < neighbor.right() + open_width
                && pos.y >= neighbor.top()
                && pos.y <= neighbor.bottom()
        });
    // Open the control and its gap only once the pointer rests on the gap, so
    // sweeping across the strip does not make every gap open and shift a row.
    let now = ui.input(|input| input.time);
    let hovered_since = ui.ctx().data_mut(|data| {
        let key = id.with("hovered_since");
        if hit {
            *data.get_temp_mut_or(key, now)
        } else {
            data.remove::<f64>(key);
            now
        }
    });
    let waiting = INSERT_HOVER_DELAY - (now - hovered_since);
    let armed = hit && waiting <= 0.0;
    if hit && !armed {
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f64(waiting));
    }

    let open_fraction = ui.ctx().animate_bool_with_time(id, armed, INSERT_ANIM_SECS);
    ui.ctx()
        .data_mut(|data| data.insert_temp(id.with("width"), open_fraction));

    if (armed && open_fraction < 1.0) || (!armed && open_fraction > 0.0) {
        ui.ctx().request_repaint();
    }

    let gap = BAR_GAP + INSERT_GAP_GROWTH * open_fraction;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(gap, neighbor.height()), egui::Sense::click());
    if hit || response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let center = rect.center();
        let radius = INSERT_RADIUS;
        let top = rect.top() + INSERT_DIVIDER_INSET;
        let bottom = rect.bottom() - INSERT_DIVIDER_INSET;

        if open_fraction > 0.01 {
            let alpha = (open_fraction * 255.0) as u8;
            let split = radius + INSERT_DIVIDER_CLEARANCE;
            let divider = egui::Stroke::new(
                1.0,
                egui::Color32::from_rgba_unmultiplied(TEAL.r(), TEAL.g(), TEAL.b(), alpha),
            );
            painter.line_segment(
                [
                    egui::pos2(center.x, top),
                    egui::pos2(center.x, center.y - split),
                ],
                divider,
            );
            painter.line_segment(
                [
                    egui::pos2(center.x, center.y + split),
                    egui::pos2(center.x, bottom),
                ],
                divider,
            );
            painter.circle_filled(
                center,
                radius,
                egui::Color32::from_rgba_unmultiplied(
                    SURFACE_ACTIVE.r(),
                    SURFACE_ACTIVE.g(),
                    SURFACE_ACTIVE.b(),
                    (open_fraction * 235.0) as u8,
                ),
            );
            painter.circle_stroke(
                center,
                radius,
                egui::Stroke::new(
                    1.5,
                    egui::Color32::from_rgba_unmultiplied(TEAL.r(), TEAL.g(), TEAL.b(), alpha),
                ),
            );
            let arm = INSERT_PLUS_ARM;
            let plus = egui::Color32::from_rgba_unmultiplied(TEXT.r(), TEXT.g(), TEXT.b(), alpha);
            let plus_stroke = egui::Stroke::new(2.0, plus);
            painter.line_segment(
                [
                    egui::pos2(center.x, center.y - arm),
                    egui::pos2(center.x, center.y + arm),
                ],
                plus_stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(center.x - arm, center.y),
                    egui::pos2(center.x + arm, center.y),
                ],
                plus_stroke,
            );
        }
    }
    response
}

fn add_bar_cell(ui: &mut egui::Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(BAR_SIZE, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if response.hovered() {
            SURFACE_HOVER
        } else {
            SURFACE
        };
        let stroke = if response.hovered() {
            egui::Stroke::new(1.5, TEAL)
        } else {
            egui::Stroke::new(1.0, BORDER)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, egui::CornerRadius::same(10), fill);
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(10),
            stroke,
            egui::StrokeKind::Inside,
        );
        painter.text(
            egui::pos2(rect.center().x, rect.center().y - 12.0),
            egui::Align2::CENTER_CENTER,
            "+",
            egui::FontId::proportional(34.0),
            TEXT_WEAK,
        );
        painter.text(
            egui::pos2(rect.center().x, rect.center().y + 22.0),
            egui::Align2::CENTER_CENTER,
            "bar",
            egui::FontId::proportional(12.0),
            TEXT_WEAK,
        );
    }
    response
}
