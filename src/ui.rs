use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;

use crate::types::{
    euler_quat, Action, Adjust, Editor, Field, GizmoMode, Hud, KeyAct, KeyBtn, KeyTarget, Obj,
    PlayAct, RowBtn, Tool, UiRefs, ViewTouches, BORDER, BTN, BTN_SEL, LOGS, PANEL, STEPS,
};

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
                    TextFont {
                        font_size: 12.0,
                        ..default()
                    },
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
        TextFont {
            font_size: 13.0,
            ..default()
        },
        TextColor(Color::WHITE),
    ));
}

fn label_text(s: &str, size: f32) -> impl Bundle {
    (
        Text::new(s),
        TextFont {
            font_size: size,
            ..default()
        },
        TextColor(Color::srgb(0.82, 0.86, 0.92)),
    )
}

fn stepper(p: &mut ChildSpawnerCommands, refs: &mut UiRefs, f: Field) {
    p.spawn(Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        ..default()
    })
    .with_children(|r| {
        small_btn(r, "-", Adjust(f, -1.0));
        let id = r
            .spawn((
                Text::new("-"),
                TextFont {
                    font_size: 11.0,
                    ..default()
                },
                TextColor(Color::WHITE),
                Node {
                    width: Val::Px(36.0),
                    margin: UiRect::left(Val::Px(2.0)),
                    ..default()
                },
            ))
            .id();
        refs.values.push((f, id));
        small_btn(r, "+", Adjust(f, 1.0));
    });
}

fn key_row(p: &mut ChildSpawnerCommands, refs: &mut UiRefs, chars: &str) {
    p.spawn(Node {
        flex_direction: FlexDirection::Row,
        ..default()
    })
    .with_children(|r| {
        for c in chars.chars() {
            let (_, id) = btn(r, &c.to_string(), KeyBtn(KeyAct::Char(c)), 30.0);
            refs.key_labels.push((c, id));
        }
    });
}

pub fn setup_ui(mut commands: Commands) {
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
            btn(p, "+Cube", Tool::Add(crate::types::Kind::Cube), 48.0);
            btn(p, "+Sphere", Tool::Add(crate::types::Kind::Sphere), 56.0);
            btn(p, "+Plane", Tool::Add(crate::types::Kind::Plane), 52.0);
            btn(p, "+Light", Tool::Add(crate::types::Kind::Light), 50.0);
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
                    TextFont {
                        font_size: 11.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.7, 0.85, 0.7)),
                    Node {
                        margin: UiRect::left(Val::Px(6.0)),
                        ..default()
                    },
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
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    margin: UiRect::vertical(Val::Px(2.0)),
                    ..default()
                })
                .id();
            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                ..default()
            })
            .with_children(|r| {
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
            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|r| {
                refs.name_text = r
                    .spawn((
                        Text::new(""),
                        TextFont {
                            font_size: 13.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                        Node {
                            width: Val::Px(188.0),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                    ))
                    .id();
                btn(r, "Rename", Tool::Rename, 64.0);
            });
            for (letter, mk) in [("P", 0), ("R", 1), ("S", 2), ("C", 3)] {
                p.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|r| {
                    r.spawn((
                        Text::new(letter),
                        TextFont {
                            font_size: 12.0,
                            ..default()
                        },
                        TextColor(Color::srgb(0.65, 0.8, 0.98)),
                        Node {
                            width: Val::Px(14.0),
                            ..default()
                        },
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
            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                margin: UiRect::top(Val::Px(2.0)),
                ..default()
            })
            .with_children(|r| {
                (refs.collide_btn, refs.collide_label) =
                    btn(r, "Collide: ON", Tool::ToggleCollide, 128.0);
                (refs.shadow_btn, refs.shadow_label) =
                    btn(r, "Shadow: ON", Tool::ToggleShadow, 128.0);
            });
            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                margin: UiRect::top(Val::Px(2.0)),
                ..default()
            })
            .with_children(|r| {
                (_, refs.step_label) = btn(r, "Step 0.5", Tool::Step, 64.0);
                btn(r, "Script", Tool::EditScript, 52.0);
                btn(r, "Tmpl", Tool::Template, 44.0);
                btn(r, "Clear", Tool::ClearScript, 44.0);
            });
            refs.script_text = p
                .spawn((
                    Text::new(""),
                    TextFont {
                        font_size: 11.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.75, 0.95, 0.8)),
                    Node {
                        height: Val::Px(42.0),
                        margin: UiRect::top(Val::Px(2.0)),
                        overflow: Overflow::clip(),
                        ..default()
                    },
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

            root.spawn((Node {
                position_type: PositionType::Absolute,
                right: Val::Px(24.0),
                bottom: Val::Px(48.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::End,
                ..default()
            },))
            .with_children(|col| {
                col.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    margin: UiRect::bottom(Val::Px(8.0)),
                    ..default()
                })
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
                    TextFont {
                        font_size: 12.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.6, 0.9, 1.0)),
                ))
                .id();
            key_row(p, &mut refs, "1234567890");
            key_row(p, &mut refs, "qwertyuiop");
            key_row(p, &mut refs, "asdfghjkl");
            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                ..default()
            })
            .with_children(|r| {
                btn(r, "Shift", KeyBtn(KeyAct::Shift), 52.0);
                for c in "zxcvbnm".chars() {
                    let (_, id) = btn(r, &c.to_string(), KeyBtn(KeyAct::Char(c)), 30.0);
                    refs.key_labels.push((c, id));
                }
                btn(r, "Back", KeyBtn(KeyAct::Back), 52.0);
            });
            key_row(p, &mut refs, "(){}[];:.,=+-");
            key_row(p, &mut refs, "*/<>\"'_!%&|^?");
            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                ..default()
            })
            .with_children(|r| {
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
                    TextFont {
                        font_size: 11.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.75, 0.95, 0.8)),
                ))
                .id();
        })
        .id();

    commands.insert_resource(refs);
}

pub fn fps_counter(time: Res<Time>, mut hud: ResMut<Hud>) {
    let dt = time.delta_secs();
    if dt > 0.0 {
        hud.fps = if hud.fps == 0.0 {
            1.0 / dt
        } else {
            hud.fps * 0.95 + (1.0 / dt) * 0.05
        };
    }
}

pub fn tool_buttons(
    mut commands: Commands,
    mut editor: ResMut<Editor>,
    q: Query<(&Interaction, &Tool), Changed<Interaction>>,
    mut objs: Query<&mut Obj>,
) {
    for (i, t) in &q {
        if *i != Interaction::Pressed {
            continue;
        }
        let playing = editor.playing;
        match *t {
            Tool::Mode(m) => editor.mode = m,
            Tool::Play => editor
                .actions
                .push(if playing { Action::Stop } else { Action::Play }),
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
                    editor.kb = Some(if matches!(*t, Tool::Rename) {
                        KeyTarget::Name
                    } else {
                        KeyTarget::Script
                    });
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
            Tool::ToggleCollide => {
                if let Some(sel) = editor.selected {
                    if let Ok(mut obj) = objs.get_mut(sel) {
                        obj.can_collide = !obj.can_collide;
                    }
                }
            }
            Tool::ToggleShadow => {
                if let Some(sel) = editor.selected {
                    if let Ok(mut obj) = objs.get_mut(sel) {
                        obj.cast_shadow = !obj.cast_shadow;
                        if obj.cast_shadow {
                            commands.entity(sel).remove::<NotShadowCaster>();
                        } else {
                            commands.entity(sel).insert(NotShadowCaster);
                        }
                    }
                }
            }
        }
    }
}

pub fn play_buttons(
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

pub fn adjust_buttons(
    time: Res<Time>,
    editor: Res<Editor>,
    btns: Query<(Entity, &Interaction, &Adjust)>,
    mut objs: Query<(&mut Obj, &mut Transform)>,
    mut hold: Local<(Option<Entity>, f32)>,
) {
    let Some(sel) = editor.selected else {
        return;
    };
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

pub fn key_buttons(
    mut editor: ResMut<Editor>,
    q: Query<(&Interaction, &KeyBtn), Changed<Interaction>>,
    mut objs: Query<&mut Obj>,
) {
    for (i, k) in &q {
        if *i != Interaction::Pressed {
            continue;
        }
        let (Some(sel), Some(target)) = (editor.selected, editor.kb) else {
            continue;
        };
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
        let Ok(mut obj) = objs.get_mut(sel) else {
            continue;
        };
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

pub fn row_buttons(mut editor: ResMut<Editor>, q: Query<(&Interaction, &RowBtn), Changed<Interaction>>) {
    for (i, r) in &q {
        if *i == Interaction::Pressed {
            editor.selected = Some(r.0);
            editor.list_dirty = true;
        }
    }
}

pub fn rebuild_list(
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

pub fn refresh_ui(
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

    let (collide_txt, collide_bg) = match sel {
        Some((o, _)) if o.can_collide => ("Collide: ON".to_string(), BTN_SEL),
        Some((o, _)) if !o.can_collide => ("Collide: OFF".to_string(), BTN),
        _ => ("Collide: -".to_string(), BTN),
    };
    set(&mut texts, refs.collide_label, collide_txt);
    if let Ok(mut bg) = bgs.get_mut(refs.collide_btn) {
        if bg.0 != collide_bg {
            bg.0 = collide_bg;
        }
    }

    let (shadow_txt, shadow_bg) = match sel {
        Some((o, _)) if o.cast_shadow => ("Shadow: ON".to_string(), BTN_SEL),
        Some((o, _)) if !o.cast_shadow => ("Shadow: OFF".to_string(), BTN),
        _ => ("Shadow: -".to_string(), BTN),
    };
    set(&mut texts, refs.shadow_label, shadow_txt);
    if let Ok(mut bg) = bgs.get_mut(refs.shadow_btn) {
        if bg.0 != shadow_bg {
            bg.0 = shadow_bg;
        }
    }

    set(
        &mut texts,
        refs.play_label,
        (if editor.playing { "Stop" } else { "Play" }).to_string(),
    );
    set(&mut texts, refs.slot_label, format!("Slot {}", editor.slot));
    set(
        &mut texts,
        refs.step_label,
        format!("Step {}", STEPS[editor.step_idx]),
    );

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
            let ch = if editor.shift {
                c.to_ascii_uppercase()
            } else {
                *c
            };
            set(&mut texts, *id, ch.to_string());
        }
    }

    if slow {
        set(&mut texts, refs.fps_text, format!("{:.0} fps", hud.fps));
        if editor.show_output {
            if let Ok(logs) = LOGS.lock() {
                let start = logs.len().saturating_sub(8);
                let lines: Vec<String> = logs[start..]
                    .iter()
                    .map(|l| l.chars().take(80).collect())
                    .collect();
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
        let want = if editor.kb.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *v != want {
            *v = want;
        }
    }
    if let Ok(mut v) = vis.get_mut(refs.out_panel) {
        let want = if editor.show_output {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *v != want {
            *v = want;
        }
    }
}
