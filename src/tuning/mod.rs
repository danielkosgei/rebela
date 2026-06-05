use bevy::input_focus::{
    tab_navigation::{TabGroup, TabIndex, TabNavigationPlugin},
    InputDispatchPlugin,
};
use bevy::prelude::*;
use bevy::ui_widgets::{
    observe, slider_self_update, CoreSliderDragState, Slider, SliderRange, SliderThumb,
    SliderValue, TrackClick, UiWidgetsPlugins,
};
use bevy::picking::hover::Hovered;

use crate::state::AppState;

pub struct TuningPlugin;

impl Plugin for TuningPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LocomotionTuning>()
            .init_resource::<TuningUiVisible>()
            .add_plugins((
                UiWidgetsPlugins,
                InputDispatchPlugin,
                TabNavigationPlugin,
            ))
            .add_systems(Startup, spawn_tuning_ui_panel)
            .add_systems(Update, toggle_tuning_ui.run_if(in_state(AppState::Playing)))
            .add_systems(
                Update,
                (
                    update_tuning_slider_visuals,
                    update_tuning_value_labels.after(update_tuning_slider_visuals),
                )
                    .run_if(in_state(AppState::Playing)),
            );
    }
}

/// Runtime-tweakable locomotion constants (defaults match shipped feel).
#[derive(Resource, Clone)]
pub struct LocomotionTuning {
    pub walk_speed: f32,
    pub sprint_speed: f32,
    pub crouch_speed: f32,
    pub ground_accel: f32,
    pub sprint_accel: f32,
    pub crouch_accel: f32,
    pub ground_decel: f32,
    pub sprint_stop_decel: f32,
    pub roll_speed: f32,
    pub roll_move_fraction: f32,
    pub soft_land_max_fall: f32,
    pub heavy_land_speed: f32,
    pub medium_land_max_fall: f32,
    pub walk_anim_threshold: f32,
    pub sprint_anim_threshold: f32,
    pub locomotion_blend_speed: f32,
    /// Max wall-clock time for the land oneshot at hard impacts.
    pub land_anim_max_time: f32,
}

impl Default for LocomotionTuning {
    fn default() -> Self {
        Self {
            walk_speed: 3.5,
            sprint_speed: 5.0,
            crouch_speed: 2.0,
            ground_accel: 40.0,
            sprint_accel: 55.0,
            crouch_accel: 28.0,
            ground_decel: 30.0,
            sprint_stop_decel: 50.0,
            roll_speed: 10.0,
            roll_move_fraction: 0.72,
            soft_land_max_fall: 4.0,
            heavy_land_speed: 12.0,
            medium_land_max_fall: 12.0,
            walk_anim_threshold: 0.2,
            sprint_anim_threshold: 0.2,
            locomotion_blend_speed: 8.0,
            land_anim_max_time: 0.48,
        }
    }
}

#[derive(Resource, Default)]
pub struct TuningUiVisible(pub bool);

#[derive(Clone, Copy)]
struct TuningField {
    label: &'static str,
    min: f32,
    max: f32,
    default: f32,
    apply: fn(&mut LocomotionTuning, f32),
}

const TUNING_FIELDS: &[TuningField] = &[
    TuningField {
        label: "Walk speed",
        min: 2.0,
        max: 8.0,
        default: 3.5,
        apply: |t, v| t.walk_speed = v,
    },
    TuningField {
        label: "Sprint speed",
        min: 5.0,
        max: 14.0,
        default: 5.0,
        apply: |t, v| t.sprint_speed = v,
    },
    TuningField {
        label: "Roll speed",
        min: 4.0,
        max: 14.0,
        default: 10.0,
        apply: |t, v| t.roll_speed = v,
    },
    TuningField {
        label: "Sprint stop decel",
        min: 10.0,
        max: 100.0,
        default: 50.0,
        apply: |t, v| t.sprint_stop_decel = v,
    },
    TuningField {
        label: "Soft land max",
        min: 1.0,
        max: 10.0,
        default: 4.0,
        apply: |t, v| t.soft_land_max_fall = v,
    },
    TuningField {
        label: "Heavy land min",
        min: 6.0,
        max: 20.0,
        default: 12.0,
        apply: |t, v| t.heavy_land_speed = v,
    },
    TuningField {
        label: "Blend sharpness",
        min: 2.0,
        max: 20.0,
        default: 8.0,
        apply: |t, v| t.locomotion_blend_speed = v,
    },
    TuningField {
        label: "Land anim time",
        min: 0.15,
        max: 0.8,
        default: 0.48,
        apply: |t, v| t.land_anim_max_time = v,
    },
];

#[derive(Component)]
struct TuningPanel;

#[derive(Component)]
struct TuningValueLabel(Entity);

#[derive(Component)]
struct TuningSlider {
    field_index: usize,
}

#[derive(Component)]
struct TuningSliderThumb;

const SLIDER_TRACK: Color = Color::srgb(0.08, 0.1, 0.14);
const SLIDER_THUMB: Color = Color::srgb(0.35, 0.7, 0.95);

fn spawn_tuning_ui_panel(mut commands: Commands) {
    commands
        .spawn((
            TuningPanel,
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(12.0),
                top: Val::Px(48.0),
                display: Display::None,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(10.0),
                padding: UiRect::all(Val::Px(10.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.88)),
            TabGroup::default(),
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("Tuning (F3)"),
                TextFont {
                    font_size: 18.0,
                    ..default()
                },
                TextColor(Color::srgb(0.85, 0.9, 1.0)),
            ));

            for (index, field) in TUNING_FIELDS.iter().enumerate() {
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(8.0),
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            Text::new(field.label),
                            TextFont {
                                font_size: 13.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.75, 0.8, 0.88)),
                            Node {
                                width: Val::Px(110.0),
                                ..default()
                            },
                        ));

                        let label = row
                            .spawn((
                                Text::new(format!("{:.1}", field.default)),
                                TextFont {
                                    font_size: 13.0,
                                    ..default()
                                },
                                TextColor(Color::srgb(0.55, 0.95, 0.75)),
                                Node {
                                    width: Val::Px(44.0),
                                    ..default()
                                },
                            ))
                            .id();

                        row.spawn((
                            tuning_slider_bundle(index, field),
                            TuningValueLabel(label),
                            observe(slider_self_update),
                        ));
                    });
            }
        });
}

fn tuning_slider_bundle(index: usize, field: &TuningField) -> impl Bundle {
    (
        Node {
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Stretch,
            width: Val::Px(12.0),
            height: Val::Px(120.0),
            ..default()
        },
        TuningSlider { field_index: index },
        Hovered::default(),
        Slider {
            track_click: TrackClick::Snap,
        },
        SliderValue(field.default),
        SliderRange::new(field.min, field.max),
        TabIndex(index as i32),
        Children::spawn((
            Spawn((
                Node {
                    width: Val::Px(6.0),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                },
                BackgroundColor(SLIDER_TRACK),
            )),
            Spawn((
                Node {
                    display: Display::Flex,
                    position_type: PositionType::Absolute,
                    top: Val::Px(12.0),
                    bottom: Val::Px(0.0),
                    left: Val::Px(0.0),
                    right: Val::Px(0.0),
                    ..default()
                },
                children![(
                    TuningSliderThumb,
                    SliderThumb,
                    Node {
                        width: Val::Px(12.0),
                        height: Val::Px(12.0),
                        position_type: PositionType::Absolute,
                        bottom: percent(50.0),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(SLIDER_THUMB),
                )],
            )),
        )),
    )
}

fn toggle_tuning_ui(
    keys: Res<ButtonInput<KeyCode>>,
    mut visible: ResMut<TuningUiVisible>,
    mut panel: Query<&mut Node, With<TuningPanel>>,
) {
    if !keys.just_pressed(KeyCode::F3) {
        return;
    }
    visible.0 = !visible.0;
    for mut node in &mut panel {
        node.display = if visible.0 {
            Display::Flex
        } else {
            Display::None
        };
    }
}

fn update_tuning_slider_visuals(
    sliders: Query<
        (
            Entity,
            &SliderValue,
            &SliderRange,
            &Hovered,
            &CoreSliderDragState,
        ),
        (
            Or<(Changed<SliderValue>, Changed<Hovered>, Changed<CoreSliderDragState>)>,
            With<TuningSlider>,
        ),
    >,
    children: Query<&Children>,
    mut thumbs: Query<
        (&mut Node, &mut BackgroundColor),
        (With<TuningSliderThumb>, Without<TuningSlider>),
    >,
) {
    for (slider_ent, value, range, hovered, drag_state) in sliders.iter() {
        for child in children.iter_descendants(slider_ent) {
            let Ok((mut thumb_node, mut thumb_bg)) = thumbs.get_mut(child) else {
                continue;
            };
            let position = range.thumb_position(value.0) * 100.0;
            thumb_node.bottom = percent(position);
            let active = hovered.0 | drag_state.dragging;
            thumb_bg.0 = if active {
                SLIDER_THUMB.lighter(0.3)
            } else {
                SLIDER_THUMB
            };
        }
    }
}

fn update_tuning_value_labels(
    mut tuning: ResMut<LocomotionTuning>,
    sliders: Query<(Entity, &TuningSlider, &SliderValue), Changed<SliderValue>>,
    labels: Query<&TuningValueLabel>,
    mut texts: Query<&mut Text>,
) {
    for (entity, slider, value) in sliders.iter() {
        let Some(field) = TUNING_FIELDS.get(slider.field_index) else {
            continue;
        };
        (field.apply)(&mut tuning, value.0);
        if let Ok(label) = labels.get(entity) {
            if let Ok(mut text) = texts.get_mut(label.0) {
                **text = format!("{:.1}", value.0);
            }
        }
    }
}
