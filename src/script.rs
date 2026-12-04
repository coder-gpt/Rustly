use bevy::prelude::*;
use rhai::{Dynamic, Engine, Scope, AST};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::types::{euler_quat, push_log, Editor, Obj};

pub struct ScriptInst {
    pub ast: AST,
    pub scope: Scope<'static>,
    pub base: usize,
}

#[derive(Resource)]
pub struct Scripts {
    pub engine: Engine,
    pub instances: HashMap<Entity, ScriptInst>,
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
        Self {
            engine,
            instances: HashMap::new(),
        }
    }
}

pub fn new_scope(t: &Transform, o: &Obj) -> Scope<'static> {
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

pub fn run_scripts(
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
        let Some(inst) = instances.get_mut(&e) else {
            continue;
        };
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
                t.translation = Vec3::new(
                    g("x", t.translation.x),
                    g("y", t.translation.y),
                    g("z", t.translation.z),
                );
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
