//! Secondary windows: message boxes, theme details and screen saver.

use std::path::Path;
use std::time::Duration;

use eframe::egui::{
    self, Color32, ColorImage, CursorIcon, Key, Pos2, Rect, Sense, TextureHandle, TextureOptions,
    Ui, Vec2, ViewportBuilder, ViewportId, X11WindowType,
};
use xfce_plus::saver::{self, Player, Program};
use xfce_plus::sound::Playing;

use super::widgets::{
    Skin, button, fill, label, label_width, list_box, sunken_frame, tabs, take_default_action,
    window,
};
use super::{preview::Textures, rect_at};
use crate::demo::noise;
use crate::i18n::Strings;
use crate::parse::{self, base_name};
use crate::theme::{Pointer, Theme};

const LINE_HEIGHT: f32 = 13.0;
const BUTTON: Vec2 = Vec2::new(75.0, 23.0);

/// Shows an undecorated window centered on the main one.
fn dialog<R>(
    ctx: &egui::Context,
    title: &str,
    size: Vec2,
    mut contents: impl FnMut(&mut Ui) -> R,
) -> R {
    let id = ViewportId::from_hash_of("dialog");
    let mut builder = ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(size)
        .with_resizable(false)
        .with_decorations(false)
        .with_window_type(X11WindowType::Dialog);
    // Only place it once, so that it can be moved afterwards.
    let placed = egui::Id::unique("dialog placed");
    if !ctx
        .data(|data| data.get_temp::<bool>(placed))
        .unwrap_or(false)
    {
        let parent = ctx.input(|input| input.viewport().outer_rect);
        if let Some(parent) = parent {
            builder = builder.with_position((parent.center() - size / 2.0).round());
        }
        ctx.data_mut(|data| data.insert_temp(placed, true));
    }
    ctx.show_viewport_immediate(id, builder, |ui, _| contents(ui))
}

/// To call when a dialog is closed, so that the next one is centered again.
pub fn forget_position(ctx: &egui::Context) {
    ctx.data_mut(|data| data.remove::<bool>(egui::Id::unique("dialog placed")));
}

fn close_requested(ui: &Ui) -> bool {
    ui.input(|input| input.viewport().close_requested() || input.key_pressed(Key::Escape))
}

/// Message box. Returns the index of the pressed button; closing the window
/// answers with the last one.
pub fn message_box(
    ctx: &egui::Context,
    skin: Skin,
    title: &str,
    lines: &[String],
    buttons: &[&str],
) -> Option<usize> {
    let text_width = lines
        .iter()
        .map(|line| label_width(ctx, skin, line))
        .fold(0.0, f32::max);
    let gap = 6.0;
    let buttons_width = buttons.len() as f32 * (BUTTON.x + gap) - gap;
    let width = (text_width + 40.0).max(buttons_width + 40.0).max(180.0);
    let text_height = lines.len() as f32 * LINE_HEIGHT;
    let size = Vec2::new(
        width.round(),
        21.0 + 16.0 + text_height + 14.0 + BUTTON.y + 12.0,
    );

    dialog(ctx, title, size, |ui| {
        let rect = ui.max_rect();
        let enter = take_default_action(ui);
        let mut answer = window(ui, skin, title, None).then_some(buttons.len() - 1);
        for (index, line) in lines.iter().enumerate() {
            let y = 21.0 + 16.0 + 10.0 + index as f32 * LINE_HEIGHT;
            label(
                ui.painter(),
                skin,
                rect.min + Vec2::new(20.0, y),
                line,
                true,
            );
        }
        let mut x = ((size.x - buttons_width) / 2.0).floor();
        for (index, text) in buttons.iter().enumerate() {
            let y = size.y - 12.0 - BUTTON.y;
            let place = rect_at(rect.min, x, y, BUTTON.x, BUTTON.y);
            if button(ui, skin, place, text, true, index == 0) {
                answer = Some(index);
            }
            x += BUTTON.x + gap;
        }
        if close_requested(ui) {
            answer = Some(buttons.len() - 1);
        }
        if enter {
            answer = Some(0);
        }
        answer
    })
}

/// State of the "Pointers, Sounds, etc..." window.
#[derive(Default)]
pub struct Details {
    tab: usize,
    selected: usize,
    first: usize,
    playing: Option<Playing>,
    /// Why the last sound could not be played.
    pub error: Option<String>,
}

impl Details {
    /// Shows the window. Returns true when it is closed.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        skin: Skin,
        strings: &Strings,
        theme: &Theme,
        path: Option<&Path>,
        textures: &Textures,
        pointers: &[Vec<TextureHandle>],
    ) -> bool {
        if let Some(playing) = &mut self.playing {
            match playing.poll() {
                Ok(false) => ctx.request_repaint_after(Duration::from_millis(100)),
                Ok(true) => self.playing = None,
                Err(error) => {
                    self.playing = None;
                    self.error = Some(error);
                }
            }
        }
        let title = strings.details_title.replace("{name}", &theme.name);
        let size = Vec2::new(346.0, 372.0);
        dialog(ctx, &title, size, |ui| {
            let origin = ui.max_rect().min;
            let enter = take_default_action(ui);
            let mut close = window(ui, skin, &title, None) || close_requested(ui) || enter;

            let page = rect_at(origin, 10.0, 48.0, size.x - 20.0, 282.0);
            let names = [
                strings.tab_pointers.as_str(),
                &strings.tab_sounds,
                &strings.tab_visuals,
            ];
            if tabs(ui, skin, page, &names, &mut self.tab) {
                self.selected = 0;
                self.first = 0;
            }
            self.page(ui, skin, strings, theme, path, textures, pointers, page);

            let place = rect_at(
                origin,
                size.x - 10.0 - BUTTON.x,
                size.y - 11.0 - BUTTON.y,
                BUTTON.x,
                BUTTON.y,
            );
            close |= button(ui, skin, place, &strings.close, true, true);
            close
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn page(
        &mut self,
        ui: &Ui,
        skin: Skin,
        strings: &Strings,
        theme: &Theme,
        path: Option<&Path>,
        textures: &Textures,
        pointers: &[Vec<TextureHandle>],
        page: Rect,
    ) {
        let items: Vec<&str> = match self.tab {
            0 => strings.pointer_roles.iter().map(String::as_str).collect(),
            1 => strings.sound_events.iter().map(String::as_str).collect(),
            _ => std::iter::once(strings.visual_wallpaper.as_str())
                .chain(strings.icon_labels())
                .collect(),
        };
        let list = rect_at(page.min, 12.0, 14.0, page.width() - 24.0, 134.0);
        list_box(ui, skin, list, &items, &mut self.selected, &mut self.first);

        let index = self.selected;
        let sound_name = match self.tab {
            1 => theme.sounds[index].as_deref().map(base_name),
            _ => None,
        };
        let file = match self.tab {
            0 => theme.pointers[index].file.as_deref(),
            1 => sound_name.as_deref(),
            _ if index == 0 => Some(theme.wallpaper.file.as_str()),
            _ => Some(theme.icons[index - 1].file.as_str()),
        }
        .filter(|file| !file.is_empty());
        let line = format!(
            "{} {}",
            strings.file_label,
            file.unwrap_or(&strings.no_file)
        );
        let painter = ui.painter();
        label(
            painter,
            skin,
            page.min + Vec2::new(12.0, 168.0),
            &line,
            true,
        );

        if self.tab == 1 {
            let place = rect_at(page.min, 12.0, 180.0, BUTTON.x, BUTTON.y);
            let sound = path.zip(theme.sounds[index].as_deref());
            let pressed = button(ui, skin, place, &strings.play, sound.is_some(), false);
            if let Some((path, file)) = sound
                && pressed
            {
                // Stops the previous one first.
                self.playing = None;
                let sound = parse::file(path, file).map_err(|error| format!("{file}: {error}"));
                match sound.and_then(Playing::start) {
                    Ok(playing) => self.playing = Some(playing),
                    Err(error) => self.error = Some(error),
                }
            }
            return;
        }
        let frame = rect_at(page.min, 12.0, 178.0, 110.0, 92.0);
        sunken_frame(painter, frame, skin.colors);
        let inside = frame.shrink(2.0);
        let (texture, place) = match (self.tab, index) {
            (0, _) => (
                pointer_frame(ui, &theme.pointers[index], &pointers[index]),
                None,
            ),
            (_, 0) => (textures.wallpaper, Some(inside)),
            _ => (textures.icons[index - 1], None),
        };
        fill(painter, inside, skin.colors.window);
        let place = place.unwrap_or_else(|| {
            Rect::from_min_size(
                (inside.center() - Vec2::splat(16.0)).floor(),
                Vec2::splat(32.0),
            )
        });
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        painter.image(texture, place, uv, Color32::WHITE);
    }
}

/// Current frame of a pointer. Schedules the next one when it is animated.
fn pointer_frame(ui: &Ui, pointer: &Pointer, textures: &[TextureHandle]) -> egui::TextureId {
    if let [still] = textures {
        return still.id();
    }
    let total: Duration = pointer.frames.iter().map(|frame| frame.duration).sum();
    let time = ui.input(|input| input.time) % total.as_secs_f64();
    let mut end = 0.0;
    for (frame, texture) in pointer.frames.iter().zip(textures) {
        end += frame.duration.as_secs_f64();
        if time < end {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(end - time));
            return texture.id();
        }
    }
    textures[0].id()
}

/// A screen saver being played.
struct PlayedScene {
    player: Player,
    /// In pixels of the screen.
    size: [u32; 2],
    started: f64,
    texture: TextureHandle,
}

/// Full screen preview: the screen saver of the theme if it can be played, or a
/// star field.
pub struct ScreenSaver {
    started: f64,
    program: Option<Program>,
    playing: Option<PlayedScene>,
    has_sound: bool,
    sound: Option<Playing>,
}

impl ScreenSaver {
    pub fn new(ctx: &egui::Context, program: Option<Program>, has_sound: bool) -> Self {
        Self {
            started: ctx.input(|input| input.time),
            program,
            playing: None,
            has_sound,
            sound: None,
        }
    }

    /// Returns true when any input dismisses it.
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let elapsed = ctx.input(|input| input.time) - self.started;
        let builder = ViewportBuilder::default()
            .with_title("Screen Saver")
            .with_decorations(false)
            .with_fullscreen(true);
        ctx.show_viewport_immediate(
            ViewportId::from_hash_of("screen saver"),
            builder,
            |ui, _| {
                let rect = ui.max_rect();
                fill(ui.painter(), rect, Color32::BLACK);
                ui.ctx().set_cursor_icon(CursorIcon::None);
                ui.interact(rect, ui.scope_id().with("saver"), Sense::hover());
                if self.play(ui, rect, elapsed).is_none() {
                    star_field(ui, rect, elapsed);
                }
                // Ignore the end of the click that started it.
                elapsed > 0.5
                    && ui.input(|input| {
                        input.viewport().close_requested()
                            || input.pointer.any_pressed()
                            || input.pointer.delta().length() > 3.0
                            || input.events.iter().any(|event| {
                                matches!(event, egui::Event::Key { pressed: true, .. })
                            })
                    })
            },
        )
    }

    fn play(&mut self, ui: &Ui, rect: Rect, elapsed: f64) -> Option<()> {
        let program = self.program.as_ref()?;
        let pixels = ui.ctx().pixels_per_point();
        let size = [rect.width(), rect.height()].map(|side| (side * pixels).round() as u32);
        let scale = program.scale(size[1]);
        let [width, height] = size.map(|side| side.div_ceil(scale).max(1) as i32);
        // The window only gets its final size after a few frames.
        if self
            .playing
            .as_ref()
            .is_none_or(|playing| playing.size != size)
        {
            let seed = (elapsed * 1000.0) as u32;
            self.playing = Some(PlayedScene {
                player: program.start([width, height], seed).ok()?,
                size,
                started: elapsed,
                texture: ui.ctx().load_texture(
                    "screen saver",
                    ColorImage::filled([width as usize, height as usize], Color32::BLACK),
                    TextureOptions::NEAREST,
                ),
            });
        }
        let playing = self.playing.as_mut()?;
        let now = ((elapsed - playing.started) * 1000.0) as u32;
        let whole = saver::Rect::of_size([width, height]);
        let mut changes = playing.player.update(now);
        if now == 0 {
            changes = vec![whole];
        }
        if let Some(sound) = playing.player.take_sound()
            && self.has_sound
        {
            self.sound = None;
            self.sound = Playing::start(sound.to_vec()).ok();
        }
        for area in changes.iter().filter_map(|area| area.intersect(whole)) {
            let picture = playing.player.draw(area).into_iter().map(|pixel| {
                let [_, red, green, blue] = pixel.to_be_bytes();
                Color32::from_rgb(red, green, blue)
            });
            let size = [area.right - area.left, area.bottom - area.top];
            let image = ColorImage::new(size.map(|side| side as usize), picture.collect());
            let place = [area.left, area.top].map(|side| side as usize);
            playing
                .texture
                .set_partial(place, image, TextureOptions::NEAREST);
        }
        let shown = Vec2::new(width as f32, height as f32) * scale as f32 / pixels;
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        let place = Rect::from_min_size(rect.min, shown);
        ui.painter()
            .image(playing.texture.id(), place, uv, Color32::WHITE);
        let idle = Duration::from_millis(u64::from(playing.player.idle_time()));
        ui.ctx().request_repaint_after(idle);
        Some(())
    }
}

fn star_field(ui: &Ui, rect: Rect, elapsed: f64) {
    let painter = ui.painter();
    for star in 0..300 {
        let start = f64::from(noise(star, 3));
        let depth = 1.0 - (start + elapsed * 0.25).fract() as f32;
        let direction = Vec2::new(noise(star, 1) - 0.5, noise(star, 2) - 0.5);
        let pos = rect.center() + direction * rect.width() * 0.25 / depth.max(0.02);
        let size = if depth < 0.3 {
            3.0
        } else if depth < 0.6 {
            2.0
        } else {
            1.0
        };
        let gray = (255.0 * (1.0 - depth * 0.7)) as u8;
        let place = Rect::from_min_size(pos.floor(), Vec2::splat(size));
        fill(painter, place, Color32::from_gray(gray));
    }
    ui.ctx().request_repaint();
}
