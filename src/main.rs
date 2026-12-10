mod audio;
mod engine;
mod model;
mod ui;

fn main() -> eframe::Result {
    let paths = model::Paths::resolve();
    let project = model::Project::load(&paths);

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("nate — metronome")
            .with_inner_size([1080.0, 620.0])
            .with_min_inner_size([760.0, 440.0]),
        ..Default::default()
    };

    eframe::run_native(
        "nate",
        options,
        Box::new(move |cc| Ok(Box::new(ui::NateApp::new(cc, project, paths)))),
    )
}
