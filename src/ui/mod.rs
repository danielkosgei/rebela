//! UI kit: one theme and a few widgets built on Bevy's headless widgets.
//!
//! Widgets are plain functions returning bundles, so screens compose them
//! with `children![...]`. Buttons are `bevy::ui_widgets::Button`: attach a
//! handler with `observe(|_: On<Activate>, ...| ...)` and styling (hover,
//! press, disabled) is applied here for every button in the game.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::FontSize;
use bevy::ui::{InteractionDisabled, Pressed};
use bevy::ui_widgets;

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, style_buttons);
    }
}

pub mod theme {
    use bevy::prelude::*;

    pub const BACKDROP: Color = Color::srgba(0.0, 0.0, 0.0, 0.55);
    pub const PANEL: Color = Color::srgba(0.09, 0.09, 0.12, 0.95);
    pub const PANEL_BORDER: Color = Color::srgb(0.28, 0.28, 0.34);
    pub const BUTTON: Color = Color::srgb(0.17, 0.17, 0.22);
    pub const BUTTON_HOVER: Color = Color::srgb(0.25, 0.25, 0.32);
    pub const BUTTON_PRESSED: Color = Color::srgb(0.33, 0.30, 0.20);
    pub const BUTTON_DISABLED: Color = Color::srgb(0.12, 0.12, 0.14);
    pub const TEXT: Color = Color::srgb(0.93, 0.93, 0.95);
    pub const TEXT_DIM: Color = Color::srgb(0.6, 0.6, 0.66);
    pub const ACCENT: Color = Color::srgb(0.95, 0.78, 0.35);
    pub const HEALTH: Color = Color::srgb(0.78, 0.2, 0.2);
    pub const BAR_BACK: Color = Color::srgba(0.0, 0.0, 0.0, 0.6);

    pub const TITLE_SIZE: f32 = 34.0;
    pub const HEADING_SIZE: f32 = 22.0;
    pub const BODY_SIZE: f32 = 18.0;
    pub const SMALL_SIZE: f32 = 15.0;

    pub const GAP: f32 = 10.0;
    pub const PADDING: f32 = 18.0;
    pub const RADIUS: f32 = 6.0;
}

pub fn text(value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

pub fn title(value: impl Into<String>) -> impl Bundle {
    text(value, theme::TITLE_SIZE, theme::ACCENT)
}

pub fn heading(value: impl Into<String>) -> impl Bundle {
    text(value, theme::HEADING_SIZE, theme::ACCENT)
}

pub fn body(value: impl Into<String>) -> impl Bundle {
    text(value, theme::BODY_SIZE, theme::TEXT)
}

pub fn dim(value: impl Into<String>) -> impl Bundle {
    text(value, theme::SMALL_SIZE, theme::TEXT_DIM)
}

/// Full-screen dimmed layer that lives exactly as long as `state`.
pub fn screen<S: States>(state: S) -> impl Bundle {
    (
        DespawnOnExit(state),
        GlobalZIndex(10),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100.0),
            height: percent(100.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(theme::BACKDROP),
    )
}

/// A bordered box laying out its children in a column.
pub fn panel() -> impl Bundle {
    panel_with(FlexDirection::Column, Val::Auto)
}

/// A column panel of a fixed width.
pub fn panel_width(width: Val) -> impl Bundle {
    panel_with(FlexDirection::Column, width)
}

/// A bordered box laying out its children side by side.
pub fn panel_row() -> impl Bundle {
    panel_with(FlexDirection::Row, Val::Auto)
}

fn panel_with(direction: FlexDirection, width: Val) -> impl Bundle {
    (
        Node {
            flex_direction: direction,
            width,
            row_gap: px(theme::GAP),
            column_gap: px(theme::PADDING * 1.5),
            padding: UiRect::all(px(theme::PADDING)),
            border: UiRect::all(px(1.0)),
            border_radius: BorderRadius::all(px(theme::RADIUS)),
            ..default()
        },
        BackgroundColor(theme::PANEL),
        BorderColor::all(theme::PANEL_BORDER),
    )
}

/// A button with a text label. Add `observe(|_: On<Activate>, ..| ..)` to act on it.
pub fn button(label: impl Into<String>) -> impl Bundle {
    (
        button_frame(Val::Px(220.0)),
        children![(ButtonLabel, body(label))],
    )
}

/// A button's box without a label, for custom contents.
pub fn button_frame(width: Val) -> impl Bundle {
    (
        ui_widgets::Button,
        Hovered::default(),
        Node {
            width,
            min_height: px(38.0),
            padding: UiRect::axes(px(12.0), px(6.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(px(theme::RADIUS)),
            ..default()
        },
        BackgroundColor(theme::BUTTON),
    )
}

/// Marks a button's text so screens can change it.
#[derive(Component, Debug)]
pub struct ButtonLabel;

/// A horizontal bar showing `fraction` (0..=1) of its width filled.
pub fn bar(width: f32, height: f32, fill: Color) -> impl Bundle {
    (
        Node {
            width: px(width),
            height: px(height),
            border_radius: BorderRadius::all(px(height / 2.0)),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(theme::BAR_BACK),
        children![(
            BarFill,
            Node {
                width: percent(100.0),
                height: percent(100.0),
                ..default()
            },
            BackgroundColor(fill),
        )],
    )
}

/// The filled part of a [`bar`]; set its fraction with [`set_bar`].
#[derive(Component, Debug)]
pub struct BarFill;

pub fn set_bar(node: &mut Node, fraction: f32) {
    let width = percent(100.0 * fraction.clamp(0.0, 1.0));
    if node.width != width {
        node.width = width;
    }
}

fn style_buttons(
    mut buttons: Query<
        (&Hovered, Has<Pressed>, Has<InteractionDisabled>, &mut BackgroundColor),
        With<ui_widgets::Button>,
    >,
) {
    for (hovered, pressed, disabled, mut background) in &mut buttons {
        let color = if disabled {
            theme::BUTTON_DISABLED
        } else if pressed {
            theme::BUTTON_PRESSED
        } else if hovered.get() {
            theme::BUTTON_HOVER
        } else {
            theme::BUTTON
        };
        if background.0 != color {
            background.0 = color;
        }
    }
}
