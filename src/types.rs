use bevy::log::BoxedLayer;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;

pub const BTN: Color = Color::srgba(0.18, 0.20, 0.25, 0.96);
pub const BTN_SEL: Color = Color::srgba(0.22, 0.42, 0.68, 0.98);
pub const PANEL: Color = Color::srgba(0.08, 0.09, 0.12, 0.90);
pub const BORDER: Color = Color::srgba(0.24, 0.27, 0.34, 0.85);
pub const STEPS: [f32; 4] = [0.1, 0.5, 1.0, 5.0];

pub const TEMPLATES: [(&str, &str); 5] = [
    ("Spin", "ry += 90.0 * dt;"),
    (
        "Bob",
        "if !(\"y0\" in state) { state.y0 = y; }\ny = state.y0 + sin(time * 2.0) * 0.5;",
    ),
    (
        "Orbit",
        "if !(\"cx\" in state) { state.cx = x; state.cz = z; }\nx = state.cx + cos(time) * 3.0;\nz = state.cz + sin(time) * 3.0;",
    ),
    (
        "Pulse",
        "let s = 1.0 + sin(time * 4.0) * 0.3;\nsx = s;\nsy = s;\nsz = s;",
    ),
    (
        "Wander",
        "if !(\"d\" in state) { state.d = 0.0; }\nstate.d += dt;\nx += cos(state.d) * dt * 2.0;\nz += sin(state.d * 1.3) * dt * 2.0;",
    ),
];

fn default_true() -> bool {
    true
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Kind {
    Cube,
    Sphere,
    Plane,
    Light,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GizmoMode {
    Select,
    Move,
    Size,
    Rotate,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ObjectData {
    pub name: String,
    pub kind: Kind,
    pub pos: [f32; 3],
    pub euler: [f32; 3],
    pub scale: [f32; 3],
    pub color: [f32; 3],
    pub script: String,
    #[serde(default = "default_true")]
    pub can_collide: bool,
    #[serde(default = "default_true")]
    pub cast_shadow: bool,
}

#[derive(Component, Clone)]
pub struct Obj {
    pub name: String,
    pub kind: Kind,
    pub color: [f32; 3],
    pub euler: Vec3,
    pub script: String,
    pub can_collide: bool,
    pub cast_shadow: bool,
}

impl Default for Obj {
    fn default() -> Self {
        Self {
            name: "Part".to_string(),
            kind: Kind::Cube,
            color: [0.7, 0.7, 0.7],
            euler: Vec3::ZERO,
            script: String::new(),
            can_collide: true,
            cast_shadow: true,
        }
    }
}

#[derive(Component)]
pub struct PlayerRig {
    pub vy: f32,
    pub grounded: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Pos(usize),
    Rot(usize),
    Scale(usize),
    Col(usize),
}

#[derive(Component, Clone, Copy)]
pub struct Adjust(pub Field, pub f32);

#[derive(Component, Clone, Copy)]
pub enum Tool {
    Mode(GizmoMode),
    Play,
    Add(Kind),
    Delete,
    Dup,
    Save,
    Load,
    Slot,
    Output,
    ResetCam,
    Step,
    Rename,
    EditScript,
    Template,
    ClearScript,
    ListUp,
    ListDown,
    ToggleCollide,
    ToggleShadow,
}

#[derive(Component, Clone, Copy)]
pub enum PlayAct {
    Jump,
    Sprint,
    FollowCam,
}

#[derive(Clone, Copy)]
pub enum KeyAct {
    Char(char),
    Space,
    Enter,
    Back,
    Shift,
    Done,
}

#[derive(Component, Clone, Copy)]
pub struct KeyBtn(pub KeyAct);

#[derive(Component)]
pub struct RowBtn(pub Entity);

#[derive(Component)]
pub struct MainCam;

#[derive(Component)]
pub struct GizmoRoot;

#[derive(Component)]
pub struct GizmoLinear;

#[derive(Component)]
pub struct GizmoTip;

#[derive(Component)]
pub struct GizmoRing;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KeyTarget {
    Name,
    Script,
}

pub enum Action {
    Add(Kind),
    Delete,
    Duplicate,
    Play,
    Stop,
    Save,
    Load,
    ResetCam,
    Template,
    ClearScript,
}

#[derive(Resource)]
pub struct Editor {
    pub selected: Option<Entity>,
    pub mode: GizmoMode,
    pub playing: bool,
    pub player: Option<Entity>,
    pub sprint: bool,
    pub follow_cam: bool,
    pub time: f32,
    pub restore: HashMap<Entity, (Vec3, Vec3, Vec3)>,
    pub actions: Vec<Action>,
    pub counter: u32,
    pub slot: u32,
    pub step_idx: usize,
    pub list_dirty: bool,
    pub list_offset: usize,
    pub kb: Option<KeyTarget>,
    pub shift: bool,
    pub show_output: bool,
    pub tmpl: usize,
}

#[derive(Resource, Default)]
pub struct Hud {
    pub fps: f32,
}

#[derive(Resource)]
pub struct Orbit {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub target: Vec3,
}

#[derive(Resource, Default)]
pub struct ViewTouches {
    pub ids: Vec<u64>,
    pub starts: HashMap<u64, (Vec2, f32)>,
    pub tap: Option<Vec2>,
    pub manipulating: bool,
    pub joy_touch: Option<u64>,
    pub joy_center: Vec2,
    pub joy_vec: Vec2,
    pub jump_queued: bool,
}

#[derive(Resource)]
pub struct GameTarget(pub Handle<Image>);

#[derive(Resource)]
pub struct UiRefs {
    pub mode_btns: [(GizmoMode, Entity); 4],
    pub play_label: Entity,
    pub slot_label: Entity,
    pub step_label: Entity,
    pub collide_btn: Entity,
    pub collide_label: Entity,
    pub shadow_btn: Entity,
    pub shadow_label: Entity,
    pub fps_text: Entity,
    pub name_text: Entity,
    pub script_text: Entity,
    pub kb_preview: Entity,
    pub kb_panel: Entity,
    pub out_panel: Entity,
    pub out_text: Entity,
    pub list_root: Entity,
    pub play_hud: Entity,
    pub joy_knob: Entity,
    pub sprint_btn: Entity,
    pub cam_btn: Entity,
    pub values: Vec<(Field, Entity)>,
    pub key_labels: Vec<(char, Entity)>,
}

impl Default for UiRefs {
    fn default() -> Self {
        let p = Entity::PLACEHOLDER;
        Self {
            mode_btns: [
                (GizmoMode::Select, p),
                (GizmoMode::Move, p),
                (GizmoMode::Size, p),
                (GizmoMode::Rotate, p),
            ],
            play_label: p,
            slot_label: p,
            step_label: p,
            collide_btn: p,
            collide_label: p,
            shadow_btn: p,
            shadow_label: p,
            fps_text: p,
            name_text: p,
            script_text: p,
            kb_preview: p,
            kb_panel: p,
            out_panel: p,
            out_text: p,
            list_root: p,
            play_hud: p,
            joy_knob: p,
            sprint_btn: p,
            cam_btn: p,
            values: vec![],
            key_labels: vec![],
        }
    }
}

pub static LOGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn push_log(line: String) {
    if let Ok(mut l) = LOGS.lock() {
        l.push(line.chars().take(200).collect());
        let n = l.len();
        if n > 300 {
            l.drain(0..n - 300);
        }
    }
}

pub fn console_layer(_app: &mut App) -> Option<BoxedLayer> {
    None
}

pub fn euler_quat(e: Vec3) -> Quat {
    Quat::from_euler(EulerRot::XYZ, e.x.to_radians(), e.y.to_radians(), e.z.to_radians())
}
