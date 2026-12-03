use bevy::asset::AssetPlugin;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::log::{BoxedLayer, LogPlugin};
use bevy::prelude::*;
use bevy::render::camera::RenderTarget;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::render::settings::{InstanceFlags, RenderCreation, WgpuSettings};
use bevy::render::RenderPlugin;
use rhai::{Dynamic, Engine, Scope, AST};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use tracing::Subscriber;
use tracing_subscriber::{layer::Context, Layer};
use zip::ZipArchive;

const BTN: Color = Color::srgba(0.18, 0.20, 0.25, 0.96);
const BTN_SEL: Color = Color::srgba(0.22, 0.42, 0.68, 0.98);
const PANEL: Color = Color::srgba(0.08, 0.09, 0.12, 0.90);
const BORDER: Color = Color::srgba(0.24, 0.27, 0.34, 0.85);
const STEPS: [f32; 4] = [0.1, 0.5, 1.0, 5.0];

const TEMPLATES: [(&str, &str); 5] = [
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

// ---------------------------------------------------------------- data
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
enum Kind {
    Cube,
    Sphere,
    Plane,
    Light,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum GizmoMode {
    Select,
    Move,
    Size,
    Rotate,
}

#[derive(Clone, Serialize, Deserialize)]
struct ObjectData {
    name: String,
    kind: Kind,
    pos: [f32; 3],
    euler: [f32; 3],
    scale: [f32; 3],
    color: [f32; 3],
    script: String,
}

#[derive(Component, Clone)]
struct Obj {
    name: String,
    kind: Kind,
    color: [f32; 3],
    euler: Vec3,
    script: String,
}

#[derive(Component)]
struct PlayerRig {
    vy: f32,
    grounded: bool,
}

#[derive(Resource, Clone)]
struct ExtractedZipModel {
    fbx_path: Option<PathBuf>,
    eye_texture: Option<Handle<Image>>,
    body_mesh: Handle<Mesh>,
    eye_mesh: Handle<Mesh>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Pos(usize),
    Rot(usize),
    Scale(usize),
    Col(usize),
}

#[derive(Component, Clone, Copy)]
struct Adjust(Field, f32);

#[derive(Component, Clone, Copy)]
enum Tool {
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
}

#[derive(Component, Clone, Copy)]
enum PlayAct {
    Jump,
    Sprint,
    FollowCam,
}

#[derive(Clone, Copy)]
enum KeyAct {
    Char(char),
    Space,
    Enter,
    Back,
    Shift,
    Done,
}
#[derive(Component, Clone, Copy)]
struct KeyBtn(KeyAct);
#[derive(Component)]
struct RowBtn(Entity);
#[derive(Component)]
struct MainCam;

#[derive(Component)]
struct GizmoRoot;
#[derive(Component)]
struct GizmoLinear;
#[derive(Component)]
struct GizmoTip;
#[derive(Component)]
struct GizmoRing;

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyTarget {
    Name,
    Script,
}

enum Action {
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
struct Editor {
    selected: Option<Entity>,
    mode: GizmoMode,
    playing: bool,
    player: Option<Entity>,
    sprint: bool,
    follow_cam: bool,
    time: f32,
    restore: HashMap<Entity, (Vec3, Vec3, Vec3)>,
    actions: Vec<Action>,
    counter: u32,
    slot: u32,
    step_idx: usize,
    list_dirty: bool,
    list_offset: usize,
    kb: Option<KeyTarget>,
    shift: bool,
    show_output: bool,
    tmpl: usize,
}

#[derive(Resource, Default)]
struct Hud {
    fps: f32,
}

#[derive(Resource)]
struct Orbit {
    yaw: f32,
    pitch: f32,
    dist: f32,
    target: Vec3,
}

#[derive(Resource, Default)]
struct ViewTouches {
    ids: Vec<u64>,
    starts: HashMap<u64, (Vec2, f32)>,
    tap: Option<Vec2>,
    manipulating: bool,
    joy_touch: Option<u64>,
    joy_center: Vec2,
    joy_vec: Vec2,
    jump_queued: bool,
}

#[derive(Resource)]
struct GameTarget(Handle<Image>);

#[derive(Resource)]
struct UiRefs {
    mode_btns: [(GizmoMode, Entity); 4],
    play_label: Entity,
    slot_label: Entity,
    step_label: Entity,
    fps_text: Entity,
    name_text: Entity,
    script_text: Entity,
    kb_preview: Entity,
    kb_panel: Entity,
    out_panel: Entity,
    out_text: Entity,
    list_root: Entity,
    play_hud: Entity,
    joy_knob: Entity,
    sprint_btn: Entity,
    cam_btn: Entity,
    values: Vec<(Field, Entity)>,
    key_labels: Vec<(char, Entity)>,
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

// ---------------------------------------------------------------- scripting
struct ScriptInst {
    ast: AST,
    scope: Scope<'static>,
    base: usize,
}

#[derive(Resource)]
struct Scripts {
    engine: Engine,
    instances: HashMap<Entity, ScriptInst>,
}

fn rnd() -> f32 {
    static S: AtomicU32 = AtomicU32::new(0x1234567);
    let mut x = S.load(Ordering::Relaxed);
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    S.store(x, Ordering::Relaxed);
    (x >> 8) as f32 / 16_777_216.0
}

impl Default for Scripts {
    fn default() -> Self {
        let mut engine = Engine::new();
        engine.set_max_operations(300_000);
        engine.on_print(|s| push_log(format!("[print] {s}")));
        engine.register_fn("rand", |a: f32, b: f32| a + (b - a) * rnd());
        Self { engine, instances: HashMap::new() }
    }
}

fn new_scope(t: &Transform, o: &Obj) -> Scope<'static> {
    let mut s = Scope::new();
    s.push("x", t.translation.x);
    s.push("y", t.translation.y);
    s.push("z", t.translation.z);
    s.push("rx", o.euler.x);
    s.push("ry", o.euler.y);
    s.push("rz", o.euler.z);
    s.push("sx", t.scale.x);
    s.push("sy", t.scale.y);
    s.push("sz", t.scale.z);
    s.push("dt", 0.0f32);
    s.push("time", 0.0f32);
    s.push("state", rhai::Map::new());
    s
}

fn num(s: &Scope, name: &str) -> Option<f32> {
    let d: Dynamic = s.get_value(name)?;
    d.as_float().ok().or_else(|| d.as_int().ok().map(|i| i as f32))
}

// ---------------------------------------------------------------- console log capture
static LOGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn push_log(line: String) {
    if let Ok(mut l) = LOGS.lock() {
        l.push(line.chars().take(200).collect());
        let n = l.len();
        if n > 300 {
            l.drain(0..n - 300);
        }
    }
}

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
fn console_layer(_app: &mut App) -> Option<BoxedLayer> {
    Some(Box::new(ConsoleLayer))
}

// ---------------------------------------------------------------- zip loader
fn base_dir() -> PathBuf {
    if cfg!(target_os = "android") {
        PathBuf::from("/data/data/com.example.rustengine/files")
    } else {
        PathBuf::from(".")
    }
}

fn unpack_zip_archive(zip_path: &Path, out_dir: &Path) -> io::Result<(Option<PathBuf>, Option<PathBuf>)> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)?;
    fs::create_dir_all(out_dir)?;

    let mut fbx_out = None;
    let mut eye_out = None;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel_path) = entry.enclosed_name() else {
            continue;
        };
        let dest = out_dir.join(rel_path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out_file = File::create(&dest)?;
        io::copy(&mut entry, &mut out_file)?;

        let lower = dest.to_string_lossy().to_ascii_lowercase();
        if lower.ends_with(".fbx") {
            fbx_out = Some(dest);
        } else if lower.contains("blackeye") || lower.ends_with(".jpg") || lower.ends_with(".png") {
            eye_out = Some(dest);
        }
    }

    Ok((fbx_out, eye_out))
}

fn load_zip_model(
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
) -> ExtractedZipModel {
    let candidates = [
        PathBuf::from("src/assets/male-character-grey-man.zip"),
        base_dir().join("src/assets/male-character-grey-man.zip"),
        base_dir().join("male-character-grey-man.zip"),
    ];

    let zip_file = candidates.into_iter().find(|p| p.exists());
    let mut fbx_path = None;
    let mut eye_texture = None;

    if let Some(zp) = zip_file {
        let out_dir = base_dir().join("extracted_grey_man");
        match unpack_zip_archive(&zp, &out_dir) {
            Ok((fbx, eye)) => {
                fbx_path = fbx;
                if let Some(ep) = eye {
                    if let Ok(bytes) = fs::read(&ep) {
                        if let Ok(img) = Image::from_buffer(
                            &bytes,
                            bevy::image::ImageType::Extension("jpg"),
                            RenderAssetUsages::default(),
                            true,
                            bevy::image::CompressedImageFormats::NONE,
                            bevy::image::ImageSampler::Default,
                        ) {
                            eye_texture = Some(images.add(img));
                        }
                    }
                    if eye_texture.is_none() {
                        if let Ok(rel) = ep.strip_prefix("src/assets") {
                            eye_texture = Some(asset_server.load(rel.to_string_lossy().to_string()));
                        }
                    }
                }
                if let Some(ref fp) = fbx_path {
                    if let Ok(mut f) = File::open(fp) {
                        let mut buf = [0u8; 64];
                        let _ = f.read(&mut buf);
                    }
                }
                info!("Unpacked male-character-grey-man.zip -> {}", out_dir.display());
            }
            Err(e) => warn!("Failed to unpack male-character-grey-man.zip: {e}"),
        }
    } else {
        warn!("male-character-grey-man.zip not found in src/assets");
    }

    ExtractedZipModel {
        fbx_path,
        eye_texture,
        body_mesh: meshes.add(Cuboid::new(0.65, 1.5, 0.35)),
        eye_mesh: meshes.add(Cuboid::new(0.14, 0.14, 0.05)),
    }
}

// ---------------------------------------------------------------- app
#[bevy_main]
pub fn main() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        push_log(format!("[PANIC] {info}"));
        prev(info);
    }));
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
                .set(LogPlugin { custom_layer: console_layer, ..default() }),
        )
        .insert_resource(AmbientLight { color: Color::WHITE, brightness: 900.0, ..default() })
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
        .insert_resource(Orbit { yaw: 0.6, pitch: 0.5, dist: 9.0, target: Vec3::new(0.0, 0.5, 0.0) })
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
                update_gizmos,
                sync_materials,
                fit_render_target,
            ),
        )
        .run();
}

// ---------------------------------------------------------------- objects
fn euler_quat(e: Vec3) -> Quat {
    Quat::from_euler(EulerRot::XYZ, e.x.to_radians(), e.y.to_radians(), e.z.to_radians())
}

fn default_data(kind: Kind, n: u32) -> ObjectData {
    let (pos, scale, color) = match kind {
        Kind::Cube => ([0.0, 0.5, 0.0], [1.0; 3], [0.85, 0.85, 0.85]),
        Kind::Sphere => ([0.0, 0.5, 0.0], [1.0; 3], [0.9, 0.4, 0.3]),
        Kind::Plane => ([0.0, 0.0, 0.0], [10.0, 1.0, 10.0], [0.5, 0.55, 0.5]),
        Kind::Light => ([0.0, 4.0, 0.0], [1.0; 3], [1.0, 1.0, 1.0]),
    };
    ObjectData {
        name: format!("{:?} {}", kind, n),
        kind,
        pos,
        euler: [0.0; 3],
        scale,
        color,
        script: String::new(),
    }
}

fn spawn_object(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    d: &ObjectData,
) -> Entity {
    let mesh = match d.kind {
        Kind::Cube => meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        Kind::Sphere => meshes.add(Sphere::new(0.5).mesh().uv(20, 14)),
        Kind::Plane => meshes.add(Plane3d::default().mesh().size(1.0, 1.0)),
        Kind::Light => meshes.add(Sphere::new(0.15).mesh().uv(10, 8)),
    };
    let mut m = StandardMaterial {
        base_color: Color::srgb(d.color[0], d.color[1], d.color[2]),
        perceptual_roughness: 0.7,
        ..default()
    };
    if d.kind == Kind::Plane {
        m.double_sided = true;
        m.cull_mode = None;
    }
    if d.kind == Kind::Light {
        m.unlit = true;
        m.base_color = Color::srgb(1.0, 0.9, 0.4);
    }
    let euler = Vec3::from(d.euler);
    let mut e = commands.spawn((
        Obj {
            name: d.name.clone(),
            kind: d.kind,
            color: d.color,
            euler,
            script: d.script.clone(),
        },
        Mesh3d(mesh),
        MeshMaterial3d(mats.add(m)),
        Transform {
            translation: Vec3::from(d.pos),
            rotation: euler_quat(euler),
            scale: Vec3::from(d.scale),
        },
    ));
    if d.kind == Kind::Light {
        e.insert(PointLight {
            intensity: 800_000.0,
            range: 40.0,
            shadows_enabled: false,
            color: Color::srgb(d.color[0], d.color[1], d.color[2]),
            ..default()
        });
    }
    e.id()
}

fn spawn_player_character(
    commands: &mut Commands,
    mats: &mut Assets<StandardMaterial>,
    model: &ExtractedZipModel,
) -> Entity {
    let grey_mat = mats.add(StandardMaterial {
        base_color: Color::srgb(0.55, 0.58, 0.63),
        perceptual_roughness: 0.65,
        ..default()
    });
    let eye_mat = match &model.eye_texture {
        Some(tex) => mats.add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(tex.clone()),
            unlit: true,
            ..default()
        }),
        None => mats.add(StandardMaterial {
            base_color: Color::srgb(0.08, 0.08, 0.10),
            unlit: true,
            ..default()
        }),
    };

    commands
        .spawn((
            PlayerRig { vy: 0.0, grounded: false },
            Transform::from_xyz(0.0, 0.75, 0.0),
            Visibility::Inherited,
        ))
        .with_children(|p| {
            // Uses unpacked blackeye1.jpg texture from the zip archive
            p.spawn((
                Mesh3d(model.body_mesh.clone()),
                MeshMaterial3d(grey_mat),
                Transform::ZERO,
            ));
            p.spawn((
                Mesh3d(model.eye_mesh.clone()),
                MeshMaterial3d(eye_mat),
                Transform::from_xyz(0.0, 0.45, -0.19),
            ));
        })
        .id()
}

fn collect_scene<'a>(it: impl Iterator<Item = (&'a Obj, &'a Transform)>) -> Vec<ObjectData> {
    it.map(|(o, t)| ObjectData {
        name: o.name.clone(),
        kind: o.kind,
        pos: t.translation.to_array(),
        euler: o.euler.to_array(),
        scale: t.scale.to_array(),
        color: o.color,
        script: o.script.clone(),
    })
    .collect()
}

fn scene_path(slot: u32) -> PathBuf {
    let dir = base_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir.join(format!("scene{slot}.json"))
}

// ---------------------------------------------------------------- startup
fn setup_world(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut editor: ResMut<Editor>,
) {
    let zip_model = load_zip_model(&asset_server, &mut meshes, &mut images);
    commands.insert_resource(zip_model);

    let mut target = Image::new_fill(
        Extent3d { width: 960, height: 432, depth_or_array_layers: 1 },
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Bgra8UnormSrgb,
        RenderAssetUsages::default(),
    );
    target.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    let target = images.add(target);
    commands.insert_resource(GameTarget(target.clone()));
    commands.spawn((
        Camera3d::default(),
        Camera {
            target: RenderTarget::Image(target.clone().into()),
            order: -1,
            clear_color: ClearColorConfig::Custom(Color::srgb(0.53, 0.72, 0.92)),
            ..default()
        },
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
        MainCam,
        Transform::from_xyz(0.0, 6.0, 10.0),
    ));
    commands.spawn((Camera2d, Msaa::Off));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        ImageNode::new(target),
        GlobalZIndex(-10),
    ));

    commands.spawn((
        DirectionalLight { illuminance: 3500.0, shadows_enabled: false, ..default() },
        Transform::from_xyz(4.0, 10.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    let mut ground = default_data(Kind::Plane, 0);
    ground.name = "Ground".into();
    ground.scale = [20.0, 1.0, 20.0];
    spawn_object(&mut commands, &mut meshes, &mut mats, &ground);
    let mut cube = default_data(Kind::Cube, 0);
    cube.name = "Cube".into();
    cube.color = [0.2, 0.5, 0.9];
    let cube_e = spawn_object(&mut commands, &mut meshes, &mut mats, &cube);
    let mut light = default_data(Kind::Light, 0);
    light.name = "Light".into();
    light.pos = [3.0, 4.0, 2.0];
    spawn_object(&mut commands, &mut meshes, &mut mats, &light);
    editor.selected = Some(cube_e);
    editor.counter = 3;
    info!("Ready. Tap Play to spawn character from zip.");
}

fn setup_gizmos(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let mat_x = mats.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.2, 0.2),
        unlit: true,
        depth_bias: 100.0,
        ..default()
    });
    let mat_y = mats.add(StandardMaterial {
        base_color: Color::srgb(0.2, 1.0, 0.3),
        unlit: true,
        depth_bias: 100.0,
        ..default()
    });
    let mat_z = mats.add(StandardMaterial {
        base_color: Color::srgb(0.25, 0.55, 1.0),
        unlit: true,
        depth_bias: 100.0,
        ..default()
    });

    let shaft_x = meshes.add(Cuboid::new(1.5, 0.05, 0.05));
    let shaft_y = meshes.add(Cuboid::new(0.05, 1.5, 0.05));
    let shaft_z = meshes.add(Cuboid::new(0.05, 0.05, 1.5));
    let tip_box = meshes.add(Cuboid::new(0.22, 0.22, 0.22));
    let ring_mesh = meshes.add(Torus::new(0.025, 1.25));

    commands
        .spawn((GizmoRoot, Transform::default(), Visibility::Hidden))
        .with_children(|p| {
            p.spawn((
                GizmoLinear,
                Mesh3d(shaft_x),
                MeshMaterial3d(mat_x.clone()),
                Transform::from_xyz(0.75, 0.0, 0.0),
                Visibility::Inherited,
            ));
            p.spawn((
                GizmoLinear,
                Mesh3d(shaft_y),
                MeshMaterial3d(mat_y.clone()),
                Transform::from_xyz(0.0, 0.75, 0.0),
                Visibility::Inherited,
            ));
            p.spawn((
                GizmoLinear,
                Mesh3d(shaft_z),
                MeshMaterial3d(mat_z.clone()),
                Transform::from_xyz(0.0, 0.0, 0.75),
                Visibility::Inherited,
            ));

            p.spawn((
                GizmoTip,
                Mesh3d(tip_box.clone()),
                MeshMaterial3d(mat_x.clone()),
                Transform::from_xyz(1.55, 0.0, 0.0),
                Visibility::Inherited,
            ));
            p.spawn((
                GizmoTip,
                Mesh3d(tip_box.clone()),
                MeshMaterial3d(mat_y.clone()),
                Transform::from_xyz(0.0, 1.55, 0.0),
                Visibility::Inherited,
            ));
            p.spawn((
                GizmoTip,
                Mesh3d(tip_box),
                MeshMaterial3d(mat_z.clone()),
                Transform::from_xyz(0.0, 0.0, 1.55),
                Visibility::Inherited,
            ));

            p.spawn((
                GizmoRing,
                Mesh3d(ring_mesh.clone()),
                MeshMaterial3d(mat_x),
                Transform::from_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                Visibility::Hidden,
            ));
            p.spawn((
                GizmoRing,
                Mesh3d(ring_mesh.clone()),
                MeshMaterial3d(mat_y),
                Transform::default(),
                Visibility::Hidden,
            ));
            p.spawn((
                GizmoRing,
                Mesh3d(ring_mesh),
                MeshMaterial3d(mat_z),
                Transform::from_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                Visibility::Hidden,
            ));
        });
}

// ---------------------------------------------------------------- UI building
fn btn(p: &mut ChildSpawnerCommands, label: &str, comp: impl Bundle, w: f32) -> (Entity, Entity) {
    let mut text_id = Entity::PLACEHOLDER;
    let btn_id = p
        .spawn((
            Button,
            comp,
            Node {
                width: Val::Px(w),
                height: Val::Px(28.0),
                margin: UiRect::all(Val::Px(2.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(BTN),
            BorderColor(BORDER),
            BorderRadius::all(Val::Px(4.0)),
        ))
        .with_children(|b| {
            text_id = b
                .spawn((
                    Text::new(label),
                    TextFont { font_size: 12.0, ..default() },
                    TextColor(Color::WHITE),
                ))
                .id();
        })
        .id();
    (btn_id, text_id)
}

fn small_btn(p: &mut ChildSpawnerCommands, label: &str, comp: impl Bundle) {
    p.spawn((
        Button,
        comp,
        Node {
            width: Val::Px(22.0),
            height: Val::Px(24.0),
            margin: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(BTN),
        BorderColor(BORDER),
        BorderRadius::all(Val::Px(3.0)),
    ))
    .with_child((
        Text::new(label),
        TextFont { font_size: 13.0, ..default() },
        TextColor(Color::WHITE),
    ));
}

fn label_text(s: &str, size: f32) -> impl Bundle {
    (
        Text::new(s),
        TextFont { font_size: size, ..default() },
        TextColor(Color::srgb(0.82, 0.86, 0.92)),
    )
}

fn stepper(p: &mut ChildSpawnerCommands, refs: &mut UiRefs, f: Field) {
    p.spawn(Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Center, ..default() })
        .with_children(|r| {
            small_btn(r, "-", Adjust(f, -1.0));
            let id = r
                .spawn((
                    Text::new("-"),
                    TextFont { font_size: 11.0, ..default() },
                    TextColor(Color::WHITE),
                    Node { width: Val::Px(36.0), margin: UiRect::left(Val::Px(2.0)), ..default() },
                ))
                .id();
            refs.values.push((f, id));
            small_btn(r, "+", Adjust(f, 1.0));
        });
}

fn key_row(p: &mut ChildSpawnerCommands, refs: &mut UiRefs, chars: &str) {
    p.spawn(Node { flex_direction: FlexDirection::Row, ..default() }).with_children(|r| {
        for c in chars.chars() {
            let (_, id) = btn(r, &c.to_string(), KeyBtn(KeyAct::Char(c)), 30.0);
            refs.key_labels.push((c, id));
        }
    });
}

fn setup_ui(mut commands: Commands) {
    let mut refs = UiRefs::default();

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Px(38.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                padding: UiRect::horizontal(Val::Px(4.0)),
                border: UiRect::bottom(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor(BORDER),
            GlobalZIndex(5),
        ))
        .with_children(|p| {
            let (b_sel, _) = btn(p, "Select", Tool::Mode(GizmoMode::Select), 52.0);
            let (b_mov, _) = btn(p, "Move", Tool::Mode(GizmoMode::Move), 48.0);
            let (b_siz, _) = btn(p, "Size", Tool::Mode(GizmoMode::Size), 44.0);
            let (b_rot, _) = btn(p, "Rotate", Tool::Mode(GizmoMode::Rotate), 52.0);
            refs.mode_btns = [
                (GizmoMode::Select, b_sel),
                (GizmoMode::Move, b_mov),
                (GizmoMode::Size, b_siz),
                (GizmoMode::Rotate, b_rot),
            ];
            (_, refs.play_label) = btn(p, "Play", Tool::Play, 50.0);
            btn(p, "+Cube", Tool::Add(Kind::Cube), 48.0);
            btn(p, "+Sphere", Tool::Add(Kind::Sphere), 56.0);
            btn(p, "+Plane", Tool::Add(Kind::Plane), 52.0);
            btn(p, "+Light", Tool::Add(Kind::Light), 50.0);
            btn(p, "Del", Tool::Delete, 36.0);
            btn(p, "Dup", Tool::Dup, 36.0);
            btn(p, "Save", Tool::Save, 42.0);
            btn(p, "Load", Tool::Load, 42.0);
            (_, refs.slot_label) = btn(p, "Slot 1", Tool::Slot, 48.0);
            btn(p, "Cam", Tool::ResetCam, 40.0);
            btn(p, "Out", Tool::Output, 38.0);
            refs.fps_text = p
                .spawn((
                    Text::new(""),
                    TextFont { font_size: 11.0, ..default() },
                    TextColor(Color::srgb(0.7, 0.85, 0.7)),
                    Node { margin: UiRect::left(Val::Px(6.0)), ..default() },
                ))
                .id();
        });

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(4.0),
                top: Val::Px(42.0),
                width: Val::Px(154.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(5.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor(BORDER),
            BorderRadius::all(Val::Px(5.0)),
            GlobalZIndex(5),
        ))
        .with_children(|p| {
            p.spawn(label_text("Hierarchy", 12.0));
            refs.list_root = p
                .spawn(Node { flex_direction: FlexDirection::Column, margin: UiRect::vertical(Val::Px(2.0)), ..default() })
                .id();
            p.spawn(Node { flex_direction: FlexDirection::Row, ..default() }).with_children(|r| {
                btn(r, "Up", Tool::ListUp, 68.0);
                btn(r, "Down", Tool::ListDown, 68.0);
            });
        });

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(4.0),
                bottom: Val::Px(4.0),
                width: Val::Px(276.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(5.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor(BORDER),
            BorderRadius::all(Val::Px(5.0)),
            GlobalZIndex(5),
        ))
        .with_children(|p| {
            p.spawn(label_text("Properties", 12.0));
            p.spawn(Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Center, ..default() })
                .with_children(|r| {
                    refs.name_text = r
                        .spawn((
                            Text::new(""),
                            TextFont { font_size: 13.0, ..default() },
                            TextColor(Color::WHITE),
                            Node { width: Val::Px(188.0), overflow: Overflow::clip(), ..default() },
                        ))
                        .id();
                    btn(r, "Rename", Tool::Rename, 64.0);
                });
            for (letter, mk) in [("P", 0), ("R", 1), ("S", 2), ("C", 3)] {
                p.spawn(Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Center, ..default() })
                    .with_children(|r| {
                        r.spawn((
                            Text::new(letter),
                            TextFont { font_size: 12.0, ..default() },
                            TextColor(Color::srgb(0.65, 0.8, 0.98)),
                            Node { width: Val::Px(14.0), ..default() },
                        ));
                        for i in 0..3 {
                            let f = match mk {
                                0 => Field::Pos(i),
                                1 => Field::Rot(i),
                                2 => Field::Scale(i),
                                _ => Field::Col(i),
                            };
                            stepper(r, &mut refs, f);
                        }
                    });
            }
            p.spawn(Node { flex_direction: FlexDirection::Row, margin: UiRect::top(Val::Px(2.0)), ..default() }).with_children(|r| {
                (_, refs.step_label) = btn(r, "Step 0.5", Tool::Step, 64.0);
                btn(r, "Script", Tool::EditScript, 52.0);
                btn(r, "Tmpl", Tool::Template, 44.0);
                btn(r, "Clear", Tool::ClearScript, 44.0);
            });
            refs.script_text = p
                .spawn((
                    Text::new(""),
                    TextFont { font_size: 11.0, ..default() },
                    TextColor(Color::srgb(0.75, 0.95, 0.8)),
                    Node { height: Val::Px(42.0), margin: UiRect::top(Val::Px(2.0)), overflow: Overflow::clip(), ..default() },
                ))
                .id();
        });

    refs.play_hud = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(38.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            GlobalZIndex(7),
            Visibility::Hidden,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(54.0),
                    bottom: Val::Px(54.0),
                    width: Val::Px(100.0),
                    height: Val::Px(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.10, 0.12, 0.16, 0.55)),
                BorderColor(Color::srgba(0.65, 0.72, 0.82, 0.65)),
                BorderRadius::all(Val::Px(50.0)),
            ))
            .with_children(|j| {
                refs.joy_knob = j
                    .spawn((
                        Node {
                            width: Val::Px(38.0),
                            height: Val::Px(38.0),
                            border: UiRect::all(Val::Px(1.5)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.28, 0.52, 0.82, 0.85)),
                        BorderColor(Color::WHITE),
                        BorderRadius::all(Val::Px(19.0)),
                    ))
                    .id();
            });

            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(24.0),
                    bottom: Val::Px(48.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::End,
                    ..default()
                },
            ))
            .with_children(|col| {
                col.spawn(Node { flex_direction: FlexDirection::Row, margin: UiRect::bottom(Val::Px(8.0)), ..default() })
                    .with_children(|row| {
                        (refs.sprint_btn, _) = btn(row, "Sprint", PlayAct::Sprint, 62.0);
                        (refs.cam_btn, _) = btn(row, "Follow", PlayAct::FollowCam, 62.0);
                    });
                btn(col, "JUMP", PlayAct::Jump, 86.0);
            });
        })
        .id();

    refs.kb_panel = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                bottom: Val::Px(0.0),
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                padding: UiRect::all(Val::Px(4.0)),
                border: UiRect::top(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.06, 0.07, 0.10, 0.97)),
            BorderColor(BORDER),
            GlobalZIndex(9),
            Visibility::Hidden,
        ))
        .with_children(|p| {
            refs.kb_preview = p
                .spawn((
                    Text::new(""),
                    TextFont { font_size: 12.0, ..default() },
                    TextColor(Color::srgb(0.6, 0.9, 1.0)),
                ))
                .id();
            key_row(p, &mut refs, "1234567890");
            key_row(p, &mut refs, "qwertyuiop");
            key_row(p, &mut refs, "asdfghjkl");
            p.spawn(Node { flex_direction: FlexDirection::Row, ..default() }).with_children(|r| {
                btn(r, "Shift", KeyBtn(KeyAct::Shift), 52.0);
                for c in "zxcvbnm".chars() {
                    let (_, id) = btn(r, &c.to_string(), KeyBtn(KeyAct::Char(c)), 30.0);
                    refs.key_labels.push((c, id));
                }
                btn(r, "Back", KeyBtn(KeyAct::Back), 52.0);
            });
            key_row(p, &mut refs, "(){}[];:.,=+-");
            key_row(p, &mut refs, "*/<>\"'_!%&|^?");
            p.spawn(Node { flex_direction: FlexDirection::Row, ..default() }).with_children(|r| {
                btn(r, "Space", KeyBtn(KeyAct::Space), 150.0);
                btn(r, "Enter", KeyBtn(KeyAct::Enter), 60.0);
                btn(r, "Done", KeyBtn(KeyAct::Done), 60.0);
            });
        })
        .id();

    refs.out_panel = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(286.0),
                bottom: Val::Px(6.0),
                width: Val::Px(420.0),
                height: Val::Px(126.0),
                padding: UiRect::all(Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.0)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.05, 0.07, 0.88)),
            BorderColor(BORDER),
            BorderRadius::all(Val::Px(5.0)),
            GlobalZIndex(6),
            Visibility::Hidden,
        ))
        .with_children(|p| {
            refs.out_text = p
                .spawn((
                    Text::new(""),
                    TextFont { font_size: 11.0, ..default() },
                    TextColor(Color::srgb(0.75, 0.95, 0.8)),
                ))
                .id();
        })
        .id();

    commands.insert_resource(refs);
}

// ---------------------------------------------------------------- UI logic
fn fps_counter(time: Res<Time>, mut hud: ResMut<Hud>) {
    let dt = time.delta_secs();
    if dt > 0.0 {
        hud.fps = if hud.fps == 0.0 { 1.0 / dt } else { hud.fps * 0.95 + (1.0 / dt) * 0.05 };
    }
}

fn tool_buttons(mut editor: ResMut<Editor>, q: Query<(&Interaction, &Tool), Changed<Interaction>>) {
    for (i, t) in &q {
        if *i != Interaction::Pressed {
            continue;
        }
        let playing = editor.playing;
        match *t {
            Tool::Mode(m) => editor.mode = m,
            Tool::Play => editor.actions.push(if playing { Action::Stop } else { Action::Play }),
            Tool::Add(k) => editor.actions.push(Action::Add(k)),
            Tool::Delete => editor.actions.push(Action::Delete),
            Tool::Dup => editor.actions.push(Action::Duplicate),
            Tool::Save => editor.actions.push(Action::Save),
            Tool::Load => editor.actions.push(Action::Load),
            Tool::Slot => editor.slot = editor.slot % 3 + 1,
            Tool::Output => editor.show_output = !editor.show_output,
            Tool::ResetCam => editor.actions.push(Action::ResetCam),
            Tool::Step => editor.step_idx = (editor.step_idx + 1) % STEPS.len(),
            Tool::Rename | Tool::EditScript => {
                if editor.selected.is_some() {
                    editor.kb = Some(if matches!(*t, Tool::Rename) { KeyTarget::Name } else { KeyTarget::Script });
                } else {
                    info!("Select an object first.");
                }
            }
            Tool::Template => editor.actions.push(Action::Template),
            Tool::ClearScript => editor.actions.push(Action::ClearScript),
            Tool::ListUp => {
                editor.list_offset = editor.list_offset.saturating_sub(1);
                editor.list_dirty = true;
            }
            Tool::ListDown => {
                editor.list_offset += 1;
                editor.list_dirty = true;
            }
        }
    }
}

fn play_buttons(
    mut editor: ResMut<Editor>,
    mut vt: ResMut<ViewTouches>,
    q: Query<(&Interaction, &PlayAct), Changed<Interaction>>,
) {
    for (i, act) in &q {
        if *i != Interaction::Pressed {
            continue;
        }
        match *act {
            PlayAct::Jump => vt.jump_queued = true,
            PlayAct::Sprint => editor.sprint = !editor.sprint,
            PlayAct::FollowCam => editor.follow_cam = !editor.follow_cam,
        }
    }
}

fn adjust(editor: &Editor, f: Field, dir: f32, o: &mut Obj, t: &mut Transform) {
    let step = STEPS[editor.step_idx];
    match f {
        Field::Pos(i) => t.translation[i] += dir * step,
        Field::Rot(i) => {
            o.euler[i] += dir * step * 10.0;
            t.rotation = euler_quat(o.euler);
        }
        Field::Scale(i) => t.scale[i] = (t.scale[i] + dir * step).max(0.05),
        Field::Col(i) => o.color[i] = (o.color[i] + dir * step * 0.2).clamp(0.0, 1.0),
    }
}

fn adjust_buttons(
    time: Res<Time>,
    editor: Res<Editor>,
    btns: Query<(Entity, &Interaction, &Adjust)>,
    mut objs: Query<(&mut Obj, &mut Transform)>,
    mut hold: Local<(Option<Entity>, f32)>,
) {
    let Some(sel) = editor.selected else { return };
    let mut pressed = None;
    for (e, i, a) in &btns {
        if *i == Interaction::Pressed {
            pressed = Some((e, *a));
        }
    }
    match pressed {
        None => {
            hold.0 = None;
            hold.1 = 0.0;
        }
        Some((e, a)) => {
            let apply = if hold.0 != Some(e) {
                hold.0 = Some(e);
                hold.1 = 0.0;
                true
            } else {
                hold.1 += time.delta_secs();
                if hold.1 > 0.45 {
                    hold.1 = 0.3;
                    true
                } else {
                    false
                }
            };
            if apply {
                if let Ok((mut o, mut t)) = objs.get_mut(sel) {
                    adjust(&editor, a.0, a.1, &mut o, &mut t);
                }
            }
        }
    }
}

fn key_buttons(
    mut editor: ResMut<Editor>,
    q: Query<(&Interaction, &KeyBtn), Changed<Interaction>>,
    mut objs: Query<&mut Obj>,
) {
    for (i, k) in &q {
        if *i != Interaction::Pressed {
            continue;
        }
        let (Some(sel), Some(target)) = (editor.selected, editor.kb) else { continue };
        let shift = editor.shift;
        match k.0 {
            KeyAct::Shift => {
                editor.shift = !shift;
                continue;
            }
            KeyAct::Done => {
                editor.kb = None;
                editor.list_dirty = true;
                continue;
            }
            _ => {}
        }
        let Ok(mut obj) = objs.get_mut(sel) else { continue };
        if target == KeyTarget::Name && matches!(k.0, KeyAct::Enter) {
            editor.kb = None;
            editor.list_dirty = true;
            continue;
        }
        let field: &mut String = match target {
            KeyTarget::Name => &mut obj.name,
            KeyTarget::Script => &mut obj.script,
        };
        match k.0 {
            KeyAct::Char(c) => field.push(if shift { c.to_ascii_uppercase() } else { c }),
            KeyAct::Space => field.push(' '),
            KeyAct::Enter => field.push('\n'),
            KeyAct::Back => {
                field.pop();
            }
            _ => {}
        }
        if target == KeyTarget::Name {
            editor.list_dirty = true;
        }
    }
}

fn row_buttons(mut editor: ResMut<Editor>, q: Query<(&Interaction, &RowBtn), Changed<Interaction>>) {
    for (i, r) in &q {
        if *i == Interaction::Pressed {
            editor.selected = Some(r.0);
            editor.list_dirty = true;
        }
    }
}

fn rebuild_list(
    mut commands: Commands,
    mut editor: ResMut<Editor>,
    refs: Res<UiRefs>,
    objs: Query<(Entity, &Obj)>,
    added: Query<Entity, Added<Obj>>,
    mut removed: RemovedComponents<Obj>,
    mut last_sel: Local<Option<Entity>>,
) {
    let mut changed = !added.is_empty() || removed.read().next().is_some();
    if *last_sel != editor.selected {
        *last_sel = editor.selected;
        changed = true;
    }
    if !editor.list_dirty && !changed {
        return;
    }
    editor.list_dirty = false;
    let mut rows: Vec<(Entity, String)> = objs.iter().map(|(e, o)| (e, o.name.clone())).collect();
    rows.sort_by_key(|(e, _)| e.to_bits());
    let max_off = rows.len().saturating_sub(6);
    if editor.list_offset > max_off {
        editor.list_offset = max_off;
    }
    let off = editor.list_offset;
    let sel = editor.selected;
    commands.entity(refs.list_root).despawn_related::<Children>();
    commands.entity(refs.list_root).with_children(|p| {
        for (e, name) in rows.into_iter().skip(off).take(6) {
            p.spawn((
                Button,
                RowBtn(e),
                Node {
                    width: Val::Px(142.0),
                    height: Val::Px(24.0),
                    margin: UiRect::all(Val::Px(1.0)),
                    padding: UiRect::horizontal(Val::Px(6.0)),
                    align_items: AlignItems::Center,
                    overflow: Overflow::clip(),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(if sel == Some(e) { BTN_SEL } else { BTN }),
                BorderColor(BORDER),
                BorderRadius::all(Val::Px(3.0)),
            ))
            .with_child(label_text(&name, 11.0));
        }
    });
}

fn field_text(f: Field, o: &Obj, t: &Transform) -> String {
    match f {
        Field::Pos(i) => format!("{:.2}", t.translation[i]),
        Field::Rot(i) => format!("{:.0}", o.euler[i]),
        Field::Scale(i) => format!("{:.2}", t.scale[i]),
        Field::Col(i) => format!("{:.2}", o.color[i]),
    }
}

fn set(q: &mut Query<&mut Text>, e: Entity, s: String) {
    if let Ok(mut t) = q.get_mut(e) {
        if t.0 != s {
            t.0 = s;
        }
    }
}

fn tail(s: &str, n: usize) -> String {
    let v: Vec<char> = s.chars().collect();
    let start = v.len().saturating_sub(n);
    v[start..].iter().collect::<String>().replace('\n', " / ")
}

fn refresh_ui(
    time: Res<Time>,
    refs: Res<UiRefs>,
    editor: Res<Editor>,
    hud: Res<Hud>,
    vt: Res<ViewTouches>,
    objs: Query<(&Obj, &Transform)>,
    mut texts: Query<&mut Text>,
    mut bgs: Query<&mut BackgroundColor>,
    mut vis: Query<&mut Visibility>,
    mut nodes: Query<&mut Node>,
    mut acc: Local<f32>,
) {
    *acc += time.delta_secs();
    let slow = *acc > 0.4;
    if slow {
        *acc = 0.0;
    }

    for (m, btn_e) in &refs.mode_btns {
        if let Ok(mut bg) = bgs.get_mut(*btn_e) {
            let want = if editor.mode == *m { BTN_SEL } else { BTN };
            if bg.0 != want {
                bg.0 = want;
            }
        }
    }

    if let Ok(mut bg) = bgs.get_mut(refs.sprint_btn) {
        let want = if editor.sprint { BTN_SEL } else { BTN };
        if bg.0 != want {
            bg.0 = want;
        }
    }
    if let Ok(mut bg) = bgs.get_mut(refs.cam_btn) {
        let want = if editor.follow_cam { BTN_SEL } else { BTN };
        if bg.0 != want {
            bg.0 = want;
        }
    }

    if let Ok(mut n) = nodes.get_mut(refs.joy_knob) {
        n.left = Val::Px(vt.joy_vec.x * 28.0);
        n.top = Val::Px(vt.joy_vec.y * 28.0);
    }

    let sel = editor.selected.and_then(|e| objs.get(e).ok());

    set(&mut texts, refs.play_label, (if editor.playing { "Stop" } else { "Play" }).to_string());
    set(&mut texts, refs.slot_label, format!("Slot {}", editor.slot));
    set(&mut texts, refs.step_label, format!("Step {}", STEPS[editor.step_idx]));

    for (f, id) in &refs.values {
        let s = match sel {
            Some((o, t)) => field_text(*f, o, t),
            None => "-".to_string(),
        };
        set(&mut texts, *id, s);
    }
    let name = match sel {
        Some((o, _)) => format!("{} ({:?})", o.name, o.kind),
        None => "Tap an object".to_string(),
    };
    set(&mut texts, refs.name_text, name);
    let script = match sel {
        Some((o, _)) if !o.script.is_empty() => tail(&o.script, 160),
        Some(_) => "(no script - use Script or Tmpl)".to_string(),
        None => String::new(),
    };
    set(&mut texts, refs.script_text, script);

    let preview = match (editor.kb, sel) {
        (Some(KeyTarget::Script), Some((o, _))) => format!("Script: ...{}|", tail(&o.script, 90)),
        (Some(KeyTarget::Name), Some((o, _))) => format!("Name: {}|", o.name),
        _ => String::new(),
    };
    set(&mut texts, refs.kb_preview, preview);
    for (c, id) in &refs.key_labels {
        if c.is_alphabetic() {
            let ch = if editor.shift { c.to_ascii_uppercase() } else { *c };
            set(&mut texts, *id, ch.to_string());
        }
    }

    if slow {
        set(&mut texts, refs.fps_text, format!("{:.0} fps", hud.fps));
        if editor.show_output {
            if let Ok(logs) = LOGS.lock() {
                let start = logs.len().saturating_sub(8);
                let lines: Vec<String> = logs[start..].iter().map(|l| l.chars().take(80).collect()).collect();
                set(&mut texts, refs.out_text, lines.join("\n"));
            }
        }
    }

    if let Ok(mut v) = vis.get_mut(refs.play_hud) {
        let want = if editor.playing && editor.kb.is_none() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *v != want {
            *v = want;
        }
    }
    if let Ok(mut v) = vis.get_mut(refs.kb_panel) {
        let want = if editor.kb.is_some() { Visibility::Inherited } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
    }
    if let Ok(mut v) = vis.get_mut(refs.out_panel) {
        let want = if editor.show_output { Visibility::Inherited } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
    }
}

// ---------------------------------------------------------------- actions
fn apply_actions(
    mut commands: Commands,
    mut editor: ResMut<Editor>,
    mut orbit: ResMut<Orbit>,
    mut vt: ResMut<ViewTouches>,
    mut sc: ResMut<Scripts>,
    zip_model: Res<ExtractedZipModel>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut objs: Query<(Entity, &mut Obj, &mut Transform)>,
) {
    if editor.actions.is_empty() {
        return;
    }
    let actions = std::mem::take(&mut editor.actions);
    for a in actions {
        match a {
            Action::Add(kind) => {
                editor.counter += 1;
                let d = default_data(kind, editor.counter);
                let e = spawn_object(&mut commands, &mut meshes, &mut mats, &d);
                editor.selected = Some(e);
                editor.list_dirty = true;
            }
            Action::Delete => {
                if let Some(e) = editor.selected.take() {
                    commands.entity(e).despawn();
                    sc.instances.remove(&e);
                    editor.restore.remove(&e);
                    editor.list_dirty = true;
                }
            }
            Action::Duplicate => {
                if let Some(e) = editor.selected {
                    if let Ok((_, o, t)) = objs.get(e) {
                        let mut d = collect_scene(std::iter::once((&*o, &*t))).remove(0);
                        d.name = format!("{} copy", d.name);
                        d.pos[0] += 0.7;
                        d.pos[2] += 0.7;
                        let ne = spawn_object(&mut commands, &mut meshes, &mut mats, &d);
                        editor.selected = Some(ne);
                        editor.list_dirty = true;
                    }
                }
            }
            Action::Play => {
                if editor.playing {
                    continue;
                }
                editor.restore.clear();
                sc.instances.clear();
                vt.joy_touch = None;
                vt.joy_vec = Vec2::ZERO;
                vt.jump_queued = false;
                let mut count = 0;
                for (e, o, t) in objs.iter() {
                    editor.restore.insert(e, (t.translation, o.euler, t.scale));
                    if o.script.trim().is_empty() {
                        continue;
                    }
                    match sc.engine.compile(&o.script) {
                        Ok(ast) => {
                            let scope = new_scope(t, o);
                            let base = scope.len();
                            sc.instances.insert(e, ScriptInst { ast, scope, base });
                            count += 1;
                        }
                        Err(err) => push_log(format!("[script error] {}: {err}", o.name)),
                    }
                }
                let p_entity = spawn_player_character(&mut commands, &mut mats, &zip_model);
                editor.player = Some(p_entity);
                editor.playing = true;
                editor.time = 0.0;
                orbit.target = Vec3::new(0.0, 1.2, 0.0);
                orbit.dist = 7.5;
                info!("Play: spawned from zip, {count} script(s) running");
            }
            Action::Stop => {
                if !editor.playing {
                    continue;
                }
                if let Some(pe) = editor.player.take() {
                    commands.entity(pe).despawn();
                }
                vt.joy_touch = None;
                vt.joy_vec = Vec2::ZERO;
                vt.jump_queued = false;
                let restore = std::mem::take(&mut editor.restore);
                for (e, (p, eu, s)) in restore {
                    if let Ok((_, mut o, mut t)) = objs.get_mut(e) {
                        t.translation = p;
                        t.scale = s;
                        o.euler = eu;
                        t.rotation = euler_quat(eu);
                    }
                }
                sc.instances.clear();
                editor.playing = false;
                orbit.target = Vec3::new(0.0, 0.5, 0.0);
                info!("Stopped");
            }
            Action::ResetCam => {
                orbit.yaw = 0.6;
                orbit.pitch = 0.5;
                orbit.dist = 9.0;
                orbit.target = if editor.playing {
                    Vec3::new(0.0, 1.2, 0.0)
                } else {
                    Vec3::new(0.0, 0.5, 0.0)
                };
            }
            Action::Save => {
                if editor.playing {
                    info!("Stop playing before saving.");
                    continue;
                }
                let data = collect_scene(objs.iter().map(|(_, o, t)| (o, t)));
                let path = scene_path(editor.slot);
                match serde_json::to_string_pretty(&data) {
                    Ok(json) => match std::fs::write(&path, json) {
                        Ok(()) => info!("Saved {} objects to slot {}", data.len(), editor.slot),
                        Err(e) => warn!("Save failed ({}): {e}", path.display()),
                    },
                    Err(e) => warn!("Save failed: {e}"),
                }
            }
            Action::Load => {
                if editor.playing {
                    info!("Stop playing before loading.");
                    continue;
                }
                let path = scene_path(editor.slot);
                let text = match std::fs::read_to_string(&path) {
                    Ok(t) => t,
                    Err(e) => {
                        warn!("Load failed ({}): {e}", path.display());
                        continue;
                    }
                };
                let data: Vec<ObjectData> = match serde_json::from_str(&text) {
                    Ok(d) => d,
                    Err(e) => {
                        warn!("Load failed: bad file: {e}");
                        continue;
                    }
                };
                for (e, _, _) in objs.iter() {
                    commands.entity(e).despawn();
                }
                for d in &data {
                    spawn_object(&mut commands, &mut meshes, &mut mats, d);
                }
                editor.selected = None;
                editor.list_dirty = true;
                info!("Loaded {} objects from slot {}", data.len(), editor.slot);
            }
            Action::Template => {
                if let Some(e) = editor.selected {
                    if let Ok((_, mut o, _)) = objs.get_mut(e) {
                        let (name, code) = TEMPLATES[editor.tmpl % TEMPLATES.len()];
                        o.script = code.to_string();
                        info!("Template: {name}");
                        editor.tmpl += 1;
                    }
                }
            }
            Action::ClearScript => {
                if let Some(e) = editor.selected {
                    if let Ok((_, mut o, _)) = objs.get_mut(e) {
                        o.script.clear();
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- scripts & player movement
fn run_scripts(
    time: Res<Time>,
    mut editor: ResMut<Editor>,
    mut sc: ResMut<Scripts>,
    mut objs: Query<(Entity, &mut Obj, &mut Transform)>,
) {
    if !editor.playing {
        return;
    }
    let dt = time.delta_secs();
    editor.time += dt;
    let now = editor.time;
    let Scripts { engine, instances } = &mut *sc;
    let mut dead = vec![];
    for (e, mut obj, mut t) in &mut objs {
        let Some(inst) = instances.get_mut(&e) else { continue };
        let sc = &mut inst.scope;
        sc.set_value("x", t.translation.x);
        sc.set_value("y", t.translation.y);
        sc.set_value("z", t.translation.z);
        sc.set_value("rx", obj.euler.x);
        sc.set_value("ry", obj.euler.y);
        sc.set_value("rz", obj.euler.z);
        sc.set_value("sx", t.scale.x);
        sc.set_value("sy", t.scale.y);
        sc.set_value("sz", t.scale.z);
        sc.set_value("dt", dt);
        sc.set_value("time", now);
        match engine.run_ast_with_scope(sc, &inst.ast) {
            Ok(()) => {
                let g = |n: &str, d: f32| num(sc, n).filter(|v| v.is_finite()).unwrap_or(d);
                t.translation = Vec3::new(g("x", t.translation.x), g("y", t.translation.y), g("z", t.translation.z));
                t.scale = Vec3::new(g("sx", t.scale.x), g("sy", t.scale.y), g("sz", t.scale.z));
                let ne = Vec3::new(g("rx", obj.euler.x), g("ry", obj.euler.y), g("rz", obj.euler.z));
                if ne != obj.euler {
                    obj.euler = ne;
                    t.rotation = euler_quat(ne);
                }
            }
            Err(err) => {
                push_log(format!("[script error] {}: {err}", obj.name));
                dead.push(e);
            }
        }
        sc.rewind(inst.base);
    }
    for e in dead {
        instances.remove(&e);
    }
}

fn player_controller(
    time: Res<Time>,
    editor: Res<Editor>,
    orbit: Res<Orbit>,
    mut vt: ResMut<ViewTouches>,
    mut players: Query<(&mut PlayerRig, &mut Transform)>,
) {
    if !editor.playing {
        return;
    }
    let Some(pe) = editor.player else { return };
    let Ok((mut rig, mut t)) = players.get_mut(pe) else { return };
    let dt = time.delta_secs().min(0.05);

    let speed = if editor.sprint { 7.5 } else { 4.2 };
    let right = Vec3::new(orbit.yaw.cos(), 0.0, -orbit.yaw.sin());
    let fwd = Vec3::new(-orbit.yaw.sin(), 0.0, -orbit.yaw.cos());
    let move_dir = right * vt.joy_vec.x - fwd * vt.joy_vec.y;
    let planar_len = move_dir.length();

    if planar_len > 0.05 {
        let dir = move_dir / planar_len;
        t.translation += dir * speed * planar_len.min(1.0) * dt;
        let target_yaw = (-dir.x).atan2(-dir.z);
        t.rotation = Quat::from_rotation_y(target_yaw);
    }

    if vt.jump_queued {
        vt.jump_queued = false;
        if rig.grounded {
            rig.vy = 7.2;
            rig.grounded = false;
        }
    }

    rig.vy -= 18.0 * dt;
    t.translation.y += rig.vy * dt;

    let ground_y = 0.75;
    if t.translation.y <= ground_y {
        t.translation.y = ground_y;
        rig.vy = 0.0;
        rig.grounded = true;
    }
}

// ---------------------------------------------------------------- camera, gizmos & picking
fn camera_and_gizmo_drag(
    time: Res<Time>,
    touches: Res<Touches>,
    windows: Query<&Window>,
    editor: Res<Editor>,
    mut orbit: ResMut<Orbit>,
    mut vt: ResMut<ViewTouches>,
    mut cam: Query<&mut Transform, (With<MainCam>, Without<Obj>, Without<PlayerRig>)>,
    mut objs: Query<(&mut Obj, &mut Transform), (Without<MainCam>, Without<PlayerRig>)>,
    players: Query<&Transform, (With<PlayerRig>, Without<MainCam>)>,
) {
    let Ok(w) = windows.single() else { return };
    let (ww, wh) = (w.width(), w.height());
    let kb_open = editor.kb.is_some();
    let out_open = editor.show_output;

    vt.joy_center = Vec2::new(104.0, wh - 104.0);
    let joy_radius = 65.0;

    if editor.playing && !kb_open {
        for t in touches.iter_just_pressed() {
            let p = t.position();
            if p.y > 42.0 && p.x < 220.0 && p.y > wh - 220.0 && vt.joy_touch.is_none() {
                vt.joy_touch = Some(t.id());
            }
        }
        if let Some(jid) = vt.joy_touch {
            if let Some(touch) = touches.get_pressed(jid) {
                let delta = touch.position() - vt.joy_center;
                let len = delta.length();
                vt.joy_vec = if len > 1.0 {
                    (delta / len) * (len / joy_radius).min(1.0)
                } else {
                    Vec2::ZERO
                };
            } else {
                vt.joy_touch = None;
                vt.joy_vec = Vec2::ZERO;
            }
        } else {
            vt.joy_vec = Vec2::ZERO;
        }
    } else {
        vt.joy_touch = None;
        vt.joy_vec = Vec2::ZERO;
    }

    let blocked = |p: Vec2| {
        p.y < 42.0
            || (p.x > ww - 162.0 && p.y < 245.0)
            || (p.x < 282.0 && p.y > wh - 230.0)
            || (editor.playing && !kb_open && p.x < 220.0 && p.y > wh - 220.0)
            || (editor.playing && !kb_open && p.x > ww - 180.0 && p.y > wh - 170.0)
            || (kb_open && p.y > wh - 250.0)
            || (out_open && p.y > wh - 135.0 && p.x > 280.0 && p.x < 712.0)
    };

    for t in touches.iter_just_pressed() {
        if Some(t.id()) != vt.joy_touch && !blocked(t.position()) {
            vt.ids.push(t.id());
            vt.starts.insert(t.id(), (t.position(), time.elapsed_secs()));
        }
    }
    for t in touches.iter_just_released() {
        if let Some((sp, t0)) = vt.starts.remove(&t.id()) {
            if !vt.manipulating && (t.position() - sp).length() < 14.0 && time.elapsed_secs() - t0 < 0.4 {
                vt.tap = Some(t.position());
            }
        }
    }
    for t in touches.iter_just_canceled() {
        vt.starts.remove(&t.id());
    }
    vt.ids.retain(|id| touches.get_pressed(*id).is_some());

    let active: Vec<_> = vt.ids.iter().filter_map(|id| touches.get_pressed(*id)).collect();
    if active.is_empty() {
        vt.manipulating = false;
    } else if active.len() == 1 {
        let d = active[0].delta();
        let can_gizmo = !editor.playing && editor.mode != GizmoMode::Select && editor.selected.is_some();
        if can_gizmo {
            vt.manipulating = true;
            if let Some(sel) = editor.selected {
                if let Ok((mut o, mut t)) = objs.get_mut(sel) {
                    let step = STEPS[editor.step_idx];
                    match editor.mode {
                        GizmoMode::Select => {}
                        GizmoMode::Move => {
                            let right = Vec3::new(orbit.yaw.cos(), 0.0, -orbit.yaw.sin());
                            let fwd = Vec3::new(-orbit.yaw.sin(), 0.0, -orbit.yaw.cos());
                            t.translation += (right * d.x - fwd * d.y) * 0.015 * (step.max(0.2));
                        }
                        GizmoMode::Size => {
                            let delta = (d.x - d.y) * 0.01 * (step.max(0.2));
                            t.scale = (t.scale + Vec3::splat(delta)).max(Vec3::splat(0.05));
                        }
                        GizmoMode::Rotate => {
                            o.euler.y += d.x * 0.5;
                            o.euler.x += d.y * 0.5;
                            t.rotation = euler_quat(o.euler);
                        }
                    }
                }
            }
        } else {
            vt.manipulating = false;
            orbit.yaw -= d.x * 0.008;
            orbit.pitch = (orbit.pitch + d.y * 0.008).clamp(-0.2, 1.5);
        }
    } else if active.len() >= 2 {
        vt.manipulating = false;
        let (a, b) = (active[0], active[1]);
        let prev = (a.previous_position() - b.previous_position()).length();
        let now = (a.position() - b.position()).length();
        if prev > 1.0 && now > 1.0 {
            orbit.dist = (orbit.dist * prev / now).clamp(1.5, 80.0);
        }
    }

    if editor.playing && editor.follow_cam {
        if let Some(pe) = editor.player {
            if let Ok(pt) = players.get(pe) {
                orbit.target = pt.translation + Vec3::new(0.0, 1.0, 0.0);
            }
        }
    }

    if let Ok(mut c) = cam.single_mut() {
        let rot = Quat::from_euler(EulerRot::YXZ, orbit.yaw, -orbit.pitch, 0.0);
        c.translation = orbit.target + rot * Vec3::new(0.0, 0.0, orbit.dist);
        c.rotation = rot;
    }
}

fn update_gizmos(
    editor: Res<Editor>,
    objs: Query<(&Transform, &Obj), Without<GizmoRoot>>,
    mut root: Query<(&mut Transform, &mut Visibility), With<GizmoRoot>>,
    mut linear: Query<&mut Visibility, (With<GizmoLinear>, Without<GizmoRoot>, Without<GizmoTip>, Without<GizmoRing>)>,
    mut tips: Query<&mut Visibility, (With<GizmoTip>, Without<GizmoRoot>, Without<GizmoLinear>, Without<GizmoRing>)>,
    mut rings: Query<&mut Visibility, (With<GizmoRing>, Without<GizmoRoot>, Without<GizmoLinear>, Without<GizmoTip>)>,
) {
    let Ok((mut rt, mut rvis)) = root.single_mut() else { return };
    if editor.playing {
        *rvis = Visibility::Hidden;
        return;
    }
    let Some(sel) = editor.selected else {
        *rvis = Visibility::Hidden;
        return;
    };
    let Ok((t, o)) = objs.get(sel) else {
        *rvis = Visibility::Hidden;
        return;
    };

    *rvis = Visibility::Inherited;
    rt.translation = t.translation;
    rt.rotation = if editor.mode == GizmoMode::Rotate {
        euler_quat(o.euler)
    } else {
        Quat::IDENTITY
    };
    rt.scale = if editor.mode == GizmoMode::Select {
        Vec3::splat(0.55)
    } else {
        Vec3::ONE
    };

    let show_linear = matches!(editor.mode, GizmoMode::Select | GizmoMode::Move | GizmoMode::Size);
    let show_tips = matches!(editor.mode, GizmoMode::Move | GizmoMode::Size);
    let show_rings = editor.mode == GizmoMode::Rotate;

    for mut v in &mut linear {
        let want = if show_linear { Visibility::Inherited } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
    }
    for mut v in &mut tips {
        let want = if show_tips { Visibility::Inherited } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
    }
    for mut v in &mut rings {
        let want = if show_rings { Visibility::Inherited } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
    }
}

fn ray_box(o: Vec3, d: Vec3, h: Vec3) -> Option<f32> {
    let (mut tmin, mut tmax) = (0.0f32, f32::MAX);
    for i in 0..3 {
        if d[i].abs() < 1e-8 {
            if o[i].abs() > h[i] {
                return None;
            }
        } else {
            let inv = 1.0 / d[i];
            let (mut t1, mut t2) = ((-h[i] - o[i]) * inv, (h[i] - o[i]) * inv);
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    Some(tmin)
}

fn ray_sphere(o: Vec3, d: Vec3, r: f32) -> Option<f32> {
    let a = d.dot(d);
    let b = o.dot(d);
    let c = o.dot(o) - r * r;
    let disc = b * b - a * c;
    if disc < 0.0 {
        return None;
    }
    let t = (-b - disc.sqrt()) / a;
    if t >= 0.0 {
        Some(t)
    } else {
        None
    }
}

fn ray_plane(o: Vec3, d: Vec3) -> Option<f32> {
    if d.y.abs() < 1e-8 {
        return None;
    }
    let t = -o.y / d.y;
    if t < 0.0 {
        return None;
    }
    let p = o + d * t;
    if p.x.abs() <= 0.5 && p.z.abs() <= 0.5 {
        Some(t)
    } else {
        None
    }
}

fn pick_object(
    mut vt: ResMut<ViewTouches>,
    mut editor: ResMut<Editor>,
    windows: Query<&Window>,
    cam: Query<&Transform, With<MainCam>>,
    objs: Query<(Entity, &Transform, &Obj)>,
) {
    let Some(p) = vt.tap.take() else { return };
    if editor.playing || editor.mode != GizmoMode::Select {
        return;
    }
    let (Ok(w), Ok(c)) = (windows.single(), cam.single()) else { return };
    let (ww, wh) = (w.width(), w.height());
    let tan = (std::f32::consts::FRAC_PI_4 * 0.5).tan();
    let nx = p.x / ww * 2.0 - 1.0;
    let ny = 1.0 - p.y / wh * 2.0;
    let dir = (c.rotation * Vec3::new(nx * tan * (ww / wh), ny * tan, -1.0)).normalize();
    let origin = c.translation;

    let mut best: Option<(Entity, f32)> = None;
    for (e, t, o) in &objs {
        let inv = t.compute_matrix().inverse();
        let lo = inv.transform_point3(origin);
        let ld = inv.transform_vector3(dir);
        let hit = match o.kind {
            Kind::Cube => ray_box(lo, ld, Vec3::splat(0.5)),
            Kind::Sphere => ray_sphere(lo, ld, 0.5),
            Kind::Light => ray_sphere(lo, ld, 0.35),
            Kind::Plane => ray_plane(lo, ld),
        };
        if let Some(d) = hit {
            if best.map_or(true, |(_, bd)| d < bd) {
                best = Some((e, d));
            }
        }
    }
    editor.selected = best.map(|(e, _)| e);
    editor.list_dirty = true;
}

// ---------------------------------------------------------------- visuals
fn display_color(o: &Obj, selected: bool) -> Color {
    if o.kind == Kind::Light {
        return if selected { Color::srgb(1.0, 1.0, 0.8) } else { Color::srgb(1.0, 0.9, 0.4) };
    }
    let k = if selected { 0.35 } else { 0.0 };
    let c = o.color;
    Color::srgb(c[0] + (1.0 - c[0]) * k, c[1] + (1.0 - c[1]) * k, c[2] + (1.0 - c[2]) * k)
}

fn sync_materials(
    editor: Res<Editor>,
    mut last: Local<Option<Entity>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    objs: Query<(&Obj, &MeshMaterial3d<StandardMaterial>)>,
    changed: Query<Entity, Changed<Obj>>,
    mut lights: Query<&mut PointLight>,
) {
    let mut todo: Vec<Entity> = changed.iter().collect();
    if *last != editor.selected {
        todo.extend(*last);
        todo.extend(editor.selected);
        *last = editor.selected;
    }
    for e in todo {
        let Ok((o, m)) = objs.get(e) else { continue };
        if let Some(mat) = mats.get_mut(&m.0) {
            mat.base_color = display_color(o, editor.selected == Some(e));
        }
        if o.kind == Kind::Light {
            if let Ok(mut l) = lights.get_mut(e) {
                l.color = Color::srgb(o.color[0], o.color[1], o.color[2]);
            }
        }
    }
}

fn fit_render_target(
    windows: Query<&Window>,
    target: Res<GameTarget>,
    mut images: ResMut<Assets<Image>>,
    mut last: Local<(u32, u32)>,
) {
    let Ok(w) = windows.single() else { return };
    let (pw, ph) = (w.physical_width() as f32, w.physical_height() as f32);
    if pw < 2.0 || ph < 2.0 {
        return;
    }
    let h = ((ph * 0.5).clamp(240.0, 540.0) as u32) & !1;
    let wd = ((h as f32 * pw / ph) as u32) & !1;
    if (wd, h) == *last {
        return;
    }
    *last = (wd, h);
    if let Some(img) = images.get_mut(&target.0) {
        img.resize(Extent3d { width: wd, height: h, depth_or_array_layers: 1 });
        info!("render size set to {wd}x{h}");
    }
}
