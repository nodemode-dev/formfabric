use serde_json::{json, Value};

use super::accessory::{build, color_of};
use super::solid::{finish_named, Solid};
use super::style::param;
use crate::{Style, StyleKind};

pub const PULLS: [&str; 6] = ["tab", "ring", "bar", "drop", "cord", "none"];
pub const TEETH: [&str; 4] = ["metal", "plastic", "nylon", "invisible"];

/// What a zip is built from: one tooth, placed every `pitch` along each side and half a pitch further on the other,
/// the slider with its pull, and the two tapes. In the tooth and the slider x runs up the zip, y into the cloth of
/// the side and z out of it; the slider stands on the middle of the zip.
pub struct ZipParts {
    pub tooth: Option<Solid>,
    pub slider: Solid,
    pub stop: Option<Solid>,
    pub pitch: f64,
    pub tape: f64,
    pub tape_color: [f32; 3],
}

fn pull(name: &str, finish: &str) -> Value {
    let link = json!({"shape": "loop", "size": [5.0, 3.4], "round": 1.6, "wire": 0.5, "at": [-4.4, 0, 3.6], "turn": [0, -14, 0]});
    match name {
        "ring" => json!([link, {"shape": "ring", "radius": 7.0, "wire": 0.9, "at": [-13.0, 0, 2.2], "finish": finish}]),
        "bar" => json!([link, {"shape": "cuboid", "size": [24.0, 3.2, 1.8], "round": 0.8, "at": [-18.0, 0, 2.2], "finish": finish}]),
        "drop" => json!([link, {"shape": "plate", "outline": [[-6.0, 1.4], [-16.0, 3.4], [-20.0, 4.0], [-23.0, 2.6], [-24.0, 0], [-23.0, -2.6], [-20.0, -4.0], [-16.0, -3.4], [-6.0, -1.4]], "depth": 1.5, "soft": 0.35, "at": [0, 0, 2.2], "finish": finish}]),
        "cord" => json!([
            link,
            {"shape": "wire", "path": [[-6.0, 0.8, 3.4], [-14.0, 1.2, 2.4], [-26.0, 0.9, 1.9]], "wire": 1.0, "smooth": true, "finish": "cord"},
            {"shape": "wire", "path": [[-6.0, -0.8, 3.4], [-14.0, -1.2, 2.4], [-26.0, -0.9, 1.9]], "wire": 1.0, "smooth": true, "finish": "cord"},
            {"shape": "cuboid", "size": [7.0, 5.0, 3.4], "round": 1.4, "at": [-28.0, 0, 0.3], "finish": "rubber"}
        ]),
        "none" => json!([]),
        _ => json!([link, {"shape": "plate", "outline": [[-5.5, 2.0], [-20.0, 2.9], [-22.0, 1.8], [-22.0, -1.8], [-20.0, -2.9], [-5.5, -2.0]], "depth": 1.3, "soft": 0.3, "at": [0, 0, 2.4], "finish": finish, "holes": [[[-17.0, -1.3], [-9.0, -1.0], [-9.0, 1.0], [-17.0, 1.3]]]}]),
    }
}

fn slider(finish: &str, pull_parts: &Value, tint: Option<[f32; 3]>) -> Result<Solid, String> {
    let mut parts = json!([
        {"shape": "plate", "outline": [[-5.0, 2.6], [-5.0, -2.6], [0.0, -3.4], [4.6, -4.4], [5.4, -3.2], [5.4, 3.2], [4.6, 4.4], [0.0, 3.4]], "depth": 1.1, "soft": 0.4, "at": [0, 0, 2.1]},
        {"shape": "plate", "outline": [[-5.0, 2.6], [-5.0, -2.6], [0.0, -3.4], [4.6, -4.4], [5.4, -3.2], [5.4, 3.2], [4.6, 4.4], [0.0, 3.4]], "depth": 0.9, "soft": 0.3, "at": [0, 0, -1.1]},
        {"shape": "plate", "outline": [[1.6, 0.0], [5.2, -1.3], [5.2, 1.3]], "depth": 2.6, "at": [0, 0, -0.4]},
        {"shape": "wire", "path": [[-3.2, 0, 3.0], [-2.6, 0, 4.6], [1.2, 0, 4.8], [2.8, 0, 3.0]], "wire": 1.1, "high": 0.45, "smooth": true}
    ]);
    if let (Some(all), Some(more)) = (parts.as_array_mut(), pull_parts.as_array()) {
        all.extend(more.iter().cloned());
    }
    build(&parts, finish, tint)
}

/// Checks what a zip style says about its parts.
pub fn check(params: &Value) -> Result<(), String> {
    let text = |key: &str| params.get(key).and_then(Value::as_str);
    if let Some(p) = params.get("pull") {
        if !p.as_str().is_some_and(|p| PULLS.contains(&p)) {
            return Err(format!("params.pull must be one of {}", PULLS.join(", ")));
        }
    }
    if let Some(p) = params.get("preset") {
        if !p.as_str().is_some_and(|p| TEETH.contains(&p)) {
            return Err(format!("params.preset must be one of {}", TEETH.join(", ")));
        }
    }
    if text("finish").is_some_and(|f| finish_named(f).is_none()) || params.get("finish").is_some_and(|f| !f.is_string()) {
        return Err("params.finish is not a finish; accessory.kinds lists them".into());
    }
    for key in ["tape_color", "color"] {
        if params.get(key).is_some_and(|c| !c.is_null() && color_of(c).is_none()) {
            return Err(format!("params.{key} must be [red, green, blue], each 0 to 1"));
        }
    }
    params.get("pull_parts").map_or(Ok(()), |p| build(p, "nickel", None).map(|_| ()).map_err(|e| format!("params.pull_parts, {e}")))
}

pub fn zip_parts(style: &Style) -> Option<ZipParts> {
    if style.kind != StyleKind::Zipper {
        return None;
    }
    let text = |key: &str| style.params.get(key).and_then(Value::as_str);
    let teeth = text("preset").unwrap_or("nylon");
    let finish = text("finish").unwrap_or(match teeth {
        "metal" => "brass",
        _ => "plastic",
    });
    let tint = style.params.get("color").and_then(color_of);
    let (pitch, tooth) = match teeth {
        "metal" => (2.8, Some(json!([
            {"shape": "cuboid", "size": [1.15, 4.4, 2.0], "round": 0.35, "soft": 0.3, "at": [0, 0.9, 0.3]},
            {"shape": "cuboid", "size": [0.8, 1.2, 2.5], "round": 0.3, "soft": 0, "at": [0, -1.0, 0.1]}
        ]))),
        "plastic" => (3.4, Some(json!([
            {"shape": "plate", "outline": [[-0.75, 3.4], [-0.75, 0.4], [-1.05, -0.5], [-0.8, -1.5], [0.8, -1.5], [1.05, -0.5], [0.75, 0.4], [0.75, 3.4]], "depth": 2.4, "soft": 0.35, "at": [0, 0, 0.1]}
        ]))),
        "nylon" => (1.5, Some(json!([
            {"shape": "cuboid", "size": [0.72, 3.4, 1.3], "round": 0.3, "soft": 0.3, "at": [0, 0.5, 0.2], "turn": [0, 0, 9]}
        ]))),
        _ => (3.0, None),
    };
    let wide = param(style, "width", 10.0);
    let k = (wide / 10.0).clamp(0.5, 2.0);
    let sized = |mut s: Solid, k: f64| {
        s.scale(k);
        s
    };
    let pulls = style.params.get("pull_parts").cloned().unwrap_or_else(|| pull(text("pull").unwrap_or("tab"), finish));
    let stop = json!([{"shape": "cuboid", "size": [3.0, 4.6, 2.3], "round": 0.5, "soft": 0.4, "at": [0, 0.9, 0.2]}]);
    Some(ZipParts {
        tooth: tooth.and_then(|t| build(&t, finish, tint).ok()).map(|s| sized(s, k)),
        slider: sized(slider(finish, &pulls, tint).ok()?, k),
        stop: (teeth != "invisible").then(|| build(&stop, finish, tint).ok()).flatten().map(|s| sized(s, k)),
        pitch: pitch * k,
        tape: wide / 2.0,
        tape_color: style.params.get("tape_color").and_then(color_of).unwrap_or(if teeth == "metal" { [0.15, 0.1, 0.07] } else { [0.11, 0.11, 0.12] }),
    })
}
