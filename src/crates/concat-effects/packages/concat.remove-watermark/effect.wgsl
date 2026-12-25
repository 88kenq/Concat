struct Params { left: f32, top: f32, width: f32, height: f32 }

// The light just outside one side of the box, a few taps along that side
// and a few pixels out, so one odd pixel on the rim does not streak across
// the whole fill.
fn rim(at: vec2<f32>, out: vec2<f32>) -> vec4<f32> {
    let along = vec2<f32>(abs(out.y), abs(out.x));
    var sum = vec4<f32>(0.0);
    for (var i = -2; i <= 2; i++) {
        for (var j = 1; j <= 3; j++) {
            let p = at + out * (f32(j) * 2.0) + along * (f32(i) * 2.0);
            sum += sample_premultiplied(p / frame.size);
        }
    }
    return sum / 15.0;
}

// A boxed logo filled from the picture around it: inside the box each pixel
// is a blend of the light just outside the four sides, each side weighed by
// how near it is, so the fill meets the picture at every side. A side that
// lies on the frame's own edge has no picture past it and is left out.
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let p = uv * frame.size;
    let x0 = params.left / 100.0 * frame.size.x;
    let y0 = params.top / 100.0 * frame.size.y;
    let x1 = min(x0 + params.width / 100.0 * frame.size.x, frame.size.x);
    let y1 = min(y0 + params.height / 100.0 * frame.size.y, frame.size.y);
    if (p.x < x0 || p.x > x1 || p.y < y0 || p.y > y1) {
        return c;
    }
    var wl = 1.0 / (p.x - x0 + 1.0);
    var wr = 1.0 / (x1 - p.x + 1.0);
    var wt = 1.0 / (p.y - y0 + 1.0);
    var wb = 1.0 / (y1 - p.y + 1.0);
    if (x0 < 8.0) { wl = 0.0; }
    if (x1 > frame.size.x - 8.0) { wr = 0.0; }
    if (y0 < 8.0) { wt = 0.0; }
    if (y1 > frame.size.y - 8.0) { wb = 0.0; }
    let total = wl + wr + wt + wb;
    if (total <= 0.0) {
        return c;
    }
    let sum = rim(vec2<f32>(x0, p.y), vec2<f32>(-1.0, 0.0)) * wl
        + rim(vec2<f32>(x1, p.y), vec2<f32>(1.0, 0.0)) * wr
        + rim(vec2<f32>(p.x, y0), vec2<f32>(0.0, -1.0)) * wt
        + rim(vec2<f32>(p.x, y1), vec2<f32>(0.0, 1.0)) * wb;
    let mean = sum / total;
    return vec4<f32>(mean.rgb / max(mean.a, 1e-6), mean.a);
}
