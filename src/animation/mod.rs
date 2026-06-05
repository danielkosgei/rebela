use bevy::animation::graph::AnimationNodeIndex;
use bevy::{prelude::*, scene::SceneInstanceReady};
use bevy_animation::transition::AnimationTransitions;

pub struct AnimationPlugin;

impl Plugin for AnimationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_animation_graph)
            .add_systems(Update, resolve_animation_durations)
            .add_observer(on_scene_ready);
    }
}

#[derive(Resource)]
pub struct PlayerAnimations {
    pub graph: Handle<AnimationGraph>,
    pub idle: AnimationNodeIndex,
    pub walk: AnimationNodeIndex,
    pub sprint: AnimationNodeIndex,
    pub crouch_idle: AnimationNodeIndex,
    pub crouch_walk: AnimationNodeIndex,
    pub jump_start: AnimationNodeIndex,
    pub jump_loop: AnimationNodeIndex,
    pub jump_land: AnimationNodeIndex,
    pub roll: AnimationNodeIndex,
    pub walk_clip: Handle<AnimationClip>,
    pub sprint_clip: Handle<AnimationClip>,
    pub crouch_walk_clip: Handle<AnimationClip>,
    pub jump_start_clip: Handle<AnimationClip>,
    pub jump_land_clip: Handle<AnimationClip>,
    pub roll_clip: Handle<AnimationClip>,
    pub walk_duration: f32,
    pub sprint_duration: f32,
    pub crouch_walk_duration: f32,
    pub jump_start_duration: f32,
    pub jump_land_duration: f32,
    pub roll_duration: f32,
}

fn setup_animation_graph(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut animation_graphs: ResMut<Assets<AnimationGraph>>,
) {
    let load = |i: u32| asset_server.load(format!("model.glb#Animation{}", i));

    let idle = load(8);
    let walk = load(44);
    let sprint = load(37);
    let crouch_idle = load(1);
    let crouch_walk = load(0);
    let jump_start = load(15);
    let jump_loop = load(14);
    let jump_land = load(13);
    let roll = load(27);

    let mut graph = AnimationGraph::new();
    let root = graph.root;

    let idle_node = graph.add_clip(idle, 1.0, root);
    let walk_node = graph.add_clip(walk.clone(), 1.0, root);
    let sprint_node = graph.add_clip(sprint.clone(), 1.0, root);
    let crouch_idle_node = graph.add_clip(crouch_idle, 1.0, root);
    let crouch_walk_node = graph.add_clip(crouch_walk.clone(), 1.0, root);
    let jump_start_node = graph.add_clip(jump_start.clone(), 1.0, root);
    let jump_loop_node = graph.add_clip(jump_loop, 1.0, root);
    let jump_land_node = graph.add_clip(jump_land.clone(), 1.0, root);
    let roll_node = graph.add_clip(roll.clone(), 1.0, root);

    commands.insert_resource(PlayerAnimations {
        graph: animation_graphs.add(graph),
        idle: idle_node,
        walk: walk_node,
        sprint: sprint_node,
        crouch_idle: crouch_idle_node,
        crouch_walk: crouch_walk_node,
        jump_start: jump_start_node,
        jump_loop: jump_loop_node,
        jump_land: jump_land_node,
        roll: roll_node,
        walk_clip: walk,
        sprint_clip: sprint,
        crouch_walk_clip: crouch_walk,
        jump_start_clip: jump_start,
        jump_land_clip: jump_land,
        roll_clip: roll,
        walk_duration: 1.0,
        sprint_duration: 1.0,
        crouch_walk_duration: 1.0,
        jump_start_duration: 0.35,
        jump_land_duration: 0.5,
        roll_duration: 0.75,
    });
}

fn resolve_animation_durations(
    mut animations: ResMut<PlayerAnimations>,
    clips: Res<Assets<AnimationClip>>,
) {
    if let Some(clip) = clips.get(&animations.walk_clip) {
        animations.walk_duration = clip.duration();
    }
    if let Some(clip) = clips.get(&animations.sprint_clip) {
        animations.sprint_duration = clip.duration();
    }
    if let Some(clip) = clips.get(&animations.crouch_walk_clip) {
        animations.crouch_walk_duration = clip.duration();
    }
    if let Some(clip) = clips.get(&animations.jump_start_clip) {
        animations.jump_start_duration = clip.duration();
    }
    if let Some(clip) = clips.get(&animations.jump_land_clip) {
        animations.jump_land_duration = clip.duration();
    }
    if let Some(clip) = clips.get(&animations.roll_clip) {
        animations.roll_duration = clip.duration();
    }
}

fn on_scene_ready(
    trigger: On<SceneInstanceReady>,
    animations: Res<PlayerAnimations>,
    mut commands: Commands,
    children: Query<&Children>,
    mut anim_players: Query<&mut AnimationPlayer>,
    stray_cameras: Query<Entity, (With<Camera>, Without<Camera3d>)>,
) {
    for child in children.iter_descendants(trigger.entity) {
        if stray_cameras.get(child).is_ok() {
            commands.entity(child).remove::<Camera>();
        }
        if let Ok(mut player) = anim_players.get_mut(child) {
            let mut transitions = AnimationTransitions::new();
            transitions
                .play(&mut player, animations.idle, std::time::Duration::ZERO)
                .repeat();
            commands.entity(child).insert((
                AnimationGraphHandle(animations.graph.clone()),
                transitions,
            ));
        }
    }
}
