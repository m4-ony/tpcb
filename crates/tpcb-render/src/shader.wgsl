struct CameraUniform {
    view_proj: mat4x4<f32>,
    eye_pos: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u_cam: CameraUniform;

@group(1) @binding(0)
var t_albedo: texture_2d<f32>;

@group(1) @binding(1)
var s_albedo: sampler;

struct VertexInput {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) pbr: vec4<f32>,
    @location(4) uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) pbr: vec4<f32>,
    @location(4) uv: vec2<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_pos = u_cam.view_proj * vec4<f32>(in.pos, 1.0);
    out.world_pos = in.pos;
    out.normal = in.normal;
    out.color = in.color;
    out.pbr = in.pbr;
    out.uv = in.uv;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let v = normalize(u_cam.eye_pos.xyz - in.world_pos);

    let tex_sample = textureSample(t_albedo, s_albedo, in.uv);
    if tex_sample.a < 0.5 {
        discard;
    }
    let base_rgb = in.color.rgb * tex_sample.rgb;
    let alpha = in.color.a * tex_sample.a;

    // Encode perfboard pad metallicity automatically when textured bright silver appears on dark FR4
    let luma = dot(tex_sample.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let metallic = clamp(max(in.pbr.x, select(0.0, 0.88, in.pbr.w > 0.5 && luma > 0.45)), 0.0, 1.0);
    let roughness = clamp(select(in.pbr.y, 0.22, in.pbr.w > 0.5 && luma > 0.45), 0.05, 1.0);
    let emissive = in.pbr.z;

    let key_dir = normalize(vec3<f32>(0.48, 0.90, 0.42));
    let fill_dir = normalize(vec3<f32>(-0.62, 0.48, -0.52));
    let bot_key_dir = normalize(vec3<f32>(-0.38, -0.90, 0.36));
    let bot_fill_dir = normalize(vec3<f32>(0.56, -0.46, -0.50));

    let ndl_key = max(dot(n, key_dir), 0.0);
    let ndl_fill = max(dot(n, fill_dir), 0.0);
    let ndl_bot_key = max(dot(n, bot_key_dir), 0.0);
    let ndl_bot_fill = max(dot(n, bot_fill_dir), 0.0);

    let hemi = mix(vec3<f32>(0.18, 0.20, 0.23), vec3<f32>(0.28, 0.30, 0.34), n.y * 0.5 + 0.5);
    let diffuse_albedo = base_rgb * (1.0 - metallic * 0.72);

    let h_key = normalize(key_dir + v);
    let h_bot = normalize(bot_key_dir + v);
    let shininess = mix(112.0, 10.0, roughness);
    let spec_strength = mix(0.05, 0.90, metallic) * (1.15 - roughness * 0.65);
    let spec = pow(max(dot(n, h_key), 0.0), shininess) * spec_strength;
    let spec_bot = pow(max(dot(n, h_bot), 0.0), shininess) * spec_strength;
    let spec_color = mix(vec3<f32>(1.0), base_rgb, metallic);

    var lit = diffuse_albedo * (
        hemi
        + ndl_key * vec3<f32>(0.98, 0.97, 0.95)
        + ndl_fill * vec3<f32>(0.24, 0.28, 0.36)
        + ndl_bot_key * vec3<f32>(0.88, 0.90, 0.94)
        + ndl_bot_fill * vec3<f32>(0.22, 0.25, 0.32)
    ) + spec_color * (spec * ndl_key + spec_bot * ndl_bot_key);

    lit = lit + base_rgb * emissive;

    let mapped = lit / (lit + vec3<f32>(0.85));
    let boosted = pow(clamp(mapped * 1.30, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(0.92));

    return vec4<f32>(boosted, alpha);
}
