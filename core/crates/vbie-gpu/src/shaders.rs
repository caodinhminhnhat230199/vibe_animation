//! Validated WGSL shader sources for the GPU draw-list pipeline (ADR-0014).

pub const FILL_WGSL: &str = r#"
struct Uniforms {
  mvp: mat4x4<f32>,
  color: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: Uniforms;

struct VertexIn {
  @location(0) pos: vec2<f32>,
};

struct VertexOut {
  @builtin(position) clip_pos: vec4<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
  var out: VertexOut;
  out.clip_pos = uniforms.mvp * vec4<f32>(in.pos, 0.0, 1.0);
  return out;
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
  return vec4<f32>(uniforms.color.rgb * uniforms.color.a, uniforms.color.a);
}
"#;

pub const GRADIENT_WGSL: &str = r#"
struct GradientUniforms {
  mvp: mat4x4<f32>,
  p0: vec2<f32>,
  p1: vec2<f32>,
  kind: u32,
  stop_count: u32,
};

@group(0) @binding(0)
var<uniform> grad: GradientUniforms;

struct Stop {
  offset: f32,
  _pad: vec3<f32>,
  color: vec4<f32>,
};

@group(0) @binding(1)
var<storage, read> stops: array<Stop>;

struct VertexIn {
  @location(0) pos: vec2<f32>,
};

struct VertexOut {
  @builtin(position) clip_pos: vec4<f32>,
  @location(0) local_pos: vec2<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
  var out: VertexOut;
  out.clip_pos = grad.mvp * vec4<f32>(in.pos, 0.0, 1.0);
  out.local_pos = in.pos;
  return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
  var t: f32 = 0.0;
  if (grad.kind == 0u) {
    let dir = grad.p1 - grad.p0;
    let len2 = max(dot(dir, dir), 1e-6);
    t = clamp(dot(in.local_pos - grad.p0, dir) / len2, 0.0, 1.0);
  } else {
    let r = max(grad.p1.x, 1e-6);
    t = clamp(length(in.local_pos - grad.p0) / r, 0.0, 1.0);
  }
  if (grad.stop_count == 0u) {
    return vec4<f32>(0.0);
  }
  var c = stops[0].color;
  for (var i: u32 = 1u; i < grad.stop_count; i = i + 1u) {
    let prev = stops[i - 1u];
    let curr = stops[i];
    if (t >= prev.offset && t <= curr.offset) {
      let span = max(curr.offset - prev.offset, 1e-5);
      c = mix(prev.color, curr.color, (t - prev.offset) / span);
    } else if (t > curr.offset) {
      c = curr.color;
    }
  }
  return vec4<f32>(c.rgb * c.a, c.a);
}
"#;

pub const BLUR_WGSL: &str = r#"
struct BlurParams {
  direction: vec2<f32>,
  sigma: f32,
  radius: i32,
};

@group(0) @binding(0)
var<uniform> params: BlurParams;
@group(0) @binding(1)
var src_tex: texture_2d<f32>;
@group(0) @binding(2)
var dst_tex: texture_storage_2d<rgba8unorm, write>;

@compute @workgroup_size(8, 8, 1)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
  let dims = vec2<i32>(textureDimensions(src_tex));
  let coord = vec2<i32>(gid.xy);
  if (coord.x >= dims.x || coord.y >= dims.y) {
    return;
  }
  var acc = vec4<f32>(0.0);
  var wsum: f32 = 0.0;
  let inv_two_sigma2 = 1.0 / max(2.0 * params.sigma * params.sigma, 1e-4);
  for (var k: i32 = -params.radius; k <= params.radius; k = k + 1) {
    let sample_xy = coord + vec2<i32>(vec2<f32>(f32(k)) * params.direction);
    let in_bounds = sample_xy.x >= 0 && sample_xy.y >= 0 && sample_xy.x < dims.x && sample_xy.y < dims.y;
    let px = select(vec4<f32>(0.0), textureLoad(src_tex, sample_xy, 0), in_bounds);
    let w = exp(-f32(k * k) * inv_two_sigma2);
    acc = acc + px * w;
    wsum = wsum + w;
  }
  textureStore(dst_tex, coord, acc / max(wsum, 1e-5));
}
"#;

pub const SHADOW_GLOW_WGSL: &str = r#"
struct ShadowParams {
  offset: vec2<f32>,
  tint: vec4<f32>,
  mode: u32,
  _pad: u32,
};

@group(0) @binding(0)
var<uniform> params: ShadowParams;
@group(0) @binding(1)
var base_tex: texture_2d<f32>;
@group(0) @binding(2)
var blur_alpha_tex: texture_2d<f32>;
@group(0) @binding(3)
var dst_tex: texture_storage_2d<rgba8unorm, write>;

@compute @workgroup_size(8, 8, 1)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
  let dims = vec2<i32>(textureDimensions(base_tex));
  let coord = vec2<i32>(gid.xy);
  if (coord.x >= dims.x || coord.y >= dims.y) {
    return;
  }
  let base = textureLoad(base_tex, coord, 0);
  let sample_xy = coord - vec2<i32>(params.offset);
  let in_bounds = sample_xy.x >= 0 && sample_xy.y >= 0 && sample_xy.x < dims.x && sample_xy.y < dims.y;
  let shifted_a = select(0.0, textureLoad(blur_alpha_tex, sample_xy, 0).a, in_bounds);
  if (params.mode == 0u) {
    let eff_a = shifted_a * params.tint.a;
    let behind = 1.0 - base.a;
    let out_col = vec4<f32>(
      clamp(base.rgb + params.tint.rgb * eff_a * behind, vec3<f32>(0.0), vec3<f32>(1.0)),
      clamp(base.a + eff_a * behind, 0.0, 1.0),
    );
    textureStore(dst_tex, coord, out_col);
  } else {
    let inv_a = 1.0 - shifted_a;
    let sa = inv_a * params.tint.a * base.a;
    let out_rgb = clamp(params.tint.rgb * sa + base.rgb * (1.0 - sa), vec3<f32>(0.0), vec3<f32>(1.0));
    textureStore(dst_tex, coord, vec4<f32>(out_rgb, base.a));
  }
}
"#;

pub fn all_shaders() -> [(&'static str, &'static str); 4] {
    [
        ("fill", FILL_WGSL),
        ("gradient", GRADIENT_WGSL),
        ("blur", BLUR_WGSL),
        ("shadow_glow", SHADOW_GLOW_WGSL),
    ]
}
