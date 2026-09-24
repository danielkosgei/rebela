//! Player health bar and the health of whatever the player last hit.

use bevy::prelude::*;

use crate::combat::{Damaged, Dead, Health};
use crate::game::GameSet;
use crate::player::Player;
use crate::stats::{Stat, Stats};
use crate::ui::{self, BarFill, theme};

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
struct PlayerVitals;

#[derive(Component)]
struct TargetVitals;

/// A label above a bar. The caller supplies the (positioned, column) node.
fn labelled_bar(width: f32, color: Color) -> impl Bundle {
    children![
        (ui::body(""), TextShadow::default()),
        ui::bar(width, 14.0, color),
    ]
}

fn spawn_vitals(mut commands: Commands) {
    commands.spawn((
        PlayerVitals,
        labelled_bar(260.0, theme::HEALTH),
        Node {
            position_type: PositionType::Absolute,
            left: px(24.0),
            bottom: px(24.0),
            flex_direction: FlexDirection::Column,
            row_gap: px(4.0),
            ..default()
        },
    ));
    commands.spawn((
        TargetVitals,
        labelled_bar(200.0, theme::HEALTH),
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            left: px(24.0),
            top: px(24.0),
            flex_direction: FlexDirection::Column,
            row_gap: px(4.0),
            ..default()
        },
    ));
}

fn remember_hit(hit: On<Damaged>, players: Query<(), With<Player>>, mut last: ResMut<LastHit>) {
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
    player_ui: Single<Entity, With<PlayerVitals>>,
    target_ui: Single<(Entity, &mut Visibility), With<TargetVitals>>,
    children: Query<&Children>,
    mut texts: Query<&mut Text>,
    mut fills: Query<&mut Node, With<BarFill>>,
) {
    // Write the label and bar fraction of one `labelled_bar`.
    let mut show = |root: Entity, label: String, fraction: f32| {
        for descendant in children.iter_descendants(root) {
            if let Ok(mut text) = texts.get_mut(descendant)
                && text.0 != label
            {
                text.0 = label.clone();
            }
            if let Ok(mut fill) = fills.get_mut(descendant) {
                ui::set_bar(&mut fill, fraction);
            }
        }
    };

    let (health, stats, dead) = player.into_inner();
    let max = stats.get(Stat::MaxHealth);
    let label = if dead {
        "You died".to_string()
    } else {
        format!("{:.0} / {:.0}", health.current, max)
    };
    show(*player_ui, label, health.current / max.max(1.0));

    last.remaining -= time.delta_secs();
    let (target_root, mut visibility) = target_ui.into_inner();
    match last.entity.and_then(|e| targets.get(e).ok()) {
        Some((health, stats, name, dead)) if last.remaining > 0.0 => {
            let name = name.map_or("Target", |n| n.as_str());
            let label = if dead {
                format!("{name} (dead)")
            } else {
                name.to_string()
            };
            let max = stats.get(Stat::MaxHealth).max(1.0);
            show(target_root, label, health.current / max);
            visibility.set_if_neq(Visibility::Inherited);
        }
        _ => {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}
