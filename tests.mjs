// Writes package/tests: designs (built with solidcraft-cli) and cases. Run: node tests.mjs
// The expected volumes are integrated here, independently of the plugin.
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const T = join(import.meta.dirname, "package", "tests");
const cli = process.env.SOLIDCRAFT_CLI ?? "solidcraft-cli";

// Volume of a hexagon (long edges rounded with round, corners cut off at rMax) less its conical chamfers
function hexagon(af, length, ends = 0, angle = 15, step = 0.2, rMax = Infinity, round = 0) {
  const n = 200000, h = Math.PI / 6 / n, r0 = af / 2 - step, t = Math.tan(angle * Math.PI / 180);
  let v = 0;
  for (let i = 0; i < n; i++) { // one of 12 equal sectors of 30 degrees, midpoint rule
    const a = (i + 0.5) * h; // from the middle of a flat to a corner
    let R = af / 2 / Math.cos(a);
    if (af / 2 * Math.tan(a) > (af / 2 - round) * Math.tan(Math.PI / 6)) { // on the rounded corner
      const c = (af / 2 - round) / Math.cos(Math.PI / 6), f = Math.PI / 6 - a;
      R = c * Math.cos(f) + Math.sqrt(round ** 2 - (c * Math.sin(f)) ** 2);
    }
    R = Math.min(R, rMax);
    const ring = (R ** 3 - r0 ** 3) / 3 - r0 * (R * R - r0 * r0) / 2;
    v += (R * R / 2 * length - ends * t * ring) * h;
  }
  return 12 * v;
}

function design(name, ...steps) {
  const dir = mkdtempSync(join(tmpdir(), "hex-"));
  const file = join(dir, "steps.json");
  writeFileSync(file, JSON.stringify(steps.map(s => s.command ? s : { command: "solid.cylinder", params: s })));
  execFileSync(cli, ["run", file, "--save", join(T, name + ".sc")]);
  rmSync(dir, { recursive: true });
}

function socket(name, design, params, expect) {
  test(name, design, { clearance: 0.1, countersink: true, countersink_angle: 90, step: 0.2, bottom: "flat", ...params }, expect, "socket");
}

// Volume of a hex socket with its countersink (included angle, step outside the corners) and drill point
function pocket(af, depth, angle = 0, step = 0, drill = false) {
  const n = 200000, h = Math.PI / 6 / n, R = af / Math.sqrt(3) + step;
  let v = 0;
  for (let i = 0; angle && i < n; i++) {
    const b = af / 2 / Math.cos((i + 0.5) * h);
    v += (R ** 3 / 6 - R * b * b / 2 + b ** 3 / 3) / Math.tan(angle * Math.PI / 360) * h;
  }
  return af * af * Math.sqrt(3) / 2 * depth + 12 * v + (drill ? Math.PI * (af / 2) ** 3 * Math.tan(Math.PI / 6) / 3 : 0);
}

function test(name, design, { face, ...params }, { volume, message, reply }, entry = "hexagon") {
  const p = entry === "socket" ? params : { make: "cut", af: 16, full_length: true, length: 5, chamfer: "front", angle: 15, step: 0.2, ...params };
  if (p.af === null) delete p.af; // left to the suggestion
  if (face !== undefined) p.face = [{ kind: "face", body: "Body1", index: face }];
  const expect = message
    ? { error: "invalid_input", message }
    : { model: { body_count: 1, total: { volume_mm3: volume } }, ...(reply && { reply: { result: reply } }) };
  writeFileSync(join(T, name + ".json"),
    JSON.stringify({ entry, ...(design && { design: design + ".sc" }), params: p, expect }, null, 2) + "\n");
}

// collar: Ø10 x 10 shaft with a Ø20 x 5 collar (faces: 4 collar top, 0 collar underside, 2 shaft end)
design("collar", { base: [0, 0, 0], radius: 5, height: 10, operation: "new" },
  { base: [0, 0, 10], radius: 10, height: 5, operation: "join" });
design("skew", { base: [3, -4, 5], axis: [1, 1, 1], radius: 9, height: 30, operation: "new" });
// pin: Ø10 x 15 pin on a Ø20 x 20 collar; features already named as the plugin names its own
// (faces: 1 pin end, 0 collar underside)
design("pin", { base: [0, 0, 0], radius: 5, height: 20, operation: "new", name: "Hexagon 16 mm" },
  { base: [0, 0, 15], radius: 10, height: 20, operation: "join", name: "hexagon 8 mm chamfer 15° sketch" });
design("d15", { base: [0, 0, 0], radius: 7.5, height: 10, operation: "new" });
const shaft = Math.PI * 250, collar = Math.PI * 500;

test("cut-back", "collar", { face: 4, chamfer: "back" }, { volume: shaft + hexagon(16, 5, 1), reply: { length: 5, chamfer_circle_d: 15.6 } });
test("cut-front-ring", "collar", { face: 0 }, { volume: shaft + hexagon(16, 5, 1) });
test("cut-both-30", "collar", { face: 4, chamfer: "both", angle: 30, step: 0.5 }, { volume: shaft + hexagon(16, 5, 2, 30, 0.5) });
test("cut-none", "collar", { face: 4, af: 17, chamfer: "none" }, { volume: shaft + hexagon(17, 5) });
test("add-front", "collar", { make: "add", face: 2, af: 8, length: 6 }, { volume: shaft + collar + hexagon(8, 6, 1) });
test("add-both", "collar", { make: "add", face: 4, af: 24, length: 10, chamfer: "both", rotation: 30 }, { volume: shaft + collar + hexagon(24, 10, 2) });
test("new-both", null, { make: "new", af: 13, length: 8, chamfer: "both" }, { volume: hexagon(13, 8, 2) });
test("skew-part-rounded", "skew", { face: 1, full_length: false, length: 12, chamfer: "both" }, { volume: Math.PI * 81 * 18 + hexagon(16, 12, 2, 15, 0.2, 9) });
const pin = Math.PI * (25 * 15 + 100 * 20);
test("second-add-pin-end", "pin", { make: "add", face: 1 }, { volume: pin + hexagon(16, 5, 1), reply: { name: "Hexagon 16 mm (2)" } });
test("second-add-collar", "pin", { make: "add", face: 0 }, { volume: pin + hexagon(16, 5, 1) - Math.PI * 125, reply: { name: "Hexagon 16 mm (2)" } });
test("second-cut-pin", "pin", { face: 1, af: 8 }, { volume: Math.PI * 2000 + hexagon(8, 15, 1, 15, 0.2, 5), reply: { name: "Hexagon 8 mm (2)" } });
test("auto-collar", "collar", { face: 4, af: null, chamfer: "back" }, { volume: shaft + hexagon(17, 5, 1), reply: { wrench_size: 17 } });
test("auto-ring", "collar", { face: 0, af: null }, { volume: shaft + hexagon(17, 5, 1), reply: { wrench_size: 17 } });
test("auto-pin", "collar", { face: 2, af: null }, { volume: collar + hexagon(8, 10, 1, 15, 0.2, 5), reply: { wrench_size: 8 } });
test("auto-add-pin", "collar", { make: "add", face: 2, af: null, length: 6 }, { volume: shaft + collar + hexagon(8, 6, 1), reply: { wrench_size: 8 } });
test("auto-skew", "skew", { face: 1, af: null }, { volume: hexagon(15, 30, 1), reply: { wrench_size: 15 } });
test("auto-d15", "d15", { face: 1, af: null, chamfer: "both" }, { volume: hexagon(13, 10, 2, 15, 0.2, 7.5), reply: { wrench_size: 13 } });
test("round-cut", "collar", { face: 4, corner_radius: 1, chamfer: "both", angle: 25 }, { volume: shaft + hexagon(16, 5, 2, 25, 0.2, Infinity, 1), reply: { corner_radius: 1 } });
test("round-add", "collar", { make: "add", face: 4, af: 24, length: 10, corner_radius: 3, angle: 25 }, { volume: shaft + collar + hexagon(24, 10, 1, 25, 0.2, Infinity, 3) });
test("round-skew-cylinder-cuts-corner", "skew", { face: 1, af: 17, corner_radius: 0.5, chamfer: "none" }, { volume: hexagon(17, 30, 0, 25, 0.2, 9, 0.5) });
test("round-auto", "d15", { face: 1, af: null, corner_radius: 5, angle: 25 }, { volume: hexagon(14, 10, 1, 25, 0.2, Infinity, 5), reply: { wrench_size: 14 } });
test("round-new", null, { make: "new", af: 13, length: 8, corner_radius: 0.2, chamfer: "both", angle: 25 }, { volume: hexagon(13, 8, 2, 25, 0.2, Infinity, 0.2) });
test("err-round", "collar", { face: 4, corner_radius: 8 }, { message: "less than half the wrench size" });
test("err-too-large", "collar", { face: 4, af: 20 }, { message: "does not fit into the cylinder" });
test("err-too-short", "collar", { face: 4, chamfer: "both", angle: 70 }, { message: "too short" });
test("err-length", "collar", { face: 4, full_length: false, length: 6 }, { message: "only 5 mm long" });
test("err-not-planar", "collar", { face: 3 }, { message: "must be planar" });
test("err-step", "collar", { face: 4, step: 8 }, { message: "less than half" });
// screw: Ø13 x 8 head on a Ø8 x 20 shank (faces found below); bored: Ø20 x 20 with a Ø5 bore
design("screw", { base: [0, 0, 0], radius: 4, height: 20, operation: "new" }, { base: [0, 0, 20], radius: 6.5, height: 8, operation: "join" });
design("bored", { base: [0, 0, 0], radius: 10, height: 20, operation: "new" }, { base: [0, 0, 0], radius: 2.5, height: 20, operation: "cut", name: "hex socket 10 mm countersink" });
design("block", { command: "solid.box", params: { length: 30, width: 20, height: 15 } });
const screw = Math.PI * (16 * 20 + 6.5 ** 2 * 8), top = 4;
socket("socket-auto", "screw", { face: top }, { volume: screw - pocket(6.1, 4, 90, 0.2), reply: { wrench_size: 6, depth: 4 } });
socket("socket-auto-depth", "screw", { face: top, af: 5 }, { volume: screw - pocket(5.1, 3, 90, 0.2), reply: { wrench_size: 5, depth: 3 } });
socket("socket-drill", "screw", { face: top, countersink_angle: 120, step: 0.5, bottom: "drill" }, { volume: screw - pocket(6.1, 4, 120, 0.5, true) });
socket("socket-plain", "screw", { face: top, clearance: 0, countersink: false, rotation: 15 }, { volume: screw - pocket(6, 4) });
socket("socket-skew", "skew", { face: 1, bottom: "drill" }, { volume: Math.PI * 81 * 30 - pocket(10.1, 6, 90, 0.2, true), reply: { wrench_size: 10, depth: 6 } });
socket("socket-second", "skew", { face: 2, af: 8, depth: 9 }, { volume: Math.PI * 81 * 30 - pocket(8.1, 9, 90, 0.2) });
socket("socket-bored-second-name", "bored", { face: 1 }, { volume: Math.PI * (93.75 * 20 + 6.25 * 6) - pocket(10.1, 6, 90, 0.2), reply: { wrench_size: 10, name: "Hex socket 10 mm (2)" } });
socket("socket-block", "block", { face: 0, af: 8, depth: 5 }, { volume: 9000 - pocket(8.1, 5, 90, 0.2) });
socket("err-socket-no-size", "block", { face: 0 }, { message: "is required" });
socket("err-socket-wall", "screw", { face: top, af: 11, depth: 4 }, { message: "does not fit" });
socket("err-socket-deep", "screw", { face: top, af: 6, depth: 28 }, { message: "too short" });
socket("err-socket-shank", "screw", { face: 0 }, { message: "something stands" });
socket("err-socket-shallow", "screw", { face: top, depth: 0.5 }, { message: "make the socket deeper" });
console.log("cut-back expected", shaft + hexagon(16, 5, 1), "(measured on the hand-made part: 1890.473878)");
