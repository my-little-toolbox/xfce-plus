//! Controls and window frame, drawn pixel by pixel.

use eframe::egui::{
    self, Align2, Color32, EventFilter, Id, Key, Mesh, Modifiers, Painter, Pos2, Rect, Response,
    Role, Sense, Shape, Ui, Vec2, ViewportCommand, WidgetInfo,
};

use super::rect_at;
use super::text::{TextRenderer, centered_baseline};
use crate::theme::{CAPTION_FONT, Colors, Font, UI_FONT};

pub const LIST_ROW_HEIGHT: f32 = 13.0;
pub const SCROLL_WIDTH: f32 = 16.0;
const TITLE_HEIGHT: f32 = 18.0;

/// What every control needs to draw itself.
#[derive(Clone, Copy)]
pub struct Skin<'a> {
    pub text: &'a TextRenderer,
    pub colors: &'a Colors,
}

/// Splits "&Save" into "Save" and the mnemonic position.
fn parse_mnemonic(label: &str) -> (String, Option<usize>) {
    match label.find('&') {
        Some(at) => (
            format!("{}{}", &label[..at], &label[at + 1..]),
            Some(at).filter(|at| at + 1 < label.len()),
        ),
        None => (label.to_owned(), None),
    }
}

/// True when Alt and the mnemonic letter of `label` were just pressed.
fn mnemonic_pressed(ui: &Ui, label: &str) -> bool {
    let (text, Some(at)) = parse_mnemonic(label) else {
        return false;
    };
    let letter = text[at..].chars().next().map(|c| c.to_ascii_uppercase());
    let key = letter.and_then(|c| Key::from_name(&c.to_string()));
    ui.is_enabled()
        && key.is_some_and(|key| ui.input_mut(|input| input.consume_key(Modifiers::ALT, key)))
}

// --- Edges ---------------------------------------------------------------

pub fn fill(painter: &Painter, rect: Rect, color: Color32) {
    painter.rect_filled(rect, 0.0, color);
}

/// One pixel frame: `light` on the top and left, `dark` on the bottom and right.
pub fn edge(painter: &Painter, rect: Rect, light: Color32, dark: Color32) {
    let (w, h) = (rect.width(), rect.height());
    fill(painter, rect_at(rect.min, 0.0, 0.0, w - 1.0, 1.0), light);
    fill(painter, rect_at(rect.min, 0.0, 0.0, 1.0, h - 1.0), light);
    fill(painter, rect_at(rect.min, 0.0, h - 1.0, w, 1.0), dark);
    fill(painter, rect_at(rect.min, w - 1.0, 0.0, 1.0, h), dark);
}

/// Raised window frame, including its background.
pub fn window_frame(painter: &Painter, rect: Rect, c: &Colors) {
    fill(painter, rect, c.button_face);
    edge(painter, rect, c.button_light, c.button_dk_shadow);
    edge(painter, rect.shrink(1.0), c.button_hilight, c.button_shadow);
}

/// Raised button, or its pressed state.
pub fn button_frame(painter: &Painter, rect: Rect, c: &Colors, pressed: bool) {
    fill(painter, rect, c.button_face);
    if pressed {
        edge(painter, rect, c.button_dk_shadow, c.button_hilight);
        edge(painter, rect.shrink(1.0), c.button_shadow, c.button_light);
    } else {
        edge(painter, rect, c.button_hilight, c.button_dk_shadow);
        edge(painter, rect.shrink(1.0), c.button_light, c.button_shadow);
    }
}

/// Two pixel sunken frame around a field. The inside is left untouched.
pub fn sunken_frame(painter: &Painter, rect: Rect, c: &Colors) {
    edge(painter, rect, c.button_shadow, c.button_hilight);
    edge(
        painter,
        rect.shrink(1.0),
        c.button_dk_shadow,
        c.button_light,
    );
}

fn focus_rect(painter: &Painter, rect: Rect, color: Color32) {
    let (w, h) = (rect.width() as i32, rect.height() as i32);
    let mut mesh = Mesh::default();
    for y in 0..h {
        for x in 0..w {
            let on_border = x == 0 || y == 0 || x == w - 1 || y == h - 1;
            if on_border && (x + y) % 2 == 0 {
                mesh.add_colored_rect(rect_at(rect.min, x as f32, y as f32, 1.0, 1.0), color);
            }
        }
    }
    painter.add(Shape::mesh(mesh));
}

pub fn gradient(painter: &Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(Shape::mesh(mesh));
}

// --- Text ----------------------------------------------------------------

/// Draws a label and underlines its mnemonic. `pos` is on the baseline.
pub fn label(painter: &Painter, skin: Skin, pos: Pos2, text: &str, enabled: bool) {
    let (text, mnemonic) = parse_mnemonic(text);
    let ctx = painter.ctx();
    let draw = |pos: Pos2, color: Color32| {
        skin.text.draw(painter, pos, UI_FONT, color, &text);
        if let Some(at) = mnemonic {
            let letter = text[at..].chars().next().unwrap_or(' ').to_string();
            let x = skin.text.width(ctx, UI_FONT, &text[..at]);
            let width = skin.text.width(ctx, UI_FONT, &letter);
            fill(painter, rect_at(pos, x, 1.0, width, 1.0), color);
        }
    };
    if enabled {
        draw(pos, skin.colors.button_text);
    } else {
        draw(pos + Vec2::splat(1.0), skin.colors.button_hilight);
        draw(pos, skin.colors.button_shadow);
    }
}

pub fn label_width(ctx: &egui::Context, skin: Skin, text: &str) -> f32 {
    skin.text.width(ctx, UI_FONT, &parse_mnemonic(text).0)
}

pub fn centered_label(painter: &Painter, skin: Skin, rect: Rect, text: &str, enabled: bool) {
    let width = label_width(painter.ctx(), skin, text);
    let x = rect.left() + ((rect.width() - width) / 2.0).floor();
    let pos = Pos2::new(x, centered_baseline(rect, UI_FONT));
    label(painter, skin, pos, text, enabled);
}

/// Draws `text` centered in `rect` with an arbitrary font.
pub fn centered_text(
    painter: &Painter,
    skin: Skin,
    rect: Rect,
    font: Font,
    color: Color32,
    text: &str,
) {
    let width = skin.text.width(painter.ctx(), font, text);
    let x = rect.left() + ((rect.width() - width) / 2.0).floor();
    let pos = Pos2::new(x, centered_baseline(rect, font));
    skin.text.draw(painter, pos, font, color, text);
}

/// Etched frame with a title.
pub fn group_box(painter: &Painter, skin: Skin, rect: Rect, title: &str) {
    let c = skin.colors;
    let outer = Rect::from_min_max(rect.min, rect.max - Vec2::splat(1.0));
    edge(
        painter,
        outer.translate(Vec2::splat(1.0)),
        c.button_hilight,
        c.button_hilight,
    );
    edge(painter, outer, c.button_shadow, c.button_shadow);
    let width = label_width(painter.ctx(), skin, title);
    fill(
        painter,
        rect_at(rect.min, 7.0, 0.0, width + 4.0, 2.0),
        c.button_face,
    );
    label(painter, skin, rect.min + Vec2::new(9.0, 5.0), title, true);
}

// --- Glyphs --------------------------------------------------------------

fn bitmap(painter: &Painter, min: Pos2, rows: &[&str], color: Color32) {
    let mut mesh = Mesh::default();
    for (y, row) in rows.iter().enumerate() {
        for (x, dot) in row.bytes().enumerate() {
            if dot == b'#' {
                mesh.add_colored_rect(rect_at(min, x as f32, y as f32, 1.0, 1.0), color);
            }
        }
    }
    painter.add(Shape::mesh(mesh));
}

const CHECK: [&str; 7] = [
    "......#", ".....##", "#...###", "##.###.", "#####..", ".###...", "..#....",
];
const ARROW_DOWN: [&str; 4] = ["#######", ".#####.", "..###..", "...#..."];
const ARROW_UP: [&str; 4] = ["...#...", "..###..", ".#####.", "#######"];

fn glyph_centered(painter: &Painter, rect: Rect, rows: &[&str], color: Color32) {
    let size = Vec2::new(rows[0].len() as f32, rows.len() as f32);
    let offset = ((rect.size() - size) / 2.0).floor();
    bitmap(painter, rect.min + offset, rows, color);
}

#[derive(Clone, Copy)]
pub enum CaptionGlyph {
    Minimize,
    Maximize,
    Close,
}

pub fn caption_button(
    painter: &Painter,
    rect: Rect,
    c: &Colors,
    glyph: CaptionGlyph,
    pressed: bool,
    enabled: bool,
) {
    button_frame(painter, rect, c, pressed);
    let (w, h) = (rect.width(), rect.height());
    let shift = if pressed { 1.0 } else { 0.0 };
    let draw = |shift: f32, color: Color32| {
        let min = rect.min + Vec2::splat(shift);
        match glyph {
            CaptionGlyph::Minimize => {
                let x = ((w - 8.0) / 2.0).floor();
                fill(painter, rect_at(min, x, h - 5.0, 6.0, 2.0), color);
            }
            CaptionGlyph::Maximize => {
                let (x, y) = (((w - 9.0) / 2.0).floor(), ((h - 9.0) / 2.0).floor());
                let frame = rect_at(min, x, y, 9.0, 9.0);
                edge(painter, frame, color, color);
                fill(painter, rect_at(min, x, y, 9.0, 2.0), color);
            }
            CaptionGlyph::Close => {
                let (x, y) = (((w - 8.0) / 2.0).floor(), ((h - 7.0) / 2.0).floor());
                for row in 0..7 {
                    let row = row as f32;
                    fill(painter, rect_at(min, x + row, y + row, 2.0, 1.0), color);
                    fill(
                        painter,
                        rect_at(min, x + 6.0 - row, y + row, 2.0, 1.0),
                        color,
                    );
                }
            }
        }
    };
    if enabled {
        draw(shift, c.button_text);
    } else {
        draw(1.0, c.button_hilight);
        draw(0.0, c.button_shadow);
    }
}

// --- Window frame --------------------------------------------------------

/// Frame and title bar of an undecorated window. Returns true on close.
///
/// `icon` also tells a main window, with its minimize and (disabled) maximize
/// buttons, from a dialog.
pub fn window(ui: &Ui, skin: Skin, title: &str, icon: Option<egui::TextureId>) -> bool {
    let painter = ui.painter();
    let c = skin.colors;
    let rect = ui.max_rect();
    window_frame(painter, rect, c);

    let bar = rect_at(rect.min, 3.0, 3.0, rect.width() - 6.0, TITLE_HEIGHT);
    let focused = ui.input(|input| input.viewport().focused.unwrap_or(true));
    let (left, right, color) = if focused {
        (c.active_title, c.gradient_active_title, c.title_text)
    } else {
        (
            c.inactive_title,
            c.gradient_inactive_title,
            c.inactive_title_text,
        )
    };
    gradient(painter, bar, left, right);
    let mut text_x = 3.0;
    if let Some(icon) = icon {
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        painter.image(
            icon,
            rect_at(bar.min, 2.0, 1.0, 16.0, 16.0),
            uv,
            Color32::WHITE,
        );
        text_x = 22.0;
    }
    let text_pos = Pos2::new(bar.left() + text_x, centered_baseline(bar, CAPTION_FONT));
    skin.text
        .draw(painter, text_pos, CAPTION_FONT, color, title);

    let drag = ui.interact(bar, ui.scope_id().with("title bar"), Sense::drag());
    if drag.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }

    let button = |right: f32, glyph: CaptionGlyph, enabled: bool, name: &str| {
        let rect = rect_at(bar.right_top(), right - 16.0, 2.0, 16.0, 14.0);
        let sense = if enabled {
            Sense::CLICK
        } else {
            Sense::hover()
        };
        let response = ui.interact(rect, ui.scope_id().with(("title button", name)), sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
        let pressed = response.is_pointer_button_down_on() && response.hovered();
        caption_button(painter, rect, c, glyph, pressed, enabled);
        response.clicked()
    };
    if icon.is_some() {
        button(-20.0, CaptionGlyph::Maximize, false, "Maximize");
        if button(-36.0, CaptionGlyph::Minimize, true, "Minimize") {
            ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
        }
    }
    button(-2.0, CaptionGlyph::Close, true, "Close")
}

// --- Controls ------------------------------------------------------------

fn control(ui: &Ui, rect: Rect, id: Id, enabled: bool) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    ui.interact(rect, id, sense)
}

fn enter_in_use_id(ui: &Ui) -> Id {
    Id::unique(("enter in use", ui.ctx().viewport_id()))
}

/// Tells `take_default_action` that a control will handle Enter itself.
fn reserve_enter(ui: &Ui) {
    let id = enter_in_use_id(ui);
    ui.data_mut(|data| data.insert_temp(id, true));
}

/// True when Enter should trigger the default button of the window. To call
/// before showing the controls: only buttons and open lists react to Enter.
pub fn take_default_action(ui: &Ui) -> bool {
    let id = enter_in_use_id(ui);
    let in_use = ui.data_mut(|data| data.remove_temp::<bool>(id)).is_some();
    !in_use && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter))
}

/// Push button. `default` marks the one triggered by Enter.
pub fn button(ui: &Ui, skin: Skin, rect: Rect, text: &str, enabled: bool, default: bool) -> bool {
    let response = control(ui, rect, ui.scope_id().with(text), enabled);
    let name = parse_mnemonic(text).0;
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &name));

    let painter = ui.painter();
    let pressed = response.is_pointer_button_down_on() && response.hovered();
    let mut face = rect;
    if default || response.has_focus() {
        fill(painter, rect, skin.colors.button_dk_shadow);
        face = rect.shrink(1.0);
    }
    if pressed {
        fill(painter, face, skin.colors.button_face);
        edge(
            painter,
            face,
            skin.colors.button_shadow,
            skin.colors.button_shadow,
        );
    } else {
        button_frame(painter, face, skin.colors, false);
    }
    let shift = if pressed {
        Vec2::splat(1.0)
    } else {
        Vec2::ZERO
    };
    centered_label(painter, skin, rect.translate(shift), text, enabled);
    if response.has_focus() {
        reserve_enter(ui);
        focus_rect(painter, rect.shrink(4.0), skin.colors.button_text);
    }
    response.clicked() || (enabled && mnemonic_pressed(ui, text))
}

/// Check box at `min`, clickable up to `width` including its label.
pub fn checkbox(
    ui: &Ui,
    skin: Skin,
    min: Pos2,
    width: f32,
    text: &str,
    checked: &mut bool,
    enabled: bool,
) {
    let c = skin.colors;
    let painter = ui.painter();
    let response = control(
        ui,
        rect_at(min, 0.0, -2.0, width, 17.0),
        ui.scope_id().with(text),
        enabled,
    );
    if response.clicked() || (enabled && mnemonic_pressed(ui, text)) {
        *checked = !*checked;
    }
    let name = parse_mnemonic(text).0;
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, *checked, &name));

    let square = rect_at(min, 0.0, 0.0, 13.0, 13.0);
    let pressed = response.is_pointer_button_down_on() && response.hovered();
    let inside = if enabled && !pressed {
        c.window
    } else {
        c.button_face
    };
    fill(painter, square, inside);
    sunken_frame(painter, square, c);
    if *checked {
        let color = if enabled {
            c.window_text
        } else {
            c.button_shadow
        };
        // The tick is three pixels thick.
        for offset in 0..2 {
            bitmap(
                painter,
                min + Vec2::new(3.0, 2.0 + offset as f32),
                &CHECK,
                color,
            );
        }
    }
    let text_pos = min + Vec2::new(18.0, 11.0);
    label(painter, skin, text_pos, text, enabled);
    if response.has_focus() {
        let width = label_width(ui.ctx(), skin, text);
        let rect = rect_at(min, 16.0, -1.0, width + 4.0, 15.0);
        focus_rect(painter, rect, c.button_text);
    }
}

/// Vertical scroll bar over `total` rows of which `visible` fit.
pub fn scroll_bar(
    ui: &Ui,
    skin: Skin,
    rect: Rect,
    id: Id,
    first: &mut usize,
    visible: usize,
    total: usize,
) {
    let c = skin.colors;
    let painter = ui.painter();
    let max = total.saturating_sub(visible);
    let up = rect_at(rect.min, 0.0, 0.0, SCROLL_WIDTH, SCROLL_WIDTH);
    let down = rect_at(
        rect.left_bottom(),
        0.0,
        -SCROLL_WIDTH,
        SCROLL_WIDTH,
        SCROLL_WIDTH,
    );
    let track = Rect::from_min_max(up.left_bottom(), down.right_top());

    let up_response = ui.interact(up, id.with("up"), Sense::CLICK);
    let down_response = ui.interact(down, id.with("down"), Sense::CLICK);
    let track_response = ui.interact(track, id.with("track"), Sense::DRAG);
    if up_response.clicked() {
        *first = first.saturating_sub(1);
    }
    if down_response.clicked() {
        *first += 1;
    }
    let thumb_height = (track.height() * visible as f32 / total.max(1) as f32)
        .round()
        .clamp(8.0, track.height());
    let travel = track.height() - thumb_height;
    if let Some(pos) = track_response.interact_pointer_pos()
        && travel > 0.0
    {
        let fraction = (pos.y - track.top() - thumb_height / 2.0) / travel;
        *first = (fraction.clamp(0.0, 1.0) * max as f32).round() as usize;
    }
    *first = (*first).min(max);

    fill(painter, rect, c.button_light);
    for (rect, response, glyph) in [
        (up, up_response, &ARROW_UP),
        (down, down_response, &ARROW_DOWN),
    ] {
        button_frame(painter, rect, c, response.is_pointer_button_down_on());
        let color = if max > 0 {
            c.button_text
        } else {
            c.button_shadow
        };
        glyph_centered(painter, rect, glyph, color);
    }
    if max > 0 {
        let y = (travel * *first as f32 / max as f32).round();
        let thumb = rect_at(track.min, 0.0, y, SCROLL_WIDTH, thumb_height);
        button_frame(painter, thumb, c, false);
    }
}

/// Decorative scroll bar of the theme preview.
pub fn scroll_bar_picture(painter: &Painter, rect: Rect, c: &Colors) {
    let w = rect.width();
    fill(painter, rect, c.button_face);
    for (y, glyph) in [(0.0, &ARROW_UP), (rect.height() - w, &ARROW_DOWN)] {
        let button = rect_at(rect.min, 0.0, y, w, w);
        button_frame(painter, button, c, false);
        glyph_centered(painter, button, glyph, c.button_text);
    }
}

/// Moves `selected` with the arrow keys while `response` has the focus.
fn arrow_keys(ui: &Ui, response: &Response, selected: &mut usize, count: usize) -> bool {
    if !response.has_focus() || count == 0 {
        return false;
    }
    let filter = EventFilter {
        vertical_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
    let before = *selected;
    ui.input_mut(|input| {
        if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
            *selected = selected.saturating_sub(1);
        }
        if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
            *selected = (*selected + 1).min(count - 1);
        }
    });
    *selected != before
}

/// Rows of a list, inside its frame. Returns the clicked row.
fn list_rows(
    ui: &Ui,
    skin: Skin,
    rect: Rect,
    id: Id,
    items: &[&str],
    selected: usize,
    first: &mut usize,
) -> Option<usize> {
    let c = skin.colors;
    fill(ui.painter(), rect, c.window);
    let visible = (rect.height() / LIST_ROW_HEIGHT) as usize;
    let mut rows = rect;
    if items.len() > visible {
        rows.max.x -= SCROLL_WIDTH;
        if ui.rect_contains_pointer(rect) {
            let wheel = ui.input(|input| input.smooth_scroll_delta.y);
            // Accumulate fractions of a row between frames.
            let pending = ui.data(|data| data.get_temp::<f32>(id)).unwrap_or(0.0) - wheel;
            let steps = (pending / LIST_ROW_HEIGHT).trunc();
            ui.data_mut(|data| data.insert_temp(id, pending - steps * LIST_ROW_HEIGHT));
            *first = first.saturating_add_signed(steps as isize);
        }
        let bar = Rect::from_min_max(rows.right_top(), rect.max);
        scroll_bar(ui, skin, bar, id, first, visible, items.len());
    } else {
        *first = 0;
    }

    let painter = ui.painter().with_clip_rect(rows);
    let mut clicked = None;
    for (line, (index, item)) in items
        .iter()
        .enumerate()
        .skip(*first)
        .take(visible)
        .enumerate()
    {
        let y = line as f32 * LIST_ROW_HEIGHT;
        let row = rect_at(rows.min, 0.0, y, rows.width(), LIST_ROW_HEIGHT);
        let response = ui.interact(row, id.with(("row", index)), Sense::CLICK);
        response
            .widget_info(|| WidgetInfo::selected(Role::ListItem, true, index == selected, item));
        if response.clicked() {
            clicked = Some(index);
        }
        let mut color = c.window_text;
        if index == selected {
            fill(&painter, row, c.hilight);
            color = c.hilight_text;
        }
        let pos = Pos2::new(row.left() + 2.0, centered_baseline(row, UI_FONT));
        skin.text.draw(&painter, pos, UI_FONT, color, item);
    }
    clicked
}

pub fn list_box(
    ui: &Ui,
    skin: Skin,
    rect: Rect,
    items: &[&str],
    selected: &mut usize,
    first: &mut usize,
) {
    let id = ui.scope_id().with("list");
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::List, true, ""));
    let inside = rect.shrink(2.0);
    if arrow_keys(ui, &response, selected, items.len()) {
        let visible = (inside.height() / LIST_ROW_HEIGHT) as usize;
        *first = (*first).clamp((*selected + 1).saturating_sub(visible), *selected);
    }
    sunken_frame(ui.painter(), rect, skin.colors);
    if let Some(index) = list_rows(ui, skin, inside, id, items, *selected, first) {
        *selected = index;
        response.request_focus();
    }
}

/// Drop-down list. Returns the newly picked item.
pub fn combo_box(
    ui: &Ui,
    skin: Skin,
    rect: Rect,
    caption: &str,
    items: &[&str],
    selected: usize,
) -> Option<usize> {
    let c = skin.colors;
    let painter = ui.painter();
    let id = ui.scope_id().with(caption);
    let (open_id, first_id) = (id.with("open"), id.with("first"));
    let mut open = ui
        .data(|data| data.get_temp::<bool>(open_id))
        .unwrap_or(false);
    let was_open = open;

    let response = ui.interact(rect, id, Sense::click());
    let name = parse_mnemonic(caption).0;
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, true, &name);
        info.current_text_value = Some(items[selected].to_owned());
        info
    });
    if response.clicked() {
        open = !open;
        response.request_focus();
    }
    // The list has the focus when the window opens.
    let first_frame = ui.ctx().cumulative_frame_nr() == 0;
    if first_frame || mnemonic_pressed(ui, caption) {
        response.request_focus();
    }
    let mut index = selected;
    let mut picked = arrow_keys(ui, &response, &mut index, items.len()).then_some(index);

    sunken_frame(painter, rect, c);
    let inside = rect.shrink(2.0);
    fill(painter, inside, c.window);
    let arrow = rect_at(
        inside.right_top(),
        -SCROLL_WIDTH,
        0.0,
        SCROLL_WIDTH,
        inside.height(),
    );
    let pressed = response.is_pointer_button_down_on() && ui.rect_contains_pointer(arrow);
    button_frame(painter, arrow, c, pressed);
    glyph_centered(painter, arrow, &ARROW_DOWN, c.button_text);
    let field = Rect::from_min_max(inside.min, arrow.left_bottom()).shrink(1.0);
    let mut color = c.window_text;
    if response.has_focus() && !open {
        fill(painter, field, c.hilight);
        focus_rect(painter, field, c.button_dk_shadow);
        color = c.hilight_text;
    }
    let pos = Pos2::new(field.left() + 1.0, centered_baseline(field, UI_FONT));
    skin.text.draw(
        &painter.with_clip_rect(field),
        pos,
        UI_FONT,
        color,
        items[selected],
    );

    if open {
        let room = ui.max_rect().bottom() - rect.bottom() - 6.0;
        let rows = items.len().min((room / LIST_ROW_HEIGHT) as usize);
        let height = rows as f32 * LIST_ROW_HEIGHT + 2.0;
        let popup = rect_at(rect.left_bottom(), 0.0, 0.0, rect.width(), height);
        egui::Area::new(id.with("popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(popup.min)
            .pivot(Align2::LEFT_TOP)
            .constrain(false)
            .show(ui.ctx(), |ui| {
                ui.allocate_rect(popup, Sense::hover());
                fill(ui.painter(), popup, c.button_dk_shadow);
                let mut first = ui
                    .data(|data| data.get_temp::<usize>(first_id))
                    .unwrap_or(0);
                let inside = popup.shrink(1.0);
                if let Some(row) =
                    list_rows(ui, skin, inside, id.with("rows"), items, index, &mut first)
                {
                    picked = Some(row);
                    open = false;
                }
                ui.data_mut(|data| data.insert_temp(first_id, first));
            });
        let clicked_away = was_open
            && ui.input(|input| {
                input.pointer.any_pressed()
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|pos| !popup.contains(pos) && !rect.contains(pos))
            });
        let dismissed = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        if clicked_away || dismissed {
            open = false;
        }
    }
    if open {
        reserve_enter(ui);
    }
    ui.data_mut(|data| data.insert_temp(open_id, open));
    picked.filter(|&index| index != selected)
}

/// Tab strip above `page`. Returns true when the tab changed.
pub fn tabs(ui: &Ui, skin: Skin, page: Rect, names: &[&str], selected: &mut usize) -> bool {
    let c = skin.colors;
    let painter = ui.painter();
    button_frame(painter, page, c, false);
    let mut x = 2.0;
    let before = *selected;
    let mut strip = Vec::new();
    for (index, name) in names.iter().enumerate() {
        let width = label_width(ui.ctx(), skin, name) + 14.0;
        let rect = rect_at(page.min, x, -18.0, width, 18.0);
        let response = ui.interact(rect, ui.scope_id().with(("tab", index)), Sense::click());
        if response.clicked() {
            *selected = index;
        }
        strip.push((rect, response));
        x += width;
    }
    for (index, (rect, response)) in strip.into_iter().enumerate() {
        let active = index == *selected;
        response.widget_info(|| WidgetInfo::selected(Role::Tab, true, active, names[index]));
        // The active tab is larger and merges with the page.
        let tab = if active {
            Rect::from_min_max(
                rect.min - Vec2::new(2.0, 2.0),
                rect.max + Vec2::new(2.0, 2.0),
            )
        } else {
            rect
        };
        let (w, h) = (tab.width(), tab.height());
        fill(painter, tab, c.button_face);
        fill(
            painter,
            rect_at(tab.min, 0.0, 2.0, 1.0, h - 2.0),
            c.button_hilight,
        );
        fill(
            painter,
            rect_at(tab.min, 1.0, 1.0, 1.0, 1.0),
            c.button_hilight,
        );
        fill(
            painter,
            rect_at(tab.min, 2.0, 0.0, w - 4.0, 1.0),
            c.button_hilight,
        );
        fill(
            painter,
            rect_at(tab.min, w - 2.0, 1.0, 1.0, 1.0),
            c.button_dk_shadow,
        );
        fill(
            painter,
            rect_at(tab.min, w - 2.0, 2.0, 1.0, h - 2.0),
            c.button_shadow,
        );
        fill(
            painter,
            rect_at(tab.min, w - 1.0, 2.0, 1.0, h - 2.0),
            c.button_dk_shadow,
        );
        centered_label(painter, skin, tab, names[index], true);
        if response.has_focus() {
            focus_rect(painter, tab.shrink(3.0), c.button_text);
        }
    }
    *selected != before
}

#[cfg(test)]
mod tests {
    use super::parse_mnemonic;

    #[test]
    fn mnemonics() {
        assert_eq!(parse_mnemonic("Sc&reen"), ("Screen".into(), Some(2)));
        assert_eq!(parse_mnemonic("Écran &v"), ("Écran v".into(), Some(7)));
        assert_eq!(parse_mnemonic("OK"), ("OK".into(), None));
        assert_eq!(parse_mnemonic("A&"), ("A".into(), None));
    }
}
