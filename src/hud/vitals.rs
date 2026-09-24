//! Player health and the health of whatever the player last hit.

use bevy::prelude::*;
use bevy::text::FontSize;

use crate::combat::{Damaged, Dead, Health};
use crate::game::GameSet;
use crate::player::Player;
use crate::stats::{Stat, Stats};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<LastHit>()
        .add_systems(Startup, spawn_vitals)
        .add_observer(remember_hit)
        .add_systems(Update, update_vitals.in_set(GameSet::Presentation));
}

/// How long the last-hit target stays on screen.
const TARGET_SECONDS: f32 = 5.0;

#[derive(Resource, Default)]
struct LastHit {
    entity: Option<Entity>,
    remaining: f32,
}

#[derive(Component)]
struct PlayerHealthText;

#[derive(Component)]
struct TargetText;

fn spawn_vitals(mut commands: Commands) {
    let font = TextFont {
        font_size: FontSize::Px(22.0),
        ..default()
    };
    commands.spawn((
        PlayerHealthText,
        Text::default(),
        font.clone(),
        TextColor(Color::WHITE),
        TextShadow::default(),
        Node {
            position_type: PositionType::Absolute,
            left: px(24.0),
            bottom: px(24.0),
            ..default()
        },
    ));
    commands.spawn((
        TargetText,
        Text::default(),
        font,
        TextColor(Color::srgb(1.0, 0.75, 0.7)),
        TextShadow::default(),
        Node {
            position_type: PositionType::Absolute,
            left: px(24.0),
            top: px(24.0),
            ..default()
        },
    ));
}

fn remember_hit(
    hit: On<Damaged>,
    players: Query<(), With<Player>>,
    mut last: ResMut<LastHit>,
) {
    if hit.source.is_some_and(|s| players.contains(s)) {
        last.entity = Some(hit.entity);
        last.remaining = TARGET_SECONDS;
    }
}

fn update_vitals(
    time: Res<Time>,
    mut last: ResMut<LastHit>,
    player: Single<(&Health, &Stats, Has<Dead>), With<Player>>,
    targets: Query<(&Health, &Stats, Option<&Name>, Has<Dead>), Without<Player>>,
    mut player_text: Single<&mut Text, (With<PlayerHealthText>, Without<TargetText>)>,
    mut target_text: Single<&mut Text, (With<TargetText>, Without<PlayerHealthText>)>,
) {
    let (health, stats, dead) = player.into_inner();
    let line = if dead {
        "You died".to_string()
    } else {
        format!("HP {:.0} / {:.0}", health.current, stats.get(Stat::MaxHealth))
    };
    if player_text.0 != line {
        player_text.0 = line;
    }

    last.remaining -= time.delta_secs();
    let line = match last.entity.and_then(|e| targets.get(e).ok()) {
        Some((health, stats, name, dead)) if last.remaining > 0.0 => {
            let name = name.map_or("Target", |n| n.as_str());
            if dead {
                format!("{name}: dead")
            } else {
                format!("{name}: {:.0} / {:.0}", health.current, stats.get(Stat::MaxHealth))
            }
        }
        _ => String::new(),
    };
    if target_text.0 != line {
        target_text.0 = line;
    }
}
