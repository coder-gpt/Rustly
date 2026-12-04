use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::camera::RenderTarget;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use std::path::PathBuf;

use crate::script::{new_scope, ScriptInst, Scripts};
use crate::types::{
    euler_quat, push_log, Action, Editor, GameTarget, GizmoLinear, GizmoMode, GizmoRing,
    GizmoRoot, GizmoTip, Kind, MainCam, Obj, ObjectData, Orbit, PlayerRig, ViewTouches,
    STEPS, TEMPLATES,
};
use crate::zip_loader::{base_dir, load_zip_model, ExtractedZipModel};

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
        can_collide: true,
        cast_shadow: true,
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
            can_collide: d.can_collide,
            cast_shadow: d.cast_shadow,
        },
        Mesh3d(mesh),
        MeshMaterial3d(mats.add(m)),
        Transform {
            translation: Vec3::from(d.pos),
            rotation: euler_quat(euler),
            scale: Vec3::from(d.scale),
        },
    ));
    if !d.cast_shadow {
        e.insert(NotShadowCaster);
    }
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
            PlayerRig {
                vy: 0.0,
                grounded: false,
            },
            Transform::from_xyz(0.0, 0.75, 0.0),
            Visibility::Inherited,
        ))
        .with_children(|p| {
            p.spawn((
                Mesh3d(model.body_mesh.clone()),
                MeshMaterial3d(grey_mat),
                Transform::default(),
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
        can_collide: o.can_collide,
        cast_shadow: o.cast_shadow,
    })
    .collect()
}

fn scene_path(slot: u32) -> PathBuf {
    let dir = base_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir.join(format!("scene{slot}.json"))
}

pub fn setup_world(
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
        Extent3d {
            width: 960,
            height: 432,
            depth_or_array_layers: 1,
        },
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
        DirectionalLight {
            illuminance: 3500.0,
            shadows_enabled: false,
            ..default()
        },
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

pub fn setup_gizmos(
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

pub fn apply_actions(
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

pub fn player_controller(
    time: Res<Time>,
    editor: Res<Editor>,
    orbit: Res<Orbit>,
    mut vt: ResMut<ViewTouches>,
    mut players: Query<(&mut PlayerRig, &mut Transform)>,
) {
    if !editor.playing {
        return;
    }
    let Some(pe) = editor.player else {
        return;
    };
    let Ok((mut rig, mut t)) = players.get_mut(pe) else {
        return;
    };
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

pub fn camera_and_gizmo_drag(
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
    let Ok(w) = windows.single() else {
        return;
    };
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
            if !vt.manipulating
                && (t.position() - sp).length() < 14.0
                && time.elapsed_secs() - t0 < 0.4
            {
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

pub fn update_gizmos(
    editor: Res<Editor>,
    objs: Query<(&Transform, &Obj), Without<GizmoRoot>>,
    mut root: Query<(&mut Transform, &mut Visibility), With<GizmoRoot>>,
    mut linear: Query<
        &mut Visibility,
        (
            With<GizmoLinear>,
            Without<GizmoRoot>,
            Without<GizmoTip>,
            Without<GizmoRing>,
        ),
    >,
    mut tips: Query<
        &mut Visibility,
        (
            With<GizmoTip>,
            Without<GizmoRoot>,
            Without<GizmoLinear>,
            Without<GizmoRing>,
        ),
    >,
    mut rings: Query<
        &mut Visibility,
        (
            With<GizmoRing>,
            Without<GizmoRoot>,
            Without<GizmoLinear>,
            Without<GizmoTip>,
        ),
    >,
) {
    let Ok((mut rt, mut rvis)) = root.single_mut() else {
        return;
    };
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

    let show_linear = matches!(
        editor.mode,
        GizmoMode::Select | GizmoMode::Move | GizmoMode::Size
    );
    let show_tips = matches!(editor.mode, GizmoMode::Move | GizmoMode::Size);
    let show_rings = editor.mode == GizmoMode::Rotate;

    for mut v in &mut linear {
        let want = if show_linear {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *v != want {
            *v = want;
        }
    }
    for mut v in &mut tips {
        let want = if show_tips {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *v != want {
            *v = want;
        }
    }
    for mut v in &mut rings {
        let want = if show_rings {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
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

pub fn pick_object(
    mut vt: ResMut<ViewTouches>,
    mut editor: ResMut<Editor>,
    windows: Query<&Window>,
    cam: Query<&Transform, With<MainCam>>,
    objs: Query<(Entity, &Transform, &Obj)>,
) {
    let Some(p) = vt.tap.take() else {
        return;
    };
    if editor.playing || editor.mode != GizmoMode::Select {
        return;
    }
    let (Ok(w), Ok(c)) = (windows.single(), cam.single()) else {
        return;
    };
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

fn display_color(o: &Obj, selected: bool) -> Color {
    if o.kind == Kind::Light {
        return if selected {
            Color::srgb(1.0, 1.0, 0.8)
        } else {
            Color::srgb(1.0, 0.9, 0.4)
        };
    }
    let k = if selected { 0.35 } else { 0.0 };
    let c = o.color;
    Color::srgb(
        c[0] + (1.0 - c[0]) * k,
        c[1] + (1.0 - c[1]) * k,
        c[2] + (1.0 - c[2]) * k,
    )
}

pub fn sync_materials(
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
        let Ok((o, m)) = objs.get(e) else {
            continue;
        };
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

pub fn fit_render_target(
    windows: Query<&Window>,
    target: Res<GameTarget>,
    mut images: ResMut<Assets<Image>>,
    mut last: Local<(u32, u32)>,
) {
    let Ok(w) = windows.single() else {
        return;
    };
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
        img.resize(Extent3d {
            width: wd,
            height: h,
            depth_or_array_layers: 1,
        });
        info!("render size set to {wd}x{h}");
    }
}
