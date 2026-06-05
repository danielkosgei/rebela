use bevy::animation::AnimationEvent;
use bevy::prelude::*;

use crate::animation::PlayerAnimations;
use crate::player::components::Player;
use crate::state::AppState;

pub struct VfxPlugin;

impl Plugin for VfxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ParticleAssets>()
            .init_resource::<AnimationEventsInjected>()
            .add_systems(
                Update,
                (
                    inject_animation_events,
                    simulate_particles.run_if(in_state(AppState::Playing)),
                ),
            )
            .add_observer(on_footstep)
            .add_observer(on_land_impact);
    }
}

#[derive(AnimationEvent, Reflect, Clone)]
pub struct Footstep;

#[derive(AnimationEvent, Reflect, Clone)]
pub struct LandImpact;

#[derive(Resource, Default)]
struct AnimationEventsInjected(bool);

#[derive(Resource)]
struct ParticleAssets {
    mesh: Handle<Mesh>,
    dust: Handle<StandardMaterial>,
    land: Handle<StandardMaterial>,
}

impl FromWorld for ParticleAssets {
    fn from_world(world: &mut World) -> Self {
        let mesh = {
            let mut meshes = world.resource_mut::<Assets<Mesh>>();
            meshes.add(Sphere::new(0.06))
        };
        let dust = {
            let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
            materials.add(StandardMaterial {
                base_color: Color::srgba(0.55, 0.5, 0.45, 0.85),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            })
        };
        let land = {
            let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
            materials.add(StandardMaterial {
                base_color: Color::srgba(0.7, 0.65, 0.55, 0.9),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            })
        };
        Self { mesh, dust, land }
    }
}

#[derive(Component)]
struct VfxParticle {
    lifetime: Timer,
    velocity: Vec3,
    start_scale: f32,
}

fn inject_animation_events(
    mut injected: ResMut<AnimationEventsInjected>,
    animations: Res<PlayerAnimations>,
    mut clips: ResMut<Assets<AnimationClip>>,
) {
    if injected.0 {
        return;
    }

    let walk_dur = animations.walk_duration.max(0.01);
    let sprint_dur = animations.sprint_duration.max(0.01);
    let crouch_dur = animations.crouch_walk_duration.max(0.01);
    let land_dur = animations.jump_land_duration.max(0.01);

    let walk_clip = animations.walk_clip.clone();
    let sprint_clip = animations.sprint_clip.clone();
    let crouch_clip = animations.crouch_walk_clip.clone();
    let land_clip = animations.jump_land_clip.clone();

    let Some(walk) = clips.get_mut(&walk_clip) else {
        return;
    };
    add_footfall_pair(walk, walk_dur);

    if sprint_clip != walk_clip {
        let Some(sprint) = clips.get_mut(&sprint_clip) else {
            return;
        };
        add_footfall_pair(sprint, sprint_dur);
    }

    let Some(crouch_walk) = clips.get_mut(&crouch_clip) else {
        return;
    };
    add_footfall_pair(crouch_walk, crouch_dur);

    let Some(jump_land) = clips.get_mut(&land_clip) else {
        return;
    };
    jump_land.add_event(land_dur.min(0.18), LandImpact);

    injected.0 = true;
}

fn add_footfall_pair(clip: &mut AnimationClip, cycle: f32) {
    clip.add_event(0.0, Footstep);
    clip.add_event(cycle * 0.5, Footstep);
}

fn on_footstep(
    event: On<Footstep>,
    assets: Res<ParticleAssets>,
    mut commands: Commands,
    child_of: Query<&ChildOf>,
    players: Query<&GlobalTransform, With<Player>>,
) {
    let Some(origin) = player_feet_pos(event.trigger().target, &child_of, &players) else {
        return;
    };
    spawn_dust_burst(
        &mut commands,
        &assets,
        origin,
        6,
        0.04,
        1.2,
        assets.dust.clone(),
    );
}

fn on_land_impact(
    event: On<LandImpact>,
    assets: Res<ParticleAssets>,
    mut commands: Commands,
    child_of: Query<&ChildOf>,
    players: Query<&GlobalTransform, With<Player>>,
) {
    let Some(origin) = player_feet_pos(event.trigger().target, &child_of, &players) else {
        return;
    };
    spawn_dust_burst(
        &mut commands,
        &assets,
        origin,
        14,
        0.08,
        2.8,
        assets.land.clone(),
    );
}

fn spawn_dust_burst(
    commands: &mut Commands,
    assets: &ParticleAssets,
    origin: Vec3,
    count: u32,
    base_scale: f32,
    spread: f32,
    material: Handle<StandardMaterial>,
) {
    for i in 0..count {
        let angle = (i as f32 / count as f32) * std::f32::consts::TAU;
        let horizontal = Vec3::new(angle.cos(), 0.0, angle.sin()) * spread;
        let vertical = Vec3::Y * (0.4 + (i % 3) as f32 * 0.25);
        let scale = base_scale * (0.7 + (i % 4) as f32 * 0.1);

        commands.spawn((
            VfxParticle {
                lifetime: Timer::from_seconds(0.15 + (i % 3) as f32 * 0.08, TimerMode::Once),
                velocity: horizontal + vertical,
                start_scale: scale,
            },
            Mesh3d(assets.mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(origin).with_scale(Vec3::splat(scale)),
        ));
    }
}

fn player_feet_pos(
    start: Entity,
    child_of: &Query<&ChildOf>,
    players: &Query<&GlobalTransform, With<Player>>,
) -> Option<Vec3> {
    let mut current = start;
    for _ in 0..12 {
        if let Ok(transform) = players.get(current) {
            return Some(transform.translation() + Vec3::new(0.0, 0.05, 0.0));
        }
        let Ok(parent) = child_of.get(current) else {
            break;
        };
        current = parent.parent();
    }
    None
}

fn simulate_particles(
    mut commands: Commands,
    time: Res<Time>,
    mut query: Query<(Entity, &mut Transform, &mut VfxParticle)>,
) {
    for (entity, mut transform, mut particle) in &mut query {
        if particle.lifetime.tick(time.delta()).just_finished() {
            commands.entity(entity).despawn();
            continue;
        }

        transform.translation += particle.velocity * time.delta_secs();
        let t = particle.lifetime.fraction();
        transform.scale = Vec3::splat(particle.start_scale * (1.0 - t));
        particle.velocity *= 0.92;
    }
}
