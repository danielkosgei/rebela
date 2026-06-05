use bevy::{animation::graph::AnimationNodeIndex, prelude::*, scene::SceneInstanceReady};

pub struct AnimationPlugin;

impl Plugin for AnimationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_animation_graph)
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
}

fn setup_animation_graph(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut animation_graphs: ResMut<Assets<AnimationGraph>>,
) {
    let load = |i: u32| asset_server.load(format!("model.glb#Animation{}", i));

    //  Index  Name
    //  8      Rig|Idle_Loop
    //  44     Rig|Walk_Loop
    //  37     Rig|Sprint_Loop
    //  1      Rig|Crouch_Idle_Loop
    //  0      Rig|Crouch_Fwd_Loop
    //  15     Rig|Jump_Start
    //  14     Rig|Jump_Loop
    //  13     Rig|Jump_Land
    //  27     Rig|Roll
    let idle        = load(8);
    let walk        = load(44);
    let sprint      = load(37);
    let crouch_idle = load(1);
    let crouch_walk = load(0);
    let jump_start  = load(15);
    let jump_loop   = load(14);
    let jump_land   = load(13);
    let roll        = load(27);

    let mut graph = AnimationGraph::new();
    let root = graph.root;

    let idle_node        = graph.add_clip(idle,        1.0, root);
    let walk_node        = graph.add_clip(walk,        1.0, root);
    let sprint_node      = graph.add_clip(sprint,      1.0, root);
    let crouch_idle_node = graph.add_clip(crouch_idle, 1.0, root);
    let crouch_walk_node = graph.add_clip(crouch_walk, 1.0, root);
    let jump_start_node  = graph.add_clip(jump_start,  1.0, root);
    let jump_loop_node   = graph.add_clip(jump_loop,   1.0, root);
    let jump_land_node   = graph.add_clip(jump_land,   1.0, root);
    let roll_node        = graph.add_clip(roll,        1.0, root);

    commands.insert_resource(PlayerAnimations {
        graph: animation_graphs.add(graph),
        idle:        idle_node,
        walk:        walk_node,
        sprint:      sprint_node,
        crouch_idle: crouch_idle_node,
        crouch_walk: crouch_walk_node,
        jump_start:  jump_start_node,
        jump_loop:   jump_loop_node,
        jump_land:   jump_land_node,
        roll:        roll_node,
    });
}

fn on_scene_ready(
    trigger: On<SceneInstanceReady>,
    animations: Res<PlayerAnimations>,
    mut commands: Commands,
    children: Query<&Children>,
    mut players: Query<&mut AnimationPlayer>,
) {
    for child in children.iter_descendants(trigger.entity) {
        if let Ok(mut player) = players.get_mut(child) {
            player.play(animations.idle).repeat();
            commands
                .entity(child)
                .insert(AnimationGraphHandle(animations.graph.clone()));
        }
    }
}