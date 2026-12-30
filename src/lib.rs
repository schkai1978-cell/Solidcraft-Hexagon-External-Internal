wit_bindgen::generate!({ path: "wit", world: "command-dialog-plugin" });

use craft::plugin::commands;
use craft::plugin::log::{self, Level};
use craft::plugin::types::{FieldFailure, PluginError};
use exports::craft::plugin::{dialog_provider, entry::Guest};
use serde_json::{Value, json};

mod socket;

struct Plugin;

type V3 = [f64; 3];
fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn scale(a: V3, k: f64) -> V3 { [a[0] * k, a[1] * k, a[2] * k] }
fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V3) -> V3 { scale(a, 1.0 / dot(a, a).sqrt()) }

/// How much wider than the cylinder the hexagon may be across its corners, in mm on the diameter:
/// 13 mm needs Ø 15.011 and counts as fitting into Ø 15.
const FIT: f64 = 0.02;

/// Distance from the axis to the corners of a hexagon whose corners are rounded with `round`.
fn corner_reach(af: f64, round: f64) -> f64 {
    af / 3f64.sqrt() - round * (2.0 / 3f64.sqrt() - 1.0)
}

/// Corner radius of the hexagon, 0 for sharp corners.
fn corner_radius(p: &Value) -> f64 {
    p["corner_radius"].as_f64().unwrap_or(0.0)
}

/// Largest wrench size in whole mm whose hexagon fits into a cylinder with its corners.
fn largest_size(radius: f64, round: f64) -> Option<f64> {
    let reach = radius + FIT / 2.0 + round.max(0.0) * (2.0 / 3f64.sqrt() - 1.0);
    let size = (reach * 3f64.sqrt() + 1e-6).floor();
    (size >= 1.0 && size > 2.0 * round).then_some(size)
}

/// Radial overshoot of the cutting profiles, so that no cut ends exactly on a corner.
const OVER: f64 = 0.1;

impl Guest for Plugin {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        std::panic::set_hook(Box::new(|p| log::log(Level::Error, &p.to_string())));
        let params: Value = serde_json::from_str(&params).map_err(|e| invalid("params", e))?;
        match entry.as_str() {
            "hexagon" => Ok(hexagon(&params)?.to_string()),
            "socket" => Ok(socket::socket(&params)?.to_string()),
            _ => Err(invalid("entry", format!("no entry `{entry}`"))),
        }
    }
}

impl dialog_provider::Guest for Plugin {
    /// Suggests the wrench size for the picked face. A size the user typed stays.
    fn update_fields(entry: String, values: String) -> Result<String, PluginError> {
        let p: Value = serde_json::from_str(&values).map_err(|e| invalid("params", e))?;
        if entry == "socket" {
            return Ok(socket::suggest(&p)?.to_string());
        }
        if p["make"] == "new" || !p["face"][0].is_object() {
            return Ok("{}".into());
        }
        // A face that does not suit is reported when the hexagon is made
        let Ok((body, face, faces)) = end_face(&p) else {
            return Ok("{}".into());
        };
        let n = unit(v3(&face["plane_normal"], "face")?);
        let patch = match cylinder_behind(&body, &face, &faces, n)? {
            None => json!({ "hint": "No cylinder ends in this face: enter the size" }),
            Some(c) => match largest_size(c.radius, corner_radius(&p)) {
                Some(s) => json!({ "default": s, "hint": format!("Largest size for Ø {} mm: {} mm", fmt(2.0 * c.radius), fmt(s)) }),
                None => json!({ "hint": format!("No whole mm size for Ø {} mm: enter the size", fmt(2.0 * c.radius)) }),
            },
        };
        Ok(json!({ "af": patch }).to_string())
    }
}

/// Where the hexagon goes: centre of its back end, direction back -> front, length, the body it
/// belongs to (none: a new one) and the radius of the cylinder it is cut from.
struct Place {
    back: V3,
    u: V3,
    length: f64,
    body: Option<String>,
    stock: Option<f64>,
}

fn hexagon(p: &Value) -> Result<Value, PluginError> {
    let af = positive(p, "af")?;
    let place = match p["make"].as_str() {
        Some("cut") => cut_place(p)?,
        Some("add") => add_place(p)?,
        Some("new") => {
            Place { back: [0.0; 3], u: [0.0, 0.0, 1.0], length: positive(p, "length")?, body: None, stock: None }
        }
        _ => return Err(invalid("make", "cut, add or new")),
    };
    let Place { back, u, length, .. } = place;
    let round = corner_radius(p);
    if round < 0.0 || round > af / 2.0 - 0.01 {
        return Err(invalid("corner_radius", "must be 0 or more and less than half the wrench size"));
    }
    let corner = corner_reach(af, round);
    if let Some(r) = place.stock
        && af / 2.0 > r - 1e-6
    {
        return Err(invalid(
            "af",
            match largest_size(r, round) {
                Some(s) => format!(
                    "wrench size {} mm does not fit into the cylinder Ø {} mm; the largest size is {} mm",
                    fmt(af), fmt(2.0 * r), fmt(s)
                ),
                None => format!("wrench size {} mm does not fit into the cylinder Ø {} mm", fmt(af), fmt(2.0 * r)),
            },
        ));
    }

    // Chamfer: a cone about the hexagon's axis. It meets the end face on a circle `step` inside the
    // flats and rises at `angle` from the end face, out to the corners (or the cylinder, if smaller).
    let (front, rear) = match p["chamfer"].as_str() {
        Some("none") => (false, false),
        Some("front") => (true, false),
        Some("back") => (false, true),
        Some("both") => (true, true),
        _ => return Err(invalid("chamfer", "none, front, back or both")),
    };
    let ends = front as u8 + rear as u8;
    let (mut angle, mut step, mut r0, mut ro, mut depth) = (0.0, 0.0, 0.0, 0.0, 0.0);
    if ends > 0 {
        angle = num(&p["angle"], "angle")?;
        if !(1.0..=80.0).contains(&angle) {
            return Err(invalid("angle", "the chamfer angle must be between 1° and 80°"));
        }
        step = num(&p["step"], "step")?;
        r0 = af / 2.0 - step;
        if step < 0.0 || r0 < 0.01 {
            return Err(invalid("step", "must be 0 or more and less than half the wrench size"));
        }
        ro = corner.min(place.stock.unwrap_or(corner)) + OVER;
        depth = (ro - r0) * angle.to_radians().tan();
        if depth * f64::from(ends) > length - 0.01 {
            return Err(invalid(
                "angle",
                format!(
                    "the hexagon is too short: {} of {} mm each need more than its {} mm",
                    if ends == 2 { "two chamfers" } else { "a chamfer" },
                    fmt(depth),
                    fmt(length)
                ),
            ));
        }
    }

    // Hexagon: cross-section at the back end, x towards the middle of a flat
    let chamfer = format!(" Chamfer {}°", fmt(angle));
    let name = free_name(&format!("Hexagon {} mm", fmt(af)), &["", " Sketch", &chamfer, &format!("{chamfer} Sketch")])?;
    let e = turned(u, p["rotation"].as_f64().unwrap_or(0.0));
    let sketch = run(
        "sketch.create",
        json!({ "plane": { "origin": back, "x_dir": e, "y_dir": cross(u, e) }, "name": format!("{name} Sketch") }),
    )?["sketch"]
        .clone();
    draw_hexagon(af, round)?;
    if let Some(r) = place.stock {
        run("sketch.circle.center", json!({ "center": [0.0, 0.0], "radius": r.max(corner) + OVER }))?;
    }
    run("sketch.finish", json!({}))?;
    let mut args = json!({ "sketch": sketch, "distance": length, "direction": "positive", "name": name });
    match (&place.body, place.stock) {
        (Some(b), Some(_)) => {
            args["operation"] = "cut".into();
            args["targets"] = json!([b]);
        }
        (Some(b), None) => {
            args["operation"] = "join".into();
            args["targets"] = json!([b]);
        }
        _ => args["operation"] = "new".into(),
    }
    let made = run("solid.extrude", args)?;
    let mut features = vec![made["feature"].clone()];
    let body = match place.body {
        Some(b) => b,
        None => made["created_bodies"][0]
            .as_str()
            .or_else(|| made["created_bodies"][0]["name"].as_str())
            .ok_or_else(|| invalid("make", "the new body was not found"))?
            .to_string(),
    };

    // Chamfers: axial section, x from the back end to the front end, y radial
    if ends > 0 {
        let name = format!("{name}{chamfer}");
        let sketch = run(
            "sketch.create",
            json!({ "plane": { "origin": back, "x_dir": u, "y_dir": e }, "name": format!("{name} Sketch") }),
        )?["sketch"]
            .clone();
        if rear {
            run("sketch.line", json!({ "points": [[0.0, r0], [0.0, ro], [depth, ro]], "closed": true }))?;
        }
        if front {
            run("sketch.line", json!({ "points": [[length, r0], [length, ro], [length - depth, ro]], "closed": true }))?;
        }
        run("sketch.finish", json!({}))?;
        let cut = run(
            "solid.revolve",
            json!({ "sketch": sketch, "axis": { "type": "sketch_axis", "axis": "x" }, "operation": "cut",
                "targets": [body], "name": name }),
        )?;
        features.push(cut["feature"].clone());
    }

    Ok(json!({
        "features": features, "name": name, "body": body, "wrench_size": af, "across_corners": 2.0 * corner, "corner_radius": round,
        "length": length, "chamfer": p["chamfer"], "angle": angle, "step": step,
        "chamfer_circle_d": if ends > 0 { Value::from(2.0 * r0) } else { Value::Null }
    }))
}

/// Hexagon in the active sketch, centred on its origin, x towards the middle of a flat.
fn draw_hexagon(af: f64, round: f64) -> Result<(), PluginError> {
    // Corner i lies at 30° + 60° i; a rounded one is an arc about `centre`, tangent to both flats
    let centre = (af / 2.0 - round) * 2.0 / 3f64.sqrt();
    let at = |i: u32, turn: f64| {
        let w = (30.0 + 60.0 * f64::from(i % 6)).to_radians();
        let v = w + turn.to_radians();
        [centre * w.cos() + round * v.cos(), centre * w.sin() + round * v.sin()]
    };
    if round > 0.0 {
        for i in 0..6 {
            run("sketch.arc.three_point", json!({ "start": at(i, -30.0), "through": at(i, 0.0), "end": at(i, 30.0) }))?;
            run("sketch.line", json!({ "points": [at(i, 30.0), at(i + 1, -30.0)] }))?;
        }
    } else {
        let points: Vec<[f64; 2]> = (0..6).map(|i| at(i, 0.0)).collect();
        run("sketch.line", json!({ "points": points, "closed": true }))?;
    }
    Ok(())
}

/// `base`, or `base (2)`, `base (3)`...: SolidCraft refuses two features of the same name (upper and
/// lower case count as the same), so the name must be free with each of the endings `ends`.
fn free_name(base: &str, ends: &[&str]) -> Result<String, PluginError> {
    let design = run("document.inspect", json!({ "timeline": "summary", "bodies": false }))?;
    let taken: Vec<String> = design["timeline"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["name"].as_str().map(str::to_lowercase))
        .collect();
    let mut name = base.to_string();
    let mut i = 2;
    while ends.iter().any(|end| taken.contains(&format!("{name}{end}").to_lowercase())) {
        name = format!("{base} ({i})");
        i += 1;
    }
    Ok(name)
}

/// Hexagon standing on a planar face, centred on it.
fn add_place(p: &Value) -> Result<Place, PluginError> {
    let (body, face, faces) = end_face(p)?;
    let n = unit(v3(&face["plane_normal"], "face")?);
    let back = match cylinder_behind(&body, &face, &faces, n)? {
        Some(c) => c.centre,
        None => v3(&face["centroid"], "face")?,
    };
    Ok(Place { back, u: n, length: positive(p, "length")?, body: Some(body), stock: None })
}

/// Hexagon cut from the cylinder that ends in the selected face.
fn cut_place(p: &Value) -> Result<Place, PluginError> {
    let (body, face, faces) = end_face(p)?;
    let n = unit(v3(&face["plane_normal"], "face")?);
    let c = cylinder_behind(&body, &face, &faces, n)?
        .ok_or_else(|| invalid("face", "no cylinder ends in this face: select the round end face of the cylinder"))?;
    let full = cylinder_length(&body, &face, &c, n)?;
    let length = if p["full_length"].as_bool().unwrap_or(true) {
        full
    } else {
        let l = positive(p, "length")?;
        if l > full + 1e-6 {
            return Err(invalid("length", format!("the cylinder is only {} mm long", fmt(full))));
        }
        l
    };
    Ok(Place { back: sub(c.centre, scale(n, length)), u: n, length, body: Some(body), stock: Some(c.radius) })
}

/// The picked face, its body and all faces of that body.
fn end_face(p: &Value) -> Result<(String, Value, Value), PluginError> {
    let item = &p["face"][0];
    let body = item["body"].as_str().ok_or_else(|| invalid("face", "select a face"))?;
    let index = item["index"].as_i64().ok_or_else(|| invalid("face", "select a face"))?;
    let faces = run("model.faces", json!({ "body": body }))?;
    let face = faces["faces"]
        .as_array()
        .and_then(|f| f.iter().find(|x| x["index"].as_i64() == Some(index)))
        .ok_or_else(|| invalid("face", format!("face {index} not found")))?
        .clone();
    if face["surface_type"] != "plane" {
        return Err(invalid("face", "the face must be planar"));
    }
    Ok((body.to_string(), face, faces))
}

struct Cylinder {
    /// Where the axis meets the end face
    centre: V3,
    radius: f64,
    /// Name of its face
    name: Value,
}

/// The largest external cylinder that ends in the planar `face` (outward normal `n`) with its
/// material behind it.
fn cylinder_behind(body: &str, face: &Value, faces: &Value, n: V3) -> Result<Option<Cylinder>, PluginError> {
    let near = run(
        "model.select",
        json!({ "kind": "face", "body": body, "type": "cylinder", "adjacent_to": [face["name"]] }),
    )?;
    let at = v3(&face["point"], "face")?;
    let mut best: Option<Cylinder> = None;
    for m in near["matches"].as_array().into_iter().flatten() {
        let Some(f) = faces["faces"].as_array().and_then(|l| l.iter().find(|x| x["index"] == m["index"])) else {
            continue;
        };
        let origin = v3(&f["cylinder"]["origin"], "face")?;
        let axis = unit(v3(&f["cylinder"]["axis"], "face")?);
        let radius = num(&f["cylinder"]["radius"], "face")?;
        if dot(axis, n).abs() < 0.9999 || best.as_ref().is_some_and(|b| b.radius >= radius) {
            continue;
        }
        let q = v3(&f["point"], "face")?;
        if dot(sub(at, q), n) <= 0.0 {
            continue;
        }
        // External: the outward normal points away from the axis
        let on = run("inspect.classify_points", json!({ "body": body, "points": [q], "face": f["name"] }))?;
        let rel = sub(q, origin);
        let radial = sub(rel, scale(axis, dot(rel, axis)));
        if dot(v3(&on["results"][0]["normal"], "face")?, radial) <= 0.0 {
            continue;
        }
        let centre = add(origin, scale(n, dot(sub(at, origin), n)));
        best = Some(Cylinder { centre, radius, name: f["name"].clone() });
    }
    Ok(best)
}

/// How far the cylinder reaches behind the end face, from its edges.
fn cylinder_length(body: &str, face: &Value, c: &Cylinder, n: V3) -> Result<f64, PluginError> {
    let at = v3(&face["point"], "face")?;
    let edges = run("model.edges", json!({ "body": body }))?;
    let own = run("model.select", json!({ "kind": "edge", "body": body, "adjacent_to": [c.name] }))?;
    let mut length = 0f64;
    for o in own["matches"].as_array().into_iter().flatten() {
        let edge = edges["edges"].as_array().and_then(|l| l.iter().find(|x| x["index"] == o["index"]));
        for key in ["start", "mid", "end"] {
            if let Some(e) = edge {
                length = length.max(dot(sub(at, v3(&e[key], "face")?), n));
            }
        }
    }
    if length > 1e-3 { Ok(length) } else { Err(invalid("face", "the length of the cylinder could not be read")) }
}

/// Unit vector square to `u`, turned about it: at 0° along world X, or along world Y where `u`
/// itself runs along X.
fn turned(u: V3, degrees: f64) -> V3 {
    let w = if u[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let x = unit(sub(w, scale(u, dot(w, u))));
    let (s, c) = degrees.to_radians().sin_cos();
    add(scale(x, c), scale(cross(u, x), s))
}

fn positive(p: &Value, key: &str) -> Result<f64, PluginError> {
    let x = p[key].as_f64().ok_or_else(|| invalid(key, "enter a number"))?;
    if x > 0.0 { Ok(x) } else { Err(invalid(key, "must be greater than 0")) }
}

fn v3(v: &Value, key: &str) -> Result<V3, PluginError> {
    Ok([num(&v[0], key)?, num(&v[1], key)?, num(&v[2], key)?])
}

fn num(v: &Value, key: &str) -> Result<f64, PluginError> {
    v.as_f64().ok_or_else(|| invalid(key, "a number is missing"))
}

fn fmt(x: f64) -> String {
    format!("{}", (x * 100.0).round() / 100.0)
}

fn run(command: &str, args: Value) -> Result<Value, PluginError> {
    let reply = commands::run(command, &args.to_string())?;
    serde_json::from_str(&reply).map_err(|e| invalid(command, e))
}

fn invalid(field: &str, reason: impl ToString) -> PluginError {
    PluginError::InvalidInput(FieldFailure { field: field.into(), reason: reason.to_string() })
}

export!(Plugin);
