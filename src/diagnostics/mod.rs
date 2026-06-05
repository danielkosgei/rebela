use avian3d::prelude::LinearVelocity;
use bevy::prelude::*;

use crate::player::components::Player;
use crate::state::AppState;
use crate::tuning::LocomotionTuning;

pub struct DiagnosticsPlugin;

impl Plugin for DiagnosticsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LocomotionDiagnostics>()
            .add_systems(
                Update,
                (sample_locomotion_speed, log_locomotion_diagnostics)
                    .run_if(in_state(AppState::Playing)),
            );
    }
}

#[derive(Resource, Default)]
pub struct LocomotionDiagnostics {
    pub speed_sum: f32,
    pub speed_samples: u32,
    pub land_soft: u32,
    pub land_medium: u32,
    pub land_heavy: u32,
    pub log_timer: f32,
}

impl LocomotionDiagnostics {
    pub fn record_land(&mut self, fall_speed: f32, tuning: &LocomotionTuning) {
        if fall_speed < tuning.soft_land_max_fall {
            self.land_soft += 1;
        } else if fall_speed < tuning.heavy_land_speed {
            self.land_medium += 1;
        } else {
            self.land_heavy += 1;
        }
    }

    pub fn avg_speed(&self) -> f32 {
        if self.speed_samples == 0 {
            0.0
        } else {
            self.speed_sum / self.speed_samples as f32
        }
    }

    pub fn reset_window(&mut self) {
        self.speed_sum = 0.0;
        self.speed_samples = 0;
    }
}

const LOG_INTERVAL_SECS: f32 = 5.0;

fn sample_locomotion_speed(
    time: Res<Time>,
    mut diag: ResMut<LocomotionDiagnostics>,
    players: Query<&LinearVelocity, With<Player>>,
) {
    let Ok(velocity) = players.single() else {
        return;
    };
    let speed_h = Vec2::new(velocity.x, velocity.z).length();
    diag.speed_sum += speed_h;
    diag.speed_samples += 1;
    diag.log_timer += time.delta_secs();
}

fn log_locomotion_diagnostics(mut diag: ResMut<LocomotionDiagnostics>) {
    if diag.log_timer < LOG_INTERVAL_SECS {
        return;
    }
    diag.log_timer = 0.0;

    let total_lands = diag.land_soft + diag.land_medium + diag.land_heavy;
    let avg = diag.avg_speed();
    if diag.speed_samples == 0 && total_lands == 0 {
        return;
    }

    if total_lands > 0 {
        let soft_pct = 100.0 * diag.land_soft as f32 / total_lands as f32;
        let med_pct = 100.0 * diag.land_medium as f32 / total_lands as f32;
        let heavy_pct = 100.0 * diag.land_heavy as f32 / total_lands as f32;
        info!(
            "[locomotion] avg_speed={avg:.2} m/s ({} samples) | lands: soft={} ({soft_pct:.0}%) medium={} ({med_pct:.0}%) heavy={} ({heavy_pct:.0}%)",
            diag.speed_samples,
            diag.land_soft,
            diag.land_medium,
            diag.land_heavy,
        );
    } else {
        info!(
            "[locomotion] avg_speed={avg:.2} m/s ({} samples)",
            diag.speed_samples
        );
    }

    diag.reset_window();
}
