//! In-game HUD: health, the last-hit target, the interaction prompt and
//! short on-screen messages. Styled with the `ui` theme.

mod quest_tracker;
mod vitals;

use bevy::prelude::*;
use bevy::text::FontSize;

use crate::game::{AppState, GameSet};
use crate::interaction::{Interactable, Interactor};
use crate::player::Player;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((vitals::plugin, quest_tracker::plugin))
            .add_systems(Startup, spawn_hud)
            .add_observer(show_notification)
            .add_systems(Update, update_prompt.in_set(GameSet::Presentation))
            // Messages also show over menus (e.g. "Game saved"), so they
            // expire on real time rather than paused game time.
            .add_systems(Update, expire_notification)
            .add_systems(OnExit(AppState::Playing), hide_prompt);
    }
}

/// Shows `0` as an on-screen message for a few seconds.
#[derive(Event, Debug, Clone)]
pub struct Notify(pub String);

const NOTIFICATION_SECONDS: f32 = 4.0;

#[derive(Component)]
struct PromptText;

#[derive(Component)]
struct NotificationText {
    remaining: f32,
}

fn spawn_hud(mut commands: Commands) {
    let row = |top: bool| Node {
        position_type: PositionType::Absolute,
        width: percent(100.0),
        justify_content: JustifyContent::Center,
        top: if top { px(40.0) } else { auto() },
        bottom: if top { auto() } else { px(90.0) },
        ..default()
    };
    let text_style = (
        TextFont {
            font_size: FontSize::Px(26.0),
            ..default()
        },
        TextColor(Color::WHITE),
        TextShadow::default(),
    );

    commands.spawn((row(false), children![(
        PromptText,
        Text::default(),
        text_style.clone(),
        Visibility::Hidden,
    )]));
    commands.spawn((row(true), GlobalZIndex(20), children![(
        NotificationText { remaining: 0.0 },
        Text::default(),
        text_style,
        Visibility::Hidden,
    )]));
}

fn update_prompt(
    player: Single<&Interactor, With<Player>>,
    targets: Query<(&Interactable, Option<&Name>)>,
    prompt: Single<(&mut Text, &mut Visibility), With<PromptText>>,
) {
    let (mut text, mut visibility) = prompt.into_inner();
    match player.focus.and_then(|e| targets.get(e).ok()) {
        Some((interactable, name)) => {
            let label = match name {
                Some(name) => format!("[E] {} {}", interactable.prompt, name),
                None => format!("[E] {}", interactable.prompt),
            };
            if text.0 != label {
                text.0 = label;
            }
            visibility.set_if_neq(Visibility::Inherited);
        }
        None => {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}

fn hide_prompt(mut prompt: Single<&mut Visibility, With<PromptText>>) {
    **prompt = Visibility::Hidden;
}

fn show_notification(
    notify: On<Notify>,
    note: Single<(&mut Text, &mut Visibility, &mut NotificationText)>,
) {
    let (mut text, mut visibility, mut note) = note.into_inner();
    text.0 = notify.0.clone();
    *visibility = Visibility::Inherited;
    note.remaining = NOTIFICATION_SECONDS;
}

fn expire_notification(
    time: Res<Time<Real>>,
    note: Single<(&mut Visibility, &mut NotificationText)>,
) {
    let (mut visibility, mut note) = note.into_inner();
    if note.remaining > 0.0 {
        note.remaining -= time.delta_secs();
        if note.remaining <= 0.0 {
            *visibility = Visibility::Hidden;
        }
    }
}
