mod script;
mod types;
mod ui;
mod world;
mod zip_loader;

use bevy::asset::AssetPlugin;
use bevy::log::{BoxedLayer, LogPlugin};
use bevy::prelude::*;
use bevy::render::settings::{InstanceFlags, RenderCreation, WgpuSettings};
use bevy::render::RenderPlugin;
use std::collections::HashMap;
use tracing::Subscriber;
use tracing_subscriber::{layer::Context, Layer};

use script::{run_scripts, Scripts};
use types::{console_layer, push_log, Editor, GizmoMode, Hud, Orbit, ViewTouches};
use ui::{
    adjust_buttons, fps_counter, key_buttons, play_buttons, rebuild_list, refresh_ui, row_buttons,
    setup_ui, tool_buttons,
};
use world::{
    apply_actions, camera_and_gizmo_drag, fit_render_target, pick_object, player_controller,
    setup_gizmos, setup_world, sync_materials, update_gizmos,
};

struct MsgVisitor(String);
impl tracing::field::Visit for MsgVisitor {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}

struct ConsoleLayer;
impl<S: Subscriber> Layer<S> for ConsoleLayer {
    fn on_event(&self, event: &tracing::Event<'_>, _ctx: Context<'_, S>) {
        let mut v = MsgVisitor(String::new());
        event.record(&mut v);
        push_log(format!("[{}] {}", event.metadata().level(), v.0));
    }
}

fn make_console_layer(_app: &mut App) -> Option<BoxedLayer> {
    Some(Box::new(ConsoleLayer))
}

#[bevy_main]
pub fn main() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        push_log(format!("[PANIC] {info}"));
        prev(info);
    }));
    let _ = console_layer;

    App::new()
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: "src/assets".into(),
                    ..default()
                })
                .set(RenderPlugin {
                    render_creation: RenderCreation::Automatic(WgpuSettings {
                        instance_flags: InstanceFlags::empty(),
                        ..default()
                    }),
                    ..default()
                })
                .set(LogPlugin {
                    custom_layer: make_console_layer,
                    ..default()
                }),
        )
        .insert_resource(AmbientLight {
            color: Color::WHITE,
            brightness: 900.0,
            ..default()
        })
        .insert_resource(Editor {
            selected: None,
            mode: GizmoMode::Select,
            playing: false,
            player: None,
            sprint: false,
            follow_cam: true,
            time: 0.0,
            restore: HashMap::new(),
            actions: vec![],
            counter: 0,
            slot: 1,
            step_idx: 1,
            list_dirty: true,
            list_offset: 0,
            kb: None,
            shift: false,
            show_output: false,
            tmpl: 0,
        })
        .insert_resource(Orbit {
            yaw: 0.6,
            pitch: 0.5,
            dist: 9.0,
            target: Vec3::new(0.0, 0.5, 0.0),
        })
        .init_resource::<Hud>()
        .init_resource::<Scripts>()
        .init_resource::<ViewTouches>()
        .add_systems(Startup, (setup_world, setup_gizmos, setup_ui))
        .add_systems(
            Update,
            (
                fps_counter,
                tool_buttons,
                play_buttons,
                adjust_buttons,
                key_buttons,
                row_buttons,
                rebuild_list,
                refresh_ui,
            ),
        )
        .add_systems(
            Update,
            (
                apply_actions,
                run_scripts,
                player_controller,
                camera_and_gizmo_drag,
                pick_object,
            ),
        )
        .add_systems(Update, (update_gizmos, sync_materials, fit_render_target))
        .run();
}
