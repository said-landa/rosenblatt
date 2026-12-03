struct Camera {
    view_projection: mat4x4<f32>,
    eye: vec4<f32>,
    sky: vec4<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
}

@vertex
fn vs_main(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
) -> VertexOutput {
    return VertexOutput(camera.view_projection * vec4<f32>(position, 1.0), position, normal, color);
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let sun = normalize(vec3<f32>(-0.55, 0.86, 0.34));
    let diffuse = max(dot(normalize(input.normal), sun), 0.0);
    let lit = input.color * (0.54 + 0.44 * diffuse);
    let fog = smoothstep(11.0, 33.0, distance(input.world_position, camera.eye.xyz));
    return vec4<f32>(mix(lit, camera.sky.rgb, fog), 1.0);
}
