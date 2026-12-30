//! Internal hexagon: a socket sunk into a planar face, on the axis of the part.
use super::*;

/// Socket head cap screws to ISO 4762: head diameter, wrench size and socket depth, in mm.
const HEADS: [[f64; 3]; 18] = [
    [3.0, 1.5, 0.7],
    [3.8, 1.5, 1.0],
    [4.5, 2.0, 1.1],
    [5.5, 2.5, 1.3],
    [7.0, 3.0, 2.0],
    [8.5, 4.0, 2.5],
    [10.0, 5.0, 3.0],
    [13.0, 6.0, 4.0],
    [16.0, 8.0, 5.0],
    [18.0, 10.0, 6.0],
    [21.0, 12.0, 7.0],
    [24.0, 14.0, 8.0],
    [30.0, 17.0, 10.0],
    [36.0, 19.0, 12.0],
    [45.0, 22.0, 15.5],
    [54.0, 27.0, 19.0],
    [63.0, 32.0, 24.0],
    [72.0, 36.0, 28.0],
];

/// Material that must remain around and below the socket.
const MARGIN: f64 = 0.1;

/// Suggests wrench size and depth for the picked face. Neither has a default in the manifest, so a
/// size among the values was typed: the depth then follows it.
pub fn suggest(p: &Value) -> Result<Value, PluginError> {
    if !p["face"][0].is_object() {
        return Ok(json!({}));
    }
    let Ok((body, face, faces)) = end_face(p) else {
        return Ok(json!({}));
    };
    let n = unit(v3(&face["plane_normal"], "face")?);
    let cylinder = cylinder_behind(&body, &face, &faces, n)?;
    let head = cylinder.as_ref().and_then(|c| HEADS.iter().rev().find(|h| h[0] <= 2.0 * c.radius + FIT));
    let size = match (&cylinder, head) {
        (None, _) => json!({ "hint": "No cylinder ends in this face: enter the size" }),
        (Some(c), None) => json!({ "hint": format!("No standard size for a head of Ø {} mm: enter the size", fmt(2.0 * c.radius)) }),
        (Some(c), Some(h)) => json!({
            "default": h[1],
            "hint": format!("Cap screw size for a head of Ø {} mm: {} mm", fmt(2.0 * c.radius), fmt(h[1]))
        }),
    };
    let depth = match p["af"].as_f64().filter(|af| *af > 0.0) {
        Some(af) => HEADS.iter().rev().find(|h| (h[1] - af).abs() < 1e-6),
        None => head,
    };
    let depth = match depth {
        Some(h) => json!({ "default": h[2], "hint": format!("Usual for wrench size {} mm: {} mm", fmt(h[1]), fmt(h[2])) }),
        None => json!({ "hint": "No usual depth for this size: enter the depth" }),
    };
    Ok(json!({ "af": size, "depth": depth }))
}

pub fn socket(p: &Value) -> Result<Value, PluginError> {
    let size = positive(p, "af")?;
    let depth = positive(p, "depth")?;
    let clearance = num(&p["clearance"], "clearance")?;
    if clearance < 0.0 {
        return Err(invalid("clearance", "must be 0 or more"));
    }
    let af = size + clearance;
    let corner = corner_reach(af, 0.0);

    // Countersink: a cone that opens from the corners to `mouth` at the face. Its profile starts just
    // inside the flats, where the socket is already empty.
    let sink = p["countersink"].as_bool().unwrap_or(true);
    let (mut mouth, mut sink_depth, mut angle) = (corner, 0.0, 0.0);
    let inner = af / 2.0 * 0.98;
    if sink {
        angle = num(&p["countersink_angle"], "countersink_angle")?;
        if !(30.0..=150.0).contains(&angle) {
            return Err(invalid("countersink_angle", "must be between 30° and 150°"));
        }
        let step = num(&p["step"], "step")?;
        if step < 0.0 {
            return Err(invalid("step", "must be 0 or more"));
        }
        mouth = corner + step;
        sink_depth = (mouth - inner) / (angle / 2.0).to_radians().tan();
        if sink_depth > depth {
            return Err(invalid("depth", format!("the countersink alone is {} mm deep: make the socket deeper", fmt(sink_depth))));
        }
    }
    // Drill point: a 120° cone below the bottom, as wide as the socket across its flats
    let tip = match p["bottom"].as_str() {
        Some("flat") => 0.0,
        Some("drill") => af / 2.0 * 30f64.to_radians().tan(),
        _ => return Err(invalid("bottom", "flat or drill")),
    };

    let (body, face, faces) = end_face(p)?;
    let n = unit(v3(&face["plane_normal"], "face")?);
    let centre = match cylinder_behind(&body, &face, &faces, n)? {
        Some(c) => c.centre,
        None => v3(&face["centroid"], "face")?,
    };
    let u = scale(n, -1.0); // into the material
    let e = turned(u, p["rotation"].as_f64().unwrap_or(0.0));
    let g = cross(u, e);

    // Check: nothing stands on the face, material around the mouth and the corners and below the socket
    let at = |x: f64, r: f64, w: f64| {
        let (s, c) = w.to_radians().sin_cos();
        add(add(centre, scale(u, x)), add(scale(e, r * c), scale(g, r * s)))
    };
    let mut points = vec![at(-0.05, 0.0, 0.0), at(0.05, 0.0, 0.0), at(depth + tip + MARGIN, 0.0, 0.0)];
    for i in 0..6 {
        points.push(at(depth + MARGIN, corner, 30.0 + 60.0 * f64::from(i)));
    }
    for i in 0..12 {
        points.push(at(0.01, mouth + MARGIN, 30.0 * f64::from(i)));
    }
    for i in 0..6 {
        let w = 30.0 + 60.0 * f64::from(i);
        points.push(at(depth / 2.0, corner + MARGIN, w));
        points.push(at(depth - 0.01, corner + MARGIN, w));
    }
    let probe = run("inspect.classify_points", json!({ "body": body, "points": points }))?;
    let inside = |i: usize| probe["results"][i]["class"] == "inside";
    if inside(0) {
        return Err(invalid("face", "something stands on the middle of this face: select a free end face"));
    }
    if !(9..points.len()).all(inside) {
        return Err(invalid(
            "af",
            format!("the socket does not fit: it is Ø {} mm wide at the face and needs material around it", fmt(2.0 * mouth)),
        ));
    }
    // With a bore on the axis there is no material below the middle, only below the corners
    if !(3..9).all(inside) || (inside(1) && !inside(2)) {
        return Err(invalid("depth", format!("the part is too short for a socket {} mm deep", fmt(depth + tip))));
    }

    let name = free_name(
        &format!("Hex socket {} mm", fmt(size)),
        &["", " Sketch", " Countersink", " Countersink Sketch", " Drill point", " Drill point Sketch"],
    )?;
    let sketch = run(
        "sketch.create",
        json!({ "plane": { "origin": centre, "x_dir": e, "y_dir": g }, "name": format!("{name} Sketch") }),
    )?;
    draw_hexagon(af, 0.0)?;
    run("sketch.finish", json!({}))?;
    let made = run(
        "solid.extrude",
        json!({ "sketch": sketch["sketch"], "distance": depth, "direction": "positive", "operation": "cut",
            "targets": [body], "name": name }),
    )?;
    let mut features = vec![made["feature"].clone()];

    // Axial sections: x from the face into the material, y radial
    let mut turn = |title: String, points: Value| -> Result<(), PluginError> {
        let sketch = run(
            "sketch.create",
            json!({ "plane": { "origin": centre, "x_dir": u, "y_dir": e }, "name": format!("{title} Sketch") }),
        )?;
        run("sketch.line", json!({ "points": points, "closed": true }))?;
        run("sketch.finish", json!({}))?;
        let cut = run(
            "solid.revolve",
            json!({ "sketch": sketch["sketch"], "axis": { "type": "sketch_axis", "axis": "x" }, "operation": "cut",
                "targets": [body], "name": title }),
        )?;
        features.push(cut["feature"].clone());
        Ok(())
    };
    if sink {
        turn(format!("{name} Countersink"), json!([[0.0, inner], [0.0, mouth], [sink_depth, inner]]))?;
    }
    if tip > 0.0 {
        turn(format!("{name} Drill point"), json!([[depth, 0.0], [depth, af / 2.0], [depth + tip, 0.0]]))?;
    }
    Ok(json!({
        "features": features, "name": name, "body": body, "wrench_size": size, "across_flats": af, "depth": depth,
        "total_depth": depth + tip, "mouth_d": 2.0 * mouth, "countersink_angle": angle
    }))
}
