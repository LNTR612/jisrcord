//! The window of the Jisr installer.
#![windows_subsystem = "windows"]
mod work;

use eframe::egui::{self, vec2, Align, Color32, CornerRadius, FontId, Layout, Margin, RichText, Stroke};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use work::Install;

const BACK: Color32 = Color32::from_rgb(13, 11, 12);
const FIELD: Color32 = Color32::from_rgb(33, 26, 28);
const EDGE: Color32 = Color32::from_rgb(74, 34, 38);
const RED: Color32 = Color32::from_rgb(212, 27, 44);
const DEEP: Color32 = Color32::from_rgb(130, 17, 29);
const BLOOD: Color32 = Color32::from_rgb(58, 14, 20);
const TEXT: Color32 = Color32::from_rgb(243, 238, 239);
const QUIET: Color32 = Color32::from_rgb(176, 160, 163);

fn main() -> eframe::Result {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |what| {
        work::note(&format!("The installer fell: {what}"));
        before(what);
    }));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Jisr Installer")
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([860.0, 700.0])
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../../assets/installer.png")).unwrap_or_default()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("Jisr Installer", options, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))))
}

#[derive(Clone, PartialEq)]
enum Pick {
    Found(usize),
    Download,
    Custom,
}

/// What a thread at work says.
enum News {
    Step(String, f32),
    Done(Result<String, String>),
}

enum Status {
    Idle,
    Busy(String, f32),
    Good(String),
    Bad(String),
}

struct App {
    installs: Vec<Install>,
    pick: Pick,
    custom: String,
    installed: Option<String>,
    latest: Option<Result<String, String>>,
    asked: Receiver<Result<String, String>>,
    job: Option<Receiver<News>>,
    status: Status,
    confirm: bool,
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        look(ctx);
        let (tell, asked) = channel();
        let again = ctx.clone();
        std::thread::spawn(move || {
            let _ = tell.send(work::latest().map_err(|err| format!("{err:#}")));
            again.request_repaint();
        });
        let mut app = Self {
            installs: Vec::new(),
            pick: Pick::Download,
            custom: String::new(),
            installed: None,
            latest: None,
            asked,
            job: None,
            status: Status::Idle,
            confirm: false,
        };
        app.look_around();
        app
    }

    /// Reads again what is on this computer, and selects the Discord Jisr uses now.
    fn look_around(&mut self) {
        self.installs = work::installs();
        self.installed = work::installed();
        self.pick = match work::chosen() {
            Some(path) => match self.installs.iter().position(|install| install.path == path) {
                Some(at) => Pick::Found(at),
                None => {
                    self.custom = path.display().to_string();
                    Pick::Custom
                }
            },
            None if self.installed.is_some() => self.installs.iter().position(|i| i.kind == work::Kind::Own).map_or(Pick::Found(0), Pick::Found),
            None => Pick::Found(0),
        };
        if self.pick == Pick::Found(0) && self.installs.is_empty() {
            self.pick = Pick::Download;
        }
    }

    fn start(&mut self, ctx: &egui::Context, job: impl FnOnce(&dyn Fn(String, f32)) -> anyhow::Result<String> + Send + 'static) {
        let (tell, news) = channel();
        let ctx = ctx.clone();
        self.job = Some(news);
        self.status = Status::Busy("Starting".into(), 0.0);
        std::thread::spawn(move || {
            let step = |text, part| {
                let _ = tell.send(News::Step(text, part));
                ctx.request_repaint();
            };
            let end = job(&step).map_err(|err| format!("{err:#}"));
            if let Err(why) = &end {
                work::note(why);
            }
            let _ = tell.send(News::Done(end));
            ctx.request_repaint();
        });
    }

    fn install(&mut self, ctx: &egui::Context) {
        let phoenix = match &self.pick {
            Pick::Found(at) => self.installs.get(*at).map(|install| install.path.clone()),
            Pick::Download => None,
            Pick::Custom => Some(PathBuf::from(self.custom.trim().trim_matches('"'))),
        };
        self.start(ctx, move |tell| work::install(phoenix.as_deref(), tell));
    }

    fn listen(&mut self) {
        if let Ok(latest) = self.asked.try_recv() {
            self.latest = Some(latest);
        }
        let Some(job) = &self.job else { return };
        let mut done = None;
        for news in job.try_iter() {
            match news {
                News::Step(text, part) => self.status = Status::Busy(text, part),
                News::Done(end) => done = Some(end),
            }
        }
        if let Some(end) = done {
            self.job = None;
            self.look_around();
            self.status = match end {
                Ok(text) => Status::Good(text),
                Err(text) => Status::Bad(text),
            };
        }
    }
}

/// Black and red, with the font of Windows itself, which also has Arabic for folder names.
fn look(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(bytes) = std::fs::read(PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join("Fonts/segoeui.ttf")) {
        fonts.font_data.insert("system".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "system".into());
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles.insert(egui::TextStyle::Body, FontId::proportional(18.0));
        style.text_styles.insert(egui::TextStyle::Button, FontId::proportional(18.0));
        style.text_styles.insert(egui::TextStyle::Heading, FontId::proportional(27.0));
        style.spacing.item_spacing = vec2(9.0, 7.0);
        style.spacing.icon_width = 21.0;
        style.spacing.icon_width_inner = 11.0;
        style.spacing.icon_spacing = 8.0;
        style.interaction.selectable_labels = false;
        let look = &mut style.visuals;
        look.panel_fill = BACK;
        look.window_fill = Color32::from_rgb(22, 17, 19);
        look.window_stroke = Stroke::new(1.0, DEEP);
        look.text_edit_bg_color = Some(FIELD);
        look.override_text_color = Some(TEXT);
        look.selection.bg_fill = RED;
        look.selection.stroke = Stroke::new(1.0, TEXT);
        for (widget, fill, edge) in [
            (&mut look.widgets.noninteractive, BACK, EDGE),
            (&mut look.widgets.inactive, FIELD, EDGE),
            (&mut look.widgets.hovered, BLOOD, RED),
            (&mut look.widgets.active, DEEP, RED),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = Stroke::new(1.0, edge);
            // The dot of the selected choice. Texts have their own color
            widget.fg_stroke = Stroke::new(2.0, RED);
            widget.corner_radius = CornerRadius::same(4);
            widget.expansion = 0.0;
        }
    });
}

/// A filled button that gets a little brighter under the mouse.
fn button(ui: &mut egui::Ui, text: &str, size: egui::Vec2, fill: Color32, on: bool) -> bool {
    let (place, answer) = ui.allocate_exact_size(size, if on { egui::Sense::click() } else { egui::Sense::hover() });
    answer.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, text));
    let fill = match (on, answer.is_pointer_button_down_on(), answer.hovered() || answer.has_focus()) {
        (false, ..) => fill.gamma_multiply(0.35),
        (_, true, _) => fill.gamma_multiply(0.8),
        (_, _, true) => fill.lerp_to_gamma(Color32::WHITE, 0.12),
        _ => fill,
    };
    ui.painter().rect_filled(place, CornerRadius::same(4), fill);
    let ink = if on { TEXT } else { TEXT.gamma_multiply(0.4) };
    ui.painter().text(place.center(), egui::Align2::CENTER_CENTER, text, FontId::proportional(18.0), ink);
    if on {
        answer.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    answer.clicked()
}

fn boxed(ui: &mut egui::Ui, fill: Color32, edge: Color32, text: &str) {
    egui::Frame::new().fill(fill).stroke(Stroke::new(1.0, edge)).corner_radius(4).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(text);
    });
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        BACK.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.listen();
        let ctx = ui.ctx().clone();
        let busy = self.job.is_some();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BACK).inner_margin(Margin { left: 48, right: 48, top: 38, bottom: 24 })).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                self.head(ui);
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(6.0);
                boxed(ui, DEEP, RED, &format!(
                    "GitHub ({}) is the only official place to get Jisr. Any other site claiming to be us is malicious.\n\
                     If you downloaded from any other source, uninstall everything immediately, run a malware scan and change your Discord password.",
                    work::REPO
                ));
                ui.add_space(8.0);
                ui.add_enabled_ui(!busy, |ui| self.choices(ui));
                ui.add_space(16.0);
                self.buttons(ui, &ctx, busy);
                ui.add_space(12.0);
                self.say(ui);
            });
        });
        if self.confirm {
            self.ask(&ctx);
        }
    }
}

impl App {
    fn head(&self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                let title = |text: &str, color| RichText::new(text).size(38.0).color(color);
                // Both words together, in the middle
                let wide = ui.painter().layout_no_wrap("Jisr Installer".into(), FontId::proportional(38.0), TEXT).size().x;
                ui.add_space((ui.available_width() - wide) / 2.0);
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(title("Jisr", RED));
                ui.label(title(" Installer", TEXT));
            });
        });
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.label(format!("Jisr will be installed to: {}", work::home().display()));
            let there = work::home().is_dir();
            if button(ui, "Open Directory", vec2(136.0, 27.0), RED, there) {
                let _ = std::process::Command::new("explorer").arg(work::home()).spawn();
            }
        });
        ui.label(format!("Your plugins and settings are kept in: {}", work::settings().display()));
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(format!("Installer Version: v{}", env!("CARGO_PKG_VERSION")));
        let old = matches!((&self.installed, &self.latest), (Some(have), Some(Ok(latest))) if have != latest);
        let have = self.installed.as_deref().unwrap_or("not installed");
        ui.label(format!("Local Jisr Version: {have}{}", if old { " - OUTDATED" } else { "" }));
        match &self.latest {
            None => ui.label("Latest Jisr Version: looking..."),
            Some(Ok(version)) => ui.label(format!("Latest Jisr Version: {version}")),
            Some(Err(problem)) => ui.label(format!("Latest Jisr Version: unknown, {problem}")),
        };
    }

    fn choices(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Please select the Discord Phoenix to use").heading());
        for (at, install) in self.installs.iter().enumerate() {
            ui.radio_value(&mut self.pick, Pick::Found(at), format!("{} - {}", install.kind.name(), install.path.display()));
        }
        if !self.installs.iter().any(|install| install.kind == work::Kind::Own) {
            ui.radio_value(&mut self.pick, Pick::Download, "Download Phoenix from Discord for me (about 340 MB)");
        }
        ui.radio_value(&mut self.pick, Pick::Custom, "Custom Install Location");
        ui.add_space(6.0);
        let field = egui::TextEdit::singleline(&mut self.custom).hint_text(RichText::new("The custom location").color(QUIET.gamma_multiply(0.7))).margin(Margin::symmetric(14, 12)).desired_width(f32::INFINITY);
        if ui.add(field).gained_focus() {
            self.pick = Pick::Custom;
        }
    }

    fn buttons(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, busy: bool) {
        let ready = !busy && matches!(self.latest, Some(Ok(_))) && (self.pick != Pick::Custom || !self.custom.trim().is_empty());
        let here = self.installed.is_some() || work::program().is_file();
        ui.horizontal(|ui| {
            let size = vec2((ui.available_width() - 3.0 * ui.spacing().item_spacing.x) / 4.0, 48.0);
            if button(ui, "Install", size, RED, ready && !here) {
                self.install(ctx);
            }
            if button(ui, "Reinstall / Repair", size, DEEP, ready && here) {
                self.install(ctx);
            }
            if button(ui, "Uninstall", size, BLOOD, !busy && here) {
                self.confirm = true;
            }
            if button(ui, "Open Jisr", size, RED, !busy && self.installed.is_some()) {
                self.status = match work::launch() {
                    Ok(()) => Status::Good("Jisr is starting. If Discord was already open, quit it from its tray icon first.".into()),
                    Err(err) => Status::Bad(format!("{err:#}")),
                };
            }
        });
    }

    fn say(&self, ui: &mut egui::Ui) {
        match &self.status {
            Status::Idle => {}
            Status::Busy(text, part) => {
                ui.add(egui::ProgressBar::new(*part).fill(RED).corner_radius(4).desired_height(8.0));
                ui.label(RichText::new(text).color(QUIET));
            }
            Status::Good(text) => boxed(ui, FIELD, EDGE, text),
            Status::Bad(text) => boxed(ui, BLOOD, RED, text),
        }
    }

    fn ask(&mut self, ctx: &egui::Context) {
        let answer = egui::Modal::new(egui::Id::unique("uninstall")).frame(egui::Frame::popup(&ctx.global_style()).inner_margin(22)).show(ctx, |ui| {
            ui.set_width(480.0);
            ui.label(RichText::new("Uninstall Jisr?").heading());
            ui.label("This removes Jisr, its shortcuts, and the Discord Phoenix it downloaded, if any. Your own Discord, your plugins and your settings stay.");
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let size = vec2(130.0, 38.0);
                (button(ui, "Uninstall", size, RED, true), button(ui, "Cancel", size, FIELD, true))
            })
            .inner
        });
        if answer.inner.0 {
            self.confirm = false;
            self.start(ctx, work::uninstall);
        } else if answer.inner.1 || answer.should_close() {
            self.confirm = false;
        }
    }
}
