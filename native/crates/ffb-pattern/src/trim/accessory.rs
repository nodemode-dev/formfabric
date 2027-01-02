use glam::{DVec2, DVec3};
use serde_json::{json, Value};

use super::solid::{ball, circle, disc, eased, finish_named, plate, rounded, turned, wire, Shape, Solid, SolidGroup, FINISHES};
use super::style::{geometry, param};
use crate::{Style, StyleKind};

pub const MAX_PARTS: usize = 64;
const MAX_POINTS: usize = 400;
const MAX_SIZE: f64 = 500.0;
pub const MAX_ACCESSORY_TRIANGLES: usize = 60_000;
pub const SHAPES: [&str; 8] = ["disc", "ball", "lathe", "plate", "cuboid", "ring", "loop", "wire"];

/// A ready-made accessory: its name, what family it is in, its usual width, its finish and what it fastens to.
pub struct Kind {
    pub id: &'static str,
    pub label: &'static str,
    pub family: &'static str,
    pub width: f64,
    pub finish: &'static str,
    pub fastens: &'static [&'static str],
}

const fn kind(id: &'static str, label: &'static str, family: &'static str, width: f64, finish: &'static str, fastens: &'static [&'static str]) -> Kind {
    Kind { id, label, family, width, finish, fastens }
}

pub const KINDS: [Kind; 36] = [
    kind("button_4_hole", "Four-hole button", "button", 15.0, "resin", &["buttonhole", "cord_loop"]),
    kind("button_2_hole", "Two-hole button", "button", 15.0, "resin", &["buttonhole", "cord_loop"]),
    kind("button_shank", "Shank button", "button", 18.0, "antique brass", &["buttonhole", "cord_loop"]),
    kind("button_jeans", "Jeans button", "button", 17.0, "antique brass", &["buttonhole"]),
    kind("button_pearl", "Pearl button", "button", 10.0, "pearl", &["buttonhole", "cord_loop"]),
    kind("button_leather", "Woven leather button", "button", 22.0, "leather", &["buttonhole", "cord_loop"]),
    kind("toggle", "Toggle", "button", 40.0, "horn", &["cord_loop"]),
    kind("cord_loop", "Cord loop", "clasp", 30.0, "cord", &["toggle", "button_shank", "button_pearl"]),
    kind("snap_cap", "Snap, cap half", "snap", 12.0, "nickel", &["snap_stud"]),
    kind("snap_stud", "Snap, stud half", "snap", 12.0, "nickel", &["snap_cap"]),
    kind("rivet", "Rivet", "stud", 9.0, "copper", &[]),
    kind("stud_pyramid", "Pyramid stud", "stud", 10.0, "silver", &[]),
    kind("stud_dome", "Dome stud", "stud", 9.0, "silver", &[]),
    kind("stud_spike", "Spike stud", "stud", 10.0, "silver", &[]),
    kind("crystal", "Cut crystal", "stud", 8.0, "pearl", &[]),
    kind("eyelet", "Eyelet", "ring", 12.0, "nickel", &[]),
    kind("o_ring", "Ring", "ring", 28.0, "nickel", &["snap_hook"]),
    kind("d_ring", "D-ring", "ring", 30.0, "nickel", &["snap_hook"]),
    kind("square_ring", "Square ring", "ring", 30.0, "nickel", &["snap_hook"]),
    kind("strap_slider", "Strap slider", "buckle", 32.0, "nickel", &[]),
    kind("belt_buckle", "Belt buckle with prong", "buckle", 44.0, "antique brass", &[]),
    kind("clip_socket", "Side-release buckle, socket half", "buckle", 34.0, "plastic", &["clip_plug"]),
    kind("clip_plug", "Side-release buckle, plug half", "buckle", 34.0, "plastic", &["clip_socket"]),
    kind("hook", "Hook", "clasp", 12.0, "black metal", &["eye"]),
    kind("eye", "Eye", "clasp", 10.0, "black metal", &["hook"]),
    kind("hook_plate", "Trouser hook", "clasp", 16.0, "nickel", &["hook_bar"]),
    kind("hook_bar", "Trouser hook bar", "clasp", 16.0, "nickel", &["hook_plate"]),
    kind("snap_hook", "Swivel snap hook", "clasp", 44.0, "nickel", &["d_ring", "o_ring", "square_ring"]),
    kind("magnet_clasp", "Magnetic clasp half", "clasp", 18.0, "nickel", &["magnet_clasp"]),
    kind("frog_knot", "Frog, knot half", "clasp", 36.0, "cord", &["frog_loop"]),
    kind("frog_loop", "Frog, loop half", "clasp", 36.0, "cord", &["frog_knot"]),
    kind("cord_lock", "Cord lock", "cord", 16.0, "plastic", &[]),
    kind("cord_end", "Cord end", "cord", 6.0, "gunmetal", &[]),
    kind("badge", "Round badge", "ornament", 32.0, "gold", &[]),
    kind("star", "Star", "ornament", 24.0, "silver", &[]),
    kind("heart", "Heart", "ornament", 20.0, "gold", &[]),
];

pub fn kind_named(id: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.id == id)
}

fn star(r: f64) -> Value {
    json!((0..10).map(|k| DVec2::from_angle((k as f64 * 36.0 + 90.0).to_radians()) * if k % 2 == 0 { r } else { r * 0.45 }).map(|p| [p.x, p.y]).collect::<Vec<_>>())
}

fn heart(r: f64) -> Value {
    json!((0..40)
        .map(|k| {
            let t = k as f64 / 40.0 * std::f64::consts::TAU;
            let (s, c) = t.sin_cos();
            [r * s.powi(3), r * (0.8125 * c - 0.3125 * (2.0 * t).cos() - 0.125 * (3.0 * t).cos() - 0.0625 * (4.0 * t).cos())]
        })
        .collect::<Vec<_>>())
}

/// The parts of a ready-made accessory `w` wide, in the same words a custom one is written in.
pub fn parts_of(id: &str, w: f64) -> Value {
    let w = if id == "snap_hook" { w / 2.2 } else { w };
    let r = w / 2.0;
    let k = |x: f64| x * w;
    match id {
        "button_2_hole" => json!([{"shape": "disc", "radius": r, "depth": k(0.2).clamp(1.6, 5.0), "dish": k(0.05), "holes": 2, "hole_radius": k(0.06), "spread": k(0.12)}]),
        "button_shank" => json!([
            {"shape": "lathe", "profile": [[0.0, k(0.14)], [r * 0.86, k(0.14)], [r, k(0.19)], [r * 0.98, k(0.24)], [r * 0.9, k(0.27)], [r * 0.85, k(0.255)], [r * 0.66, k(0.33)], [r * 0.34, k(0.38)], [0.0, k(0.395)]]},
            {"shape": "ring", "radius": k(0.1), "wire": k(0.03), "at": [0, 0, k(0.09)], "turn": [90, 0, 0]}
        ]),
        "button_jeans" => json!([
            {"shape": "lathe", "profile": [[0.0, 0.6], [r * 0.95, 0.6], [r, k(0.06)], [r * 0.97, k(0.11)], [r * 0.88, k(0.13)], [r * 0.82, k(0.115)], [r * 0.8, k(0.1)], [r * 0.5, k(0.13)], [0.0, k(0.14)]]},
            {"shape": "ring", "radius": r * 0.56, "wire": k(0.018), "at": [0, 0, k(0.12)]},
            {"shape": "lathe", "profile": [[0.0, 0.0], [r * 0.5, 0.0], [r * 0.5, 0.7], [0.0, 0.7]], "finish": "nickel"}
        ]),
        "button_pearl" => json!([{"shape": "ball", "radius": r, "squash": 0.72}]),
        "button_leather" => json!([
            {"shape": "ball", "radius": r, "squash": 0.34},
            {"shape": "wire", "path": [[-r * 0.8, -r * 0.3, k(0.25)], [0, -r * 0.3, k(0.35)], [r * 0.8, -r * 0.3, k(0.25)]], "wire": k(0.09), "high": k(0.035), "smooth": true},
            {"shape": "wire", "path": [[-r * 0.8, r * 0.3, k(0.25)], [0, r * 0.3, k(0.35)], [r * 0.8, r * 0.3, k(0.25)]], "wire": k(0.09), "high": k(0.035), "smooth": true},
            {"shape": "wire", "path": [[-r * 0.3, -r * 0.8, k(0.25)], [-r * 0.3, 0, k(0.345)], [-r * 0.3, r * 0.8, k(0.25)]], "wire": k(0.09), "high": k(0.035), "smooth": true},
            {"shape": "wire", "path": [[r * 0.3, -r * 0.8, k(0.25)], [r * 0.3, 0, k(0.345)], [r * 0.3, r * 0.8, k(0.25)]], "wire": k(0.09), "high": k(0.035), "smooth": true}
        ]),
        "toggle" => json!([
            {"shape": "lathe", "profile": [[0, -r], [k(0.06), -r], [k(0.1), -r * 0.82], [k(0.135), -r * 0.3], [k(0.14), 0], [k(0.135), r * 0.3], [k(0.1), r * 0.82], [k(0.06), r], [0, r]], "at": [0, 0, k(0.15)], "turn": [0, 90, 0]},
            {"shape": "ring", "radius": k(0.15), "wire": k(0.025), "at": [0, 0, k(0.14)], "turn": [0, 90, 0], "finish": "cord"}
        ]),
        "cord_loop" => json!([
            {"shape": "wire", "path": [[-r, -k(0.07), 1.6], [0, -k(0.16), 1.6], [r * 0.75, -k(0.19), 1.6], [r, 0, 1.6], [r * 0.75, k(0.19), 1.6], [0, k(0.16), 1.6], [-r, k(0.07), 1.6]], "wire": k(0.045).clamp(0.8, 2.5), "smooth": true},
            {"shape": "cuboid", "size": [k(0.16), k(0.3), 3.2], "round": 1.0, "at": [-r, 0, 0], "finish": "leather"}
        ]),
        "snap_cap" => json!([
            {"shape": "lathe", "profile": [[0, 0], [r * 0.9, 0], [r, k(0.04)], [r * 0.96, k(0.1)], [r * 0.7, k(0.17)], [r * 0.35, k(0.205)], [0, k(0.215)]]}
        ]),
        "snap_stud" => json!([
            {"shape": "lathe", "profile": [[0, 0], [r * 0.9, 0], [r, k(0.03)], [r * 0.9, k(0.07)], [r * 0.5, k(0.08)], [r * 0.42, k(0.2)], [r * 0.5, k(0.25)], [r * 0.44, k(0.3)], [0, k(0.32)]]}
        ]),
        "rivet" => json!([{"shape": "lathe", "profile": [[0, 0], [r, 0], [r, k(0.05)], [r * 0.9, k(0.12)], [r * 0.5, k(0.15)], [r * 0.42, k(0.12)], [r * 0.34, k(0.2)], [0, k(0.24)]]}]),
        "stud_pyramid" => json!([{"shape": "lathe", "sides": 4, "flat": true, "profile": [[0, 0], [r * 1.35, 0], [r * 1.35, k(0.06)], [0, k(0.55)]], "turn": [0, 0, 45]}]),
        "stud_dome" => json!([{"shape": "ball", "radius": r, "squash": 0.5, "at": [0, 0, -k(0.12)]}]),
        "stud_spike" => json!([{"shape": "lathe", "profile": [[0, 0], [r, 0], [r, k(0.12)], [r * 0.82, k(0.2)], [r * 0.12, k(1.25)], [0, k(1.3)]]}]),
        "crystal" => json!([
            {"shape": "lathe", "sides": 12, "flat": true, "profile": [[0, k(0.06)], [r * 0.9, k(0.06)], [r * 0.92, k(0.16)], [r * 0.52, k(0.38)], [0, k(0.38)]], "color": [0.82, 0.9, 0.97]},
            {"shape": "lathe", "profile": [[0, 0], [r, 0], [r, k(0.18)], [r * 0.93, k(0.18)], [r * 0.93, k(0.05)], [0, k(0.05)]], "finish": "silver"}
        ]),
        "eyelet" => json!([{"shape": "lathe", "profile": [[r * 0.52, 0], [r, 0], [r, k(0.03)], [r * 0.9, k(0.08)], [r * 0.7, k(0.1)], [r * 0.56, k(0.07)], [r * 0.52, 0]]}]),
        "o_ring" => json!([{"shape": "ring", "radius": r * 0.9, "wire": r * 0.1}]),
        "d_ring" => json!([{"shape": "wire", "closed": true, "wire": k(0.05), "path": (0..=20).map(|i| {
            let a = (i as f64 / 20.0 * 180.0).to_radians();
            [0.95 * r * a.cos(), 0.8 * r * a.sin() - r * 0.3, k(0.05)]
        }).collect::<Vec<_>>()}]),
        "square_ring" => json!([{"shape": "loop", "size": [w * 0.92, w * 0.66], "round": k(0.08), "wire": k(0.045)}]),
        "strap_slider" => json!([
            {"shape": "loop", "size": [w * 0.92, w * 0.6], "round": k(0.06), "wire": k(0.04), "high": k(0.03)},
            {"shape": "wire", "path": [[-r * 0.9, 0, k(0.05)], [r * 0.9, 0, k(0.05)]], "wire": k(0.045), "high": k(0.03)}
        ]),
        "belt_buckle" => json!([
            {"shape": "loop", "size": [w * 0.86, w * 0.9], "round": k(0.12), "wire": k(0.06), "high": k(0.045)},
            {"shape": "wire", "path": [[-r * 0.86, -r * 0.84, k(0.04)], [-r * 0.86, r * 0.84, k(0.04)]], "wire": k(0.035)},
            {"shape": "wire", "path": [[-r * 0.98, 0, k(0.06)], [-r * 0.4, 0, k(0.12)], [r * 0.4, 0, k(0.13)], [r * 0.95, 0, k(0.11)]], "wire": k(0.035), "smooth": true}
        ]),
        "clip_socket" => json!([
            {"shape": "plate", "outline": [[-r, -k(0.36)], [r * 0.45, -k(0.36)], [r * 0.9, -k(0.3)], [r * 0.9, k(0.3)], [r * 0.45, k(0.36)], [-r, k(0.36)]], "depth": k(0.2), "soft": k(0.05), "holes": [[[-r * 0.86, -k(0.27)], [-r * 0.62, -k(0.27)], [-r * 0.62, k(0.27)], [-r * 0.86, k(0.27)]], [[r * 0.1, k(0.2)], [r * 0.6, k(0.17)], [r * 0.6, k(0.27)], [r * 0.1, k(0.3)]], [[r * 0.1, -k(0.3)], [r * 0.6, -k(0.27)], [r * 0.6, -k(0.17)], [r * 0.1, -k(0.2)]]]}
        ]),
        "clip_plug" => json!([
            {"shape": "plate", "outline": [[-r * 0.2, -k(0.36)], [r, -k(0.36)], [r, k(0.36)], [-r * 0.2, k(0.36)]], "depth": k(0.18), "soft": k(0.045), "holes": [[[r * 0.58, -k(0.27)], [r * 0.84, -k(0.27)], [r * 0.84, k(0.27)], [r * 0.58, k(0.27)]]]},
            {"shape": "cuboid", "size": [w * 0.5, k(0.1), k(0.1)], "round": k(0.03), "at": [-r * 0.6, 0, k(0.04)]},
            {"shape": "plate", "outline": [[-r * 0.2, k(0.2)], [-r * 0.2, k(0.3)], [-r * 0.75, k(0.32)], [-r * 1.05, k(0.2)], [-r * 0.75, k(0.18)]], "depth": k(0.1), "soft": k(0.02), "at": [0, 0, k(0.04)]},
            {"shape": "plate", "outline": [[-r * 0.2, -k(0.3)], [-r * 0.2, -k(0.2)], [-r * 0.75, -k(0.18)], [-r * 1.05, -k(0.2)], [-r * 0.75, -k(0.32)]], "depth": k(0.1), "soft": k(0.02), "at": [0, 0, k(0.04)]}
        ]),
        "hook" => json!([
            {"shape": "ring", "radius": k(0.14), "wire": k(0.04), "at": [-r * 0.7, k(0.17), 0]},
            {"shape": "ring", "radius": k(0.14), "wire": k(0.04), "at": [-r * 0.7, -k(0.17), 0]},
            {"shape": "wire", "path": [[-r * 0.5, k(0.06), k(0.04)], [r * 0.5, k(0.05), k(0.04)], [r * 0.95, k(0.02), k(0.12)], [r * 0.7, 0, k(0.24)], [0, 0, k(0.2)]], "wire": k(0.045), "smooth": true},
            {"shape": "wire", "path": [[-r * 0.5, -k(0.06), k(0.04)], [r * 0.5, -k(0.05), k(0.04)], [r * 0.95, -k(0.02), k(0.12)], [r * 0.7, 0, k(0.24)], [0, 0, k(0.2)]], "wire": k(0.045), "smooth": true}
        ]),
        "eye" => json!([
            {"shape": "ring", "radius": k(0.15), "wire": k(0.045), "at": [r * 0.6, k(0.24), 0]},
            {"shape": "ring", "radius": k(0.15), "wire": k(0.045), "at": [r * 0.6, -k(0.24), 0]},
            {"shape": "wire", "path": [[r * 0.5, k(0.1), k(0.05)], [0, k(0.24), k(0.05)], [-r * 0.9, k(0.14), k(0.07)], [-r * 0.9, -k(0.14), k(0.07)], [0, -k(0.24), k(0.05)], [r * 0.5, -k(0.1), k(0.05)]], "wire": k(0.045), "smooth": true}
        ]),
        "hook_plate" => json!([
            {"shape": "plate", "outline": [[-r, -k(0.36)], [r * 0.7, -k(0.36)], [r * 0.7, k(0.36)], [-r, k(0.36)]], "depth": 0.9, "soft": 0.2, "holes": [[-r * 0.7, k(0.24), 0.8], [-r * 0.7, -k(0.24), 0.8]]},
            {"shape": "wire", "path": [[r * 0.66, 0, 0.5], [r * 0.98, 0, k(0.07)], [r * 0.9, 0, k(0.17)], [r * 0.3, 0, k(0.16)], [-r * 0.1, 0, k(0.14)]], "wire": k(0.24), "high": 0.5, "smooth": true}
        ]),
        "hook_bar" => json!([
            {"shape": "cuboid", "size": [k(0.24), w, 0.8], "round": k(0.1), "holes": [[0, r * 0.74, 0.8], [0, -r * 0.74, 0.8]]},
            {"shape": "wire", "path": [[0, -r * 0.5, 0.5], [0, -r * 0.42, k(0.12)], [0, r * 0.42, k(0.12)], [0, r * 0.5, 0.5]], "wire": k(0.06), "high": 0.6}
        ]),
        "snap_hook" => json!([
            {"shape": "ring", "radius": k(0.3), "wire": k(0.06), "at": [-k(1.0), 0, k(0.06)]},
            {"shape": "lathe", "profile": [[0, -k(0.16)], [k(0.12), -k(0.16)], [k(0.16), -k(0.08)], [k(0.16), k(0.08)], [k(0.12), k(0.16)], [0, k(0.16)]], "at": [-k(0.56), 0, k(0.14)], "turn": [0, 90, 0]},
            {"shape": "wire", "path": [[-k(0.45), 0, k(0.14)], [-k(0.2), k(0.26), k(0.14)], [k(0.3), k(0.36), k(0.14)], [k(0.72), k(0.18), k(0.14)], [k(0.7), -k(0.16), k(0.14)], [k(0.38), -k(0.27), k(0.14)]], "wire": k(0.085), "smooth": true},
            {"shape": "wire", "path": [[-k(0.42), -k(0.04), k(0.14)], [-k(0.1), -k(0.24), k(0.14)], [k(0.42), -k(0.25), k(0.14)]], "wire": k(0.06), "smooth": true},
            {"shape": "ball", "radius": k(0.08), "at": [k(0.12), -k(0.3), k(0.06)]}
        ]),
        "magnet_clasp" => json!([
            {"shape": "lathe", "profile": [[0, 0], [r, 0], [r, k(0.1)], [r * 0.92, k(0.14)], [r * 0.4, k(0.14)], [r * 0.4, k(0.1)], [0, k(0.1)]]},
            {"shape": "ring", "radius": r * 0.68, "wire": k(0.012), "at": [0, 0, k(0.14)], "finish": "gunmetal"}
        ]),
        "frog_knot" | "frog_loop" => {
            let coil = |x: f64, y: f64| {
                let turns = 2.6;
                let n = 40;
                let path: Vec<[f64; 3]> = (0..=n).map(|i| {
                    let (t, a) = (i as f64 / n as f64, i as f64 / n as f64 * turns * std::f64::consts::TAU);
                    let q = k(0.02) + t * k(0.13);
                    [x + q * a.cos(), y + q * a.sin(), k(0.03)]
                }).collect();
                json!({"shape": "wire", "path": path, "wire": k(0.028)})
            };
            let end = if id == "frog_knot" {
                json!({"shape": "ball", "radius": k(0.1), "squash": 0.95, "at": [r * 0.85, 0, 0]})
            } else {
                json!({"shape": "wire", "path": [[r * 0.3, k(0.03), k(0.03)], [r * 0.7, k(0.11), k(0.03)], [r * 1.05, 0, k(0.03)], [r * 0.7, -k(0.11), k(0.03)], [r * 0.3, -k(0.03), k(0.03)]], "wire": k(0.028), "smooth": true})
            };
            json!([coil(-r * 0.6, 0.0), coil(-r * 0.1, k(0.17)), coil(-r * 0.1, -k(0.17)), {"shape": "wire", "path": [[-r * 0.35, 0, k(0.035)], [r * 0.75, 0, k(0.035)]], "wire": k(0.03)}, end])
        }
        "cord_lock" => json!([
            {"shape": "lathe", "profile": [[0, -k(0.6)], [r * 0.8, -k(0.6)], [r, -k(0.45)], [r, k(0.3)], [r * 0.85, k(0.42)], [0, k(0.42)]], "at": [0, 0, r], "turn": [90, 0, 0]},
            {"shape": "lathe", "profile": [[0, k(0.42)], [r * 0.6, k(0.42)], [r * 0.6, k(0.62)], [r * 0.5, k(0.68)], [0, k(0.68)]], "at": [0, 0, r], "turn": [90, 0, 0]},
            {"shape": "ring", "radius": r * 0.38, "wire": r * 0.1, "at": [0, k(0.1), w * 0.96]}
        ]),
        "cord_end" => json!([{"shape": "lathe", "profile": [[0, -w * 1.5], [r * 0.7, -w * 1.5], [r, -w * 1.2], [r * 0.8, w * 1.2], [r * 0.9, w * 1.3], [r * 0.9, w * 1.5], [0, w * 1.5]], "at": [0, 0, r], "turn": [90, 0, 0]}]),
        "badge" => json!([
            {"shape": "disc", "radius": r, "depth": k(0.07), "dish": k(0.025)},
            {"shape": "plate", "outline": star(r * 0.5), "depth": k(0.05), "soft": k(0.012), "at": [0, 0, k(0.04)]}
        ]),
        "star" => json!([{"shape": "plate", "outline": star(r), "depth": k(0.14), "soft": k(0.05)}]),
        "heart" => json!([{"shape": "plate", "outline": heart(r), "depth": k(0.2), "soft": k(0.07)}]),
        _ => json!([{"shape": "disc", "radius": r, "depth": k(0.2).clamp(1.6, 5.0), "dish": k(0.05), "holes": 4, "hole_radius": k(0.055), "spread": k(0.13)}]),
    }
}

fn no(k: usize, why: impl std::fmt::Display) -> String {
    format!("part {k}: {why}")
}

fn numbers(v: &Value, least: usize, most: usize) -> Option<Vec<f64>> {
    let l: Vec<f64> = v.as_array()?.iter().map(|x| x.as_f64().filter(|x| x.is_finite() && x.abs() <= MAX_SIZE)).collect::<Option<_>>()?;
    (least..=most).contains(&l.len()).then_some(l)
}

struct Part<'a> {
    k: usize,
    v: &'a Value,
}

impl Part<'_> {
    fn size(&self, key: &str, default: Option<f64>, least: f64) -> Result<f64, String> {
        match self.v.get(key) {
            None => default.ok_or_else(|| no(self.k, format!("{key} is needed"))),
            Some(x) => x.as_f64().filter(|x| (least..=MAX_SIZE).contains(x)).ok_or_else(|| no(self.k, format!("{key} must be a number from {least} to {MAX_SIZE}"))),
        }
    }

    fn list(&self, key: &str, least: usize, each: usize) -> Result<Vec<Vec<f64>>, String> {
        let why = || no(self.k, format!("{key} must be a list of {least} to {MAX_POINTS} points of {each} numbers up to {MAX_SIZE} mm"));
        let l = self.v.get(key).and_then(Value::as_array).filter(|l| (least..=MAX_POINTS).contains(&l.len())).ok_or_else(why)?;
        l.iter().map(|p| numbers(p, each, each)).collect::<Option<_>>().ok_or_else(why)
    }

    /// Holes are `[x, y, radius]`, or a list of `[x, y]` corners.
    fn holes(&self) -> Result<Vec<Vec<DVec2>>, String> {
        let Some(v) = self.v.get("holes") else { return Ok(Vec::new()) };
        let why = || no(self.k, "holes must be at most 32 entries, each [x, y, radius] or a list of [x, y] corners");
        let l = v.as_array().filter(|l| l.len() <= 32).ok_or_else(why)?;
        l.iter()
            .map(|h| {
                if let Some(c) = numbers(h, 3, 3) {
                    return (c[2] > 0.0).then(|| circle(DVec2::new(c[0], c[1]), c[2], 16));
                }
                h.as_array().filter(|c| (3..=MAX_POINTS).contains(&c.len()))?.iter().map(|p| numbers(p, 2, 2).map(|p| DVec2::new(p[0], p[1]))).collect()
            })
            .collect::<Option<_>>()
            .ok_or_else(why)
    }

    fn shape(&self) -> Result<Shape, String> {
        let on = |key: &str| self.v.get(key).and_then(Value::as_bool).unwrap_or(false);
        let shape = self.v.get("shape").and_then(Value::as_str).unwrap_or("");
        Ok(match shape {
            "disc" => {
                let r = self.size("radius", None, 0.2)?;
                let holes = self.size("holes", Some(0.0), 0.0)?;
                if holes > 8.0 || holes.fract() != 0.0 {
                    return Err(no(self.k, "holes of a disc is a whole number from 0 to 8"));
                }
                let (hole, spread) = (self.size("hole_radius", Some(r * 0.11), 0.05)?, self.size("spread", Some(r * 0.26), 0.0)?);
                if holes > 0.0 && (spread + hole > r * 0.62 || (holes > 1.0 && (spread * (std::f64::consts::PI / holes).sin()) < hole * 1.05)) {
                    return Err(no(self.k, "the holes run into each other or into the rim; change hole_radius or spread"));
                }
                disc(r, self.size("depth", Some(r * 0.4), 0.1)?, self.size("dish", Some(0.0), 0.0)?, holes as usize, hole, spread)
            }
            "ball" => ball(self.size("radius", None, 0.1)?, self.size("squash", Some(1.0), 0.05)?),
            "lathe" => {
                let sides = self.size("sides", Some(32.0), 3.0)?.min(64.0) as usize;
                let l: Vec<[f64; 2]> = self.list("profile", 2, 2)?.iter().map(|p| [p[0], p[1]]).collect();
                let s = turned(&l, sides);
                if on("flat") { flat(&s) } else { s }
            }
            "plate" => {
                let outline: Vec<DVec2> = self.list("outline", 3, 2)?.iter().map(|p| DVec2::new(p[0], p[1])).collect();
                plate(&outline, &self.holes()?, self.size("depth", None, 0.05)?, self.size("soft", Some(0.0), 0.0)?)
            }
            "cuboid" => {
                let s = self.v.get("size").and_then(|v| numbers(v, 3, 3)).filter(|s| s.iter().all(|x| *x > 0.0)).ok_or_else(|| no(self.k, "size must be [width, height, depth]"))?;
                plate(&rounded(s[0], s[1], self.size("round", Some(0.0), 0.0)?), &self.holes()?, s[2], self.size("soft", Some(s[2] * 0.12), 0.0)?)
            }
            "ring" | "loop" | "wire" => {
                let across = self.size("wire", None, 0.05)?;
                let high = self.size("high", Some(across), 0.05)?;
                if shape == "wire" {
                    let l: Vec<DVec3> = self.list("path", 2, 3)?.iter().map(|p| DVec3::new(p[0], p[1], p[2])).collect();
                    let closed = on("closed");
                    let l = if on("smooth") { eased(&l, closed) } else { l };
                    wire(&l, across, high, closed)
                } else {
                    let l = if shape == "ring" {
                        circle(DVec2::ZERO, self.size("radius", None, 0.1)?, 32)
                    } else {
                        let s = self.v.get("size").and_then(|v| numbers(v, 2, 2)).filter(|s| s.iter().all(|x| *x > 0.0)).ok_or_else(|| no(self.k, "size must be [width, height]"))?;
                        rounded(s[0], s[1], self.size("round", Some(s[0].min(s[1]) * 0.15), 0.0)?)
                    };
                    wire(&l.iter().map(|p| p.extend(high)).collect::<Vec<_>>(), across, high, true)
                }
            }
            other => return Err(no(self.k, format!("shape must be one of {}, not {other:?}", SHAPES.join(", ")))),
        })
    }
}

/// Every face with a normal of its own, for cut stones and square studs.
fn flat(s: &Shape) -> Shape {
    let mut out = Shape::default();
    for t in &s.t {
        let p = t.map(|i| s.p[i as usize]);
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        let at = out.p.len() as u32;
        out.p.extend(p);
        out.n.extend([n; 3]);
        out.t.push([at, at + 1, at + 2]);
    }
    out
}

pub fn color_of(v: &Value) -> Option<[f32; 3]> {
    let c = v.as_array().filter(|c| c.len() == 3)?;
    let l: Vec<f32> = c.iter().filter_map(Value::as_f64).filter(|x| (0.0..=1.0).contains(x)).map(|x| x as f32).collect();
    (l.len() == 3).then(|| [l[0], l[1], l[2]])
}

/// Builds the parts an accessory is written in. `base` is the finish of every part that names none, and `tint` its colour.
pub fn build(parts: &Value, base: &str, tint: Option<[f32; 3]>) -> Result<Solid, String> {
    let list = parts.as_array().filter(|l| (1..=MAX_PARTS).contains(&l.len())).ok_or_else(|| format!("parts must be a list of 1 to {MAX_PARTS} shapes"))?;
    let mut out = Solid::default();
    for (k, v) in list.iter().enumerate() {
        let part = Part { k, v };
        let own = v.get("finish").map(|f| f.as_str().and_then(finish_named).ok_or_else(|| no(k, format!("finish must be one of {}", FINISHES.iter().map(|f| f.name).collect::<Vec<_>>().join(", "))))).transpose()?;
        let of = own.or_else(|| finish_named(base)).unwrap_or(&FINISHES[0]);
        let color = match v.get("color") {
            Some(c) => color_of(c).ok_or_else(|| no(k, "color must be [red, green, blue], each 0 to 1"))?,
            None => tint.filter(|_| own.is_none()).unwrap_or(of.color),
        };
        let three = |key: &str| v.get(key).map_or(Some([0.0; 3]), |x| numbers(x, 3, 3).map(|l| [l[0], l[1], l[2]])).ok_or_else(|| no(k, format!("{key} must be three numbers")));
        let s = part.shape()?.placed(three("turn")?, DVec3::from(three("at")?));
        if s.t.is_empty() {
            return Err(no(k, "the shape has no surface"));
        }
        if out.triangles.len() + s.t.len() > MAX_ACCESSORY_TRIANGLES {
            return Err(format!("the accessory has more than {MAX_ACCESSORY_TRIANGLES} triangles"));
        }
        let at = out.positions.len() as u32;
        out.groups.push(SolidGroup { first: out.triangles.len(), count: s.t.len(), finish: of.name, color, metal: of.metal, rough: of.rough, volume: s.volume() });
        out.positions.extend(s.p.iter().map(|p| p.as_vec3().to_array()));
        out.normals.extend(s.n.iter().map(|n| n.as_vec3().to_array()));
        out.triangles.extend(s.t.iter().map(|t| t.map(|i| i + at)));
    }
    Ok(out)
}

impl Solid {
    /// Grams, by the finish of each part.
    pub fn weight(&self) -> f64 {
        self.groups.iter().map(|g| g.volume / 1000.0 * finish_named(g.finish).map_or(1.2, |f| f.density)).sum()
    }

    /// Lowest and highest corner.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        self.positions.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| (std::array::from_fn(|k| lo[k].min(p[k])), std::array::from_fn(|k| hi[k].max(p[k]))))
    }

    pub fn scale(&mut self, k: f64) {
        self.positions.iter_mut().flatten().for_each(|x| *x *= k as f32);
        self.groups.iter_mut().for_each(|g| g.volume *= k * k * k);
    }

    fn of_mesh(positions: Vec<[f32; 3]>, triangles: &[[u32; 3]], finish: &'static str, color: [f32; 3], metal: f32, rough: f32) -> Solid {
        let mut s = Shape::default();
        s.p = positions.iter().map(|p| DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64)).collect();
        s.n = vec![DVec3::Z; s.p.len()];
        s.t = triangles.to_vec();
        let f = flat(&s);
        Solid {
            positions: f.p.iter().map(|p| p.as_vec3().to_array()).collect(),
            normals: f.n.iter().map(|n| n.as_vec3().to_array()).collect(),
            groups: vec![SolidGroup { first: 0, count: f.t.len(), finish, color, metal, rough, volume: f.volume() }],
            triangles: f.t,
        }
    }
}

/// The solid a style stands for: its own parts, an imported mesh, or the plain button of a button style that names
/// neither. Styles that are not hardware have none.
pub fn solid(style: &Style) -> Option<Solid> {
    let text = |key: &str| style.params.get(key).and_then(Value::as_str);
    let tint = style.params.get("color").and_then(color_of);
    let base = text("finish").unwrap_or(if style.kind == StyleKind::Button { "resin" } else { "nickel" });
    if let Some(parts) = style.params.get("parts") {
        let mut s = build(parts, base, tint).ok()?;
        s.scale(param(style, "scale", 1.0));
        return Some(s);
    }
    if let Some(g) = geometry(style) {
        let f = finish_named(base)?;
        return Some(Solid::of_mesh(g.positions, &g.triangles, f.name, tint.unwrap_or(f.color), f.metal, f.rough));
    }
    if style.kind == StyleKind::Button {
        let w = param(style, "width", 12.0);
        let mut parts = parts_of("button_4_hole", w);
        parts[0]["depth"] = json!(param(style, "thickness", 3.0).clamp(0.5, w));
        return build(&parts, base, tint).ok();
    }
    None
}
