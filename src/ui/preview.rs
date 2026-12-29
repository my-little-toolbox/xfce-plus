//! Picture of a desktop using the selected theme. It never touches the system.

use eframe::egui::{Color32, Painter, Pos2, Rect, TextureId, Ui, Vec2};

use super::rect_at;
use super::text::{TextRenderer, centered_baseline};
use super::widgets::{
    CaptionGlyph, Skin, button_frame, caption_button, centered_text, fill, gradient,
    scroll_bar_picture, sunken_frame, window_frame,
};
use crate::art::contrast;
use crate::i18n::Strings;
use crate::theme::{Fonts, Theme};

/// Size of the pictured desktop.
pub const SIZE: (usize, usize) = (392, 332);

pub struct Textures {
    pub wallpaper: TextureId,
    pub icons: Vec<TextureId>,
}

const UV: Rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

struct Scene<'a> {
    painter: Painter,
    skin: Skin<'a>,
    theme: &'a Theme,
    fonts: Fonts,
}

pub fn show(
    ui: &Ui,
    text: &TextRenderer,
    rect: Rect,
    theme: &Theme,
    fonts: Fonts,
    textures: &Textures,
    strings: &Strings,
) {
    let scene = Scene {
        painter: ui.painter().with_clip_rect(rect),
        skin: Skin {
            text,
            colors: &theme.colors,
        },
        theme,
        fonts,
    };
    fill(&scene.painter, rect, theme.colors.background);
    scene
        .painter
        .image(textures.wallpaper, rect, UV, Color32::WHITE);
    scene.icons(rect.min, textures, strings);
    scene.windows(rect.min, strings);
}

impl Scene<'_> {
    fn icons(&self, origin: Pos2, textures: &Textures, strings: &Strings) {
        let font = self.fonts.icon;
        let background = self.theme.colors.background;
        let color = contrast(background);
        let mut y = 31.0;
        for (icon, label) in textures.icons.iter().zip(strings.icon_labels()) {
            let picture = rect_at(origin, 50.0, y, 32.0, 32.0);
            self.painter.image(*icon, picture, UV, Color32::WHITE);
            let width = self.skin.text.width(self.painter.ctx(), font, label) + 6.0;
            let x = (66.0 - width / 2.0).floor().max(1.0);
            let label_rect = rect_at(origin, x, y + 36.0, width, 13.0);
            fill(&self.painter, label_rect, background);
            centered_text(&self.painter, self.skin, label_rect, font, color, label);
            y += 57.0;
        }
    }

    /// Draws a title bar with its buttons, inside the frame of `window`.
    fn caption(&self, window: Rect, title: &str, active: bool, glyphs: &[CaptionGlyph]) {
        let c = &self.theme.colors;
        let m = &self.theme.metrics;
        let bar = rect_at(window.min, 3.0, 3.0, window.width() - 6.0, m.caption_height);
        let (left, right, color) = if active {
            (c.active_title, c.gradient_active_title, c.title_text)
        } else {
            (
                c.inactive_title,
                c.gradient_inactive_title,
                c.inactive_title_text,
            )
        };
        gradient(&self.painter, bar, left, right);
        let font = self.fonts.caption;
        let pos = Pos2::new(bar.left() + 2.0, centered_baseline(bar, font));
        self.skin.text.draw(&self.painter, pos, font, color, title);

        let width = m.caption_button_width;
        let mut x = bar.right() - 2.0 - width;
        for glyph in glyphs {
            let min = Pos2::new(x, bar.top() + 2.0);
            let rect = Rect::from_min_size(min, Vec2::new(width, m.caption_height - 4.0));
            caption_button(&self.painter, rect, c, *glyph, false, true);
            x -= width;
            if matches!(glyph, CaptionGlyph::Close) {
                x -= 2.0;
            }
        }
    }

    fn windows(&self, origin: Pos2, strings: &Strings) {
        let c = &self.theme.colors;
        let m = &self.theme.metrics;
        let p = &self.painter;
        let all = [
            CaptionGlyph::Close,
            CaptionGlyph::Maximize,
            CaptionGlyph::Minimize,
        ];

        let inactive = rect_at(origin, 161.0, 157.0, 205.0, 147.0);
        window_frame(p, inactive, c);
        self.caption(inactive, &strings.inactive_window, false, &all);

        let top = 157.0 + m.caption_height + 5.0;
        let active = rect_at(origin, 165.0, top, 225.0, 310.0 - top);
        window_frame(p, active, c);
        self.caption(active, &strings.active_window, true, &all);
        let menu_bottom = self.menu(active, strings);

        let client = Rect::from_min_max(
            Pos2::new(active.left() + 4.0, menu_bottom + 1.0),
            active.max - Vec2::splat(4.0),
        );
        sunken_frame(p, client, c);
        let inside = client.shrink(2.0);
        fill(p, inside, c.window);
        let bar = Rect::from_min_max(
            Pos2::new(inside.right() - m.scroll_width, inside.top()),
            inside.max,
        );
        scroll_bar_picture(p, bar, c);
        // Bold, like the original sample, whatever the theme fonts are.
        let bold = crate::theme::Font::new(crate::theme::Face::SansBold, 13, 13);
        let text_pos = inside.min + Vec2::new(2.0, 15.0);
        self.skin
            .text
            .draw(p, text_pos, bold, c.window_text, &strings.window_text);

        let size = Vec2::new(164.0, m.caption_height + 52.0);
        // Keep the whole box visible under tall title bars.
        let lowest = origin.y + SIZE.1 as f32 - size.y;
        let top = (inside.top() + 25.0).min(lowest);
        let message = Rect::from_min_size(Pos2::new(active.left() + 8.0, top), size);
        window_frame(p, message, c);
        self.caption(message, &strings.message_box, true, &[CaptionGlyph::Close]);
        self.skin.text.draw(
            p,
            message.min + Vec2::new(6.0, m.caption_height + 17.0),
            self.fonts.message,
            c.button_text,
            &strings.message_text,
        );
        let button = rect_at(message.min, 49.0, m.caption_height + 25.0, 66.0, 22.0);
        button_frame(p, button, c, false);
        centered_text(p, self.skin, button, bold, c.button_text, &strings.ok);
    }

    /// Draws the menu bar of `window` and returns its bottom.
    fn menu(&self, window: Rect, strings: &Strings) -> f32 {
        let c = &self.theme.colors;
        let m = &self.theme.metrics;
        let font = self.fonts.menu;
        let text = self.skin.text;
        let bar = rect_at(
            window.min,
            3.0,
            m.caption_height + 4.0,
            window.width() - 6.0,
            m.menu_height + 1.0,
        );
        fill(&self.painter, bar, c.menu);
        let mut x = bar.left() + 5.0;
        let baseline = centered_baseline(bar, font);
        let width = |label: &str| text.width(self.painter.ctx(), font, label);

        let pos = Pos2::new(x, baseline);
        text.draw(&self.painter, pos, font, c.menu_text, &strings.menu_normal);
        x += width(&strings.menu_normal) + 11.0;

        let label = &strings.menu_disabled;
        let pos = Pos2::new(x, baseline);
        let shadow = pos + Vec2::splat(1.0);
        text.draw(&self.painter, shadow, font, c.button_hilight, label);
        text.draw(&self.painter, pos, font, c.gray_text, label);
        x += width(label) + 6.0;

        let label = &strings.menu_selected;
        let rect = Rect::from_min_size(
            Pos2::new(x, bar.top() + 1.0),
            Vec2::new(width(label) + 10.0, m.menu_height),
        );
        fill(&self.painter, rect, c.hilight);
        let pos = Pos2::new(x + 5.0, baseline);
        text.draw(&self.painter, pos, font, c.hilight_text, label);
        bar.bottom()
    }
}
