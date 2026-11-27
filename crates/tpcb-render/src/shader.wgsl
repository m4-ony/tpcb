struct CameraUniform {
    view_proj: mat4x4<f32>,
    eye_pos: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u_cam: CameraUniform;

struct VertexInput {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) pbr: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) pbr: vec4<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_pos = u_cam.view_proj * vec4<f32>(in.pos, 1.0);
    out.world_pos = in.pos;
    out.normal = in.normal;
    out.color = in.color;
    out.pbr = in.pbr;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let v = normalize(u_cam.eye_pos.xyz - in.world_pos);

    let metallic = clamp(in.pbr.x, 0.0, 1.0);
    let roughness = clamp(in.pbr.y, 0.05, 1.0);
    let emissive = in.pbr.z;

    // Key studio light + cool rim fill light + hemisphere ambient
    let key_dir = normalize(vec3<f32>(0.52, 0.88, 0.44));
    let fill_dir = normalize(vec3<f32>(-0.65, 0.45, -0.55));

    let ndl_key = max(dot(n, key_dir), 0.0);
    let ndl_fill = max(dot(n, fill_dir), 0.0);

    let hemi = mix(vec3<f32>(0.11, 0.12, 0.15), vec3<f32>(0.30, 0.33, 0.38), n.y * 0.5 + 0.5);
    let diffuse_albedo = in.color.rgb * (1.0 - metallic * 0.72);

    // Blinn-Phong / microfacet-inspired specular highlight
    let h_key = normalize(key_dir + v);
    let shininess = mix(96.0, 8.0, roughness);
    let spec_strength = mix(0.06, 0.85, metallic) * (1.15 - roughness * 0.65);
    let spec = pow(max(dot(n, h_key), 0.0), shininess) * spec_strength;
    let spec_color = mix(vec3<f32>(1.0), in.color.rgb, metallic);

    var lit = diffuse_albedo * (hemi + ndl_key * vec3<f32>(0.98, 0.96, 0.92) + ndl_fill * vec3<f32>(0.25, 0.32, 0.44))
            + spec_color * spec * ndl_key;

    // Subtle ground contact darkening near y = 0
    let ground_ao = clamp(in.world_pos.y * 350.0 + 0.72, 0.72, 1.0);
    lit = lit * ground_ao;

    // Add emissive glow for active pins, LEDs & pulsed wires
    lit = lit + in.color.rgb * emissive;

    // Soft Reinhard-ACES hybrid tone map so bright LEDs bloom cleanly without harsh clipping
    let mapped = lit / (lit + vec3<f32>(0.85));
    let boosted = pow(clamp(mapped * 1.32, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(0.92));

    return vec4<f32>(boosted, in.color.a);
}
