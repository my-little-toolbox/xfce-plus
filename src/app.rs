//! Main window: a replica of the Windows 98 "Desktop Themes" control panel.

use std::error::Error;

use eframe::egui::{
    self, Color32, ColorImage, Key, Sense, SurrenderFocusOn, TextureHandle, TextureOptions, Ui,
    Vec2, ViewportCommand,
};

use crate::demo;
use crate::i18n::Strings;
use crate::library::{self, Entry, Loading};
use crate::theme::{Colors, Fonts, Theme};
use crate::ui::dialogs::{self, Details, ScreenSaver};
use crate::ui::preview::{self, Textures};
use crate::ui::rect_at;
use crate::ui::text::TextRenderer;
use crate::ui::widgets::{self, Skin};
use crate::xfce::{self, Applying, Cleaning, Parts};

// Positions below are measured on a screenshot of the original window, with a
// wider right column to make room for larger text.
pub const WINDOW_SIZE: Vec2 = Vec2::new(633.0, 451.0);
const SIDE_WIDTH: f32 = 192.0;
/// Tops of the category check boxes.
const CATEGORY_ROWS: [f32; CATEGORY_COUNT] =
    [187.0, 230.0, 251.0, 273.0, 294.0, 315.0, 337.0, 358.0];
/// Under the box of the screen saver.
const SAVER_SOUNDS_ROW: f32 = 208.0;
pub const CATEGORY_COUNT: usize = 8;

/// Index of the entry standing for the current XFCE settings.
const CURRENT_SETTINGS: usize = 0;
// Categories that can be applied. The others stay disabled.
const SCREEN_SAVER_CATEGORY: usize = 0;
const SOUNDS_CATEGORY: usize = 1;
const POINTERS_CATEGORY: usize = 2;
const WALLPAPER_CATEGORY: usize = 3;
const ICONS_CATEGORY: usize = 4;
const COLORS_CATEGORY: usize = 5;
const APPLICABLE: std::ops::RangeInclusive<usize> = SCREEN_SAVER_CATEGORY..=COLORS_CATEGORY;
/// Longest list of problems that fits in a message box.
const MAX_WARNINGS: usize = 12;

enum Dialog {
    Notice { lines: Vec<String>, then_quit: bool },
    Details(Details),
    ConfirmCleanup,
    ScreenSaver(Box<ScreenSaver>),
}

/// The previewed theme and GPU copies of its pictures.
struct Shown {
    index: usize,
    theme: Theme,
    fonts: Fonts,
    wallpaper: TextureHandle,
    icons: Vec<TextureHandle>,
    /// Frames of each pointer.
    pointers: Vec<Vec<TextureHandle>>,
}

impl Shown {
    fn new(ctx: &egui::Context, text: &TextRenderer, index: usize, theme: Theme) -> Self {
        let load = |image: &ColorImage| {
            ctx.load_texture("theme picture", image.clone(), TextureOptions::NEAREST)
        };
        Self {
            index,
            fonts: text.resolve(&theme.fonts, theme.font_directory.as_deref()),
            wallpaper: load(&theme.wallpaper.image),
            icons: theme.icons.iter().map(|icon| load(&icon.image)).collect(),
            pointers: theme
                .pointers
                .iter()
                .map(|pointer| {
                    pointer
                        .frames
                        .iter()
                        .map(|frame| load(&frame.image))
                        .collect()
                })
                .collect(),
            theme,
        }
    }

    fn textures(&self) -> Textures {
        Textures {
            wallpaper: self.wallpaper.id(),
            icons: self.icons.iter().map(TextureHandle::id).collect(),
        }
    }
}

pub struct App {
    strings: Strings,
    text: TextRenderer,
    icon: TextureHandle,
    /// The application follows the current settings, not the selected theme.
    colors: Colors,
    /// Installed themes, listed after the current settings.
    library: Vec<Entry>,
    /// Entry picked in the list. Differs from the shown one while loading.
    selected: usize,
    loading: Option<Loading>,
    applying: Option<Applying>,
    cleaning: Option<Cleaning>,
    /// Colors of the last applied theme, shown as the current settings.
    applied: Option<Colors>,
    shown: Shown,
    categories: [bool; CATEGORY_COUNT],
    /// Whether screen savers play their sounds.
    saver_sounds: bool,
    rotate_monthly: bool,
    dialog: Option<Dialog>,
}

fn current_settings(strings: &Strings, applied: Option<Colors>) -> Theme {
    let mut theme = demo::current(&strings.current_settings);
    if let Some(colors) = applied {
        theme.colors = colors;
    }
    theme
}

impl App {
    pub fn new(
        ctx: &egui::Context,
        strings: Strings,
        notice: Option<Vec<String>>,
    ) -> Result<Self, Box<dyn Error + Send + Sync>> {
        // The window has a fixed layout: zooming would only crop it.
        ctx.options_mut(|options| {
            options.zoom_with_keyboard = false;
            // As in Windows, clicking the background keeps the focus.
            options.input_options.surrender_focus_on = SurrenderFocusOn::Never;
        });
        let applied = xfce::applied_colors();
        let current = current_settings(&strings, applied);
        let library = library::directory()
            .map(|directory| library::scan(&directory))
            .unwrap_or_default();
        let text = TextRenderer::new()?;
        Ok(Self {
            icon: ctx.load_texture(
                "app icon",
                crate::art::app_icon().to_image(),
                TextureOptions::NEAREST,
            ),
            colors: current.colors,
            library,
            selected: CURRENT_SETTINGS,
            loading: None,
            applying: None,
            cleaning: None,
            applied,
            shown: Shown::new(ctx, &text, CURRENT_SETTINGS, current),
            text,
            strings,
            categories: std::array::from_fn(|index| APPLICABLE.contains(&index)),
            saver_sounds: xfce::has_saver_sounds(),
            rotate_monthly: false,
            dialog: notice.map(|lines| Dialog::Notice {
                lines,
                then_quit: false,
            }),
        })
    }

    fn select(&mut self, ctx: &egui::Context, index: usize) {
        self.selected = index;
        if index == CURRENT_SETTINGS {
            self.loading = None;
            let current = current_settings(&self.strings, self.applied);
            self.shown = Shown::new(ctx, &self.text, index, current);
        } else {
            self.loading = Some(Loading::start(ctx, &self.library[index - 1]));
        }
    }

    /// Shows the picked theme once it is loaded.
    fn finish_loading(&mut self, ctx: &egui::Context) {
        let Some(result) = self.loading.as_ref().and_then(Loading::poll) else {
            return;
        };
        self.loading = None;
        let name = &self.library[self.selected - 1].name;
        let problem = match &result {
            Err(error) => Some((&self.strings.load_failed, vec![error.clone()])),
            Ok(theme) if !theme.warnings.is_empty() => {
                Some((&self.strings.load_incomplete, theme.warnings.clone()))
            }
            Ok(_) => None,
        };
        if let Some((message, mut details)) = problem {
            if details.len() > MAX_WARNINGS {
                details.truncate(MAX_WARNINGS);
                details.push("...".to_owned());
            }
            details.insert(0, message.replace("{name}", name));
            self.dialog = Some(Dialog::Notice {
                lines: details,
                then_quit: false,
            });
        }
        match result {
            Ok(theme) => self.shown = Shown::new(ctx, &self.text, self.selected, theme),
            Err(_) => self.selected = self.shown.index,
        }
    }

    /// Applies the shown theme in the background, then may close the window.
    fn apply(&mut self, ctx: &egui::Context, then_quit: bool) {
        let parts = Parts {
            screen_saver: self.categories[SCREEN_SAVER_CATEGORY]
                && self.shown.theme.screen_saver.is_some(),
            saver_sounds: self.saver_sounds,
            sounds: self.categories[SOUNDS_CATEGORY],
            pointers: self.categories[POINTERS_CATEGORY],
            wallpaper: self.categories[WALLPAPER_CATEGORY],
            icons: self.categories[ICONS_CATEGORY],
            colors: self.categories[COLORS_CATEGORY],
        };
        let Parts {
            screen_saver,
            saver_sounds: _,
            sounds,
            pointers,
            wallpaper,
            icons,
            colors,
        } = parts;
        if !(screen_saver || sounds || pointers || wallpaper || icons || colors) {
            self.dialog = Some(Dialog::Notice {
                lines: self.strings.nothing_to_apply.clone(),
                then_quit: false,
            });
            return;
        }
        let entry = &self.library[self.shown.index - 1];
        let colors = self.shown.theme.colors;
        self.applying = Some(Applying::start(ctx, entry, colors, parts, then_quit));
    }

    fn finish_applying(&mut self, ctx: &egui::Context) {
        let Some(applying) = &self.applying else {
            return;
        };
        let Some(result) = applying.poll() else {
            return;
        };
        match result {
            Ok(()) => {
                if let Some(colors) = applying.colors {
                    self.colors = colors;
                    self.applied = Some(colors);
                }
                if applying.then_quit {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
            Err(error) => {
                // A part of the theme may have been applied.
                self.applied = xfce::applied_colors();
                self.colors = current_settings(&self.strings, self.applied).colors;
                self.dialog = Some(Dialog::Notice {
                    lines: vec![self.strings.apply_failed.clone(), error],
                    then_quit: false,
                });
            }
        }
        self.applying = None;
    }

    fn finish_cleaning(&mut self, ctx: &egui::Context) {
        let Some(result) = self.cleaning.as_ref().and_then(Cleaning::poll) else {
            return;
        };
        self.cleaning = None;
        // Even a partial cleanup may have changed the colors.
        self.applied = xfce::applied_colors();
        self.colors = current_settings(&self.strings, self.applied).colors;
        self.select(ctx, CURRENT_SETTINGS);
        let lines = match result {
            Ok(()) => self.strings.clean_up_done.clone(),
            Err(error) => vec![self.strings.clean_up_failed.clone(), error],
        };
        self.dialog = Some(Dialog::Notice {
            lines,
            then_quit: false,
        });
    }

    fn main_window(&mut self, ui: &mut Ui) {
        let origin = ui.max_rect().min;
        let at = |x: f32, y: f32| origin + Vec2::new(x, y);
        let place = |x, y, w, h| rect_at(origin, x, y, w, h);
        let skin = Skin {
            text: &self.text,
            colors: &self.colors,
        };
        let s = &self.strings;
        let is_theme = self.selected != CURRENT_SETTINGS;
        // The shown theme is the selected one, and nothing is in progress.
        let idle = self.applying.is_none() && self.cleaning.is_none();
        let ready = is_theme && self.loading.is_none() && idle;
        let mut apply = None;
        let notice = |lines: &[String], then_quit| {
            Some(Dialog::Notice {
                lines: lines.to_vec(),
                then_quit,
            })
        };
        let enter = widgets::take_default_action(ui);
        let mut dialog = None;
        let mut picked = None;
        let mut quit = widgets::window(ui, skin, &s.window_title, Some(self.icon.id()));

        // Theme selection. Buttons grow with their label, at the expense of
        // the list, to make room for translations.
        let fit = |text: &str| (widgets::label_width(ui.ctx(), skin, text) + 16.0).max(69.0);
        let label_end = 14.0 + widgets::label_width(ui.ctx(), skin, &s.theme_label);
        let combo_x = (label_end + 8.0).max(60.0);
        let (save_width, delete_width) = (fit(&s.save_as), fit(&s.delete));
        let delete_x = 414.0 - delete_width;
        let save_x = delete_x - 6.0 - save_width;
        widgets::label(ui.painter(), skin, at(14.0, 48.0), &s.theme_label, true);
        let mut names = vec![s.current_settings.as_str()];
        names.extend(self.library.iter().map(|entry| entry.name.as_str()));
        names.push(&s.other_theme);
        let combo = place(combo_x, 35.0, save_x - 7.0 - combo_x, 21.0);
        if let Some(index) =
            widgets::combo_box(ui, skin, combo, &s.theme_label, &names, self.selected)
        {
            if index <= self.library.len() {
                picked = Some(index);
            } else {
                dialog = notice(&s.open_unavailable, false);
            }
        }
        let save = place(save_x, 33.0, save_width, 23.0);
        if widgets::button(ui, skin, save, &s.save_as, !is_theme, false) {
            dialog = notice(&s.save_unavailable, false);
        }
        let delete = place(delete_x, 33.0, delete_width, 23.0);
        if widgets::button(ui, skin, delete, &s.delete, is_theme, false) {
            dialog = notice(&s.delete_unavailable, false);
        }

        // Preview.
        let theme = &self.shown.theme;
        let frame = place(14.0, 68.0, 396.0, 336.0);
        widgets::sunken_frame(ui.painter(), frame, skin.colors);
        preview::show(
            ui,
            &self.text,
            frame.shrink(2.0),
            theme,
            self.shown.fonts,
            &self.shown.textures(),
            s,
        );
        // Not in the original window.
        let clean_width = fit(&s.clean_up);
        let clean = place(14.0, 414.0, clean_width, 23.0);
        if widgets::button(ui, skin, clean, &s.clean_up, idle, false) {
            dialog = Some(Dialog::ConfirmCleanup);
        }
        if self.shown.index != CURRENT_SETTINGS {
            let caption = s.preview_of.replace("{name}", &theme.name);
            // Between this button and OK.
            let middle = (14.0 + clean_width + 381.0) / 2.0;
            let caption_width = widgets::label_width(ui.ctx(), skin, &caption);
            let caption_pos = at((middle - caption_width / 2.0).floor(), 428.0);
            widgets::label(ui.painter(), skin, caption_pos, &caption, true);
        }

        // Previews.
        widgets::group_box(
            ui.painter(),
            skin,
            place(426.0, 36.0, SIDE_WIDTH, 79.0),
            &s.previews_group,
        );
        let screen_saver = place(434.0, 51.0, SIDE_WIDTH - 16.0, 23.0);
        if widgets::button(ui, skin, screen_saver, &s.screen_saver_button, true, false) {
            dialog = Some(Dialog::ScreenSaver(Box::new(ScreenSaver::new(
                ui.ctx(),
                theme.screen_saver.clone(),
                self.saver_sounds,
            ))));
        }
        let details = place(434.0, 81.0, SIDE_WIDTH - 16.0, 23.0);
        if widgets::button(ui, skin, details, &s.pointers_sounds_button, true, false) {
            dialog = Some(Dialog::Details(Details::default()));
        }

        // Settings.
        widgets::group_box(
            ui.painter(),
            skin,
            place(426.0, 127.0, SIDE_WIDTH, 253.0),
            &s.settings_group,
        );
        for (index, line) in s.settings_help.iter().enumerate() {
            let pos = at(438.0, 148.0 + index as f32 * 15.0);
            widgets::label(ui.painter(), skin, pos, line, true);
        }
        for (((index, y), text), checked) in CATEGORY_ROWS
            .into_iter()
            .enumerate()
            .zip(&s.categories)
            .zip(&mut self.categories)
        {
            // Most screen savers are Windows programs that cannot be played.
            let missing = index == SCREEN_SAVER_CATEGORY && theme.screen_saver.is_none();
            let enabled = is_theme && APPLICABLE.contains(&index) && !missing;
            widgets::checkbox(
                ui,
                skin,
                at(438.0, y),
                SIDE_WIDTH - 20.0,
                text,
                checked,
                enabled,
            );
        }
        widgets::checkbox(
            ui,
            skin,
            at(454.0, SAVER_SOUNDS_ROW),
            SIDE_WIDTH - 36.0,
            &s.screen_saver_sounds,
            &mut self.saver_sounds,
            is_theme && theme.screen_saver.is_some() && self.categories[SCREEN_SAVER_CATEGORY],
        );
        widgets::checkbox(
            ui,
            skin,
            at(438.0, 389.0),
            SIDE_WIDTH - 20.0,
            &s.rotate_monthly,
            &mut self.rotate_monthly,
            true,
        );

        // Actions.
        let button = |x, text: &str, enabled, default| {
            widgets::button(
                ui,
                skin,
                place(x, 414.0, 75.0, 23.0),
                text,
                enabled,
                default,
            )
        };
        if button(381.0, &s.ok, true, true) || enter {
            if ready {
                apply = Some(true);
            } else if !is_theme {
                quit = true;
            }
        }
        let escape = ui.input(|input| input.key_pressed(Key::Escape));
        quit |= button(462.0, &s.cancel, true, false) || escape;
        if button(543.0, &s.apply, is_theme, false) && ready {
            apply = Some(false);
        }

        if let Some(index) = picked {
            self.select(ui.ctx(), index);
        }
        if quit {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        } else if dialog.is_some() {
            self.dialog = dialog;
        } else if let Some(then_quit) = apply {
            self.apply(ui.ctx(), then_quit);
        }
    }

    fn show_dialog(&mut self, ctx: &egui::Context) {
        let skin = Skin {
            text: &self.text,
            colors: &self.colors,
        };
        let s = &self.strings;

        let closed = match &mut self.dialog {
            None => return,
            Some(Dialog::Notice { lines, then_quit }) => {
                let closed =
                    dialogs::message_box(ctx, skin, &s.window_title, lines, &[&s.ok]).is_some();
                if closed && *then_quit {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                closed
            }
            Some(Dialog::ConfirmCleanup) => {
                let buttons = [s.ok.as_str(), &s.cancel];
                let answer = dialogs::message_box(
                    ctx,
                    skin,
                    &s.window_title,
                    &s.clean_up_question,
                    &buttons,
                );
                if answer == Some(0) {
                    self.cleaning = Some(Cleaning::start(ctx));
                }
                answer.is_some()
            }
            Some(Dialog::Details(details)) => {
                let entry = self.shown.index.checked_sub(1);
                let closed = details.show(
                    ctx,
                    skin,
                    s,
                    &self.shown.theme,
                    entry.map(|index| self.library[index].path.as_path()),
                    &self.shown.textures(),
                    &self.shown.pointers,
                );
                if let Some(error) = details.error.take() {
                    self.dialog = Some(Dialog::Notice {
                        lines: vec![s.play_failed.clone(), error],
                        then_quit: false,
                    });
                    dialogs::forget_position(ctx);
                    ctx.request_repaint();
                    return;
                }
                closed
            }
            Some(Dialog::ScreenSaver(saver)) => saver.show(ctx),
        };
        if closed {
            self.dialog = None;
            dialogs::forget_position(ctx);
            ctx.request_repaint();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.finish_loading(&ctx);
        self.finish_applying(&ctx);
        self.finish_cleaning(&ctx);
        let modal = self.dialog.is_some() || self.applying.is_some() || self.cleaning.is_some();
        self.main_window(ui);
        if modal {
            // Swallow clicks on the main window while a dialog is open.
            let shield = ui.max_rect();
            ui.interact(shield, ui.scope_id().with("modal"), Sense::click_and_drag());
        }
        self.show_dialog(&ctx);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::BLACK.to_normalized_gamma_f32()
    }
}
