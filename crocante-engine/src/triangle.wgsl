struct VertexOutput {
    @builtin(position) position: vec4<f32>,
}

@vertex //marks the function as a vertex shader. The GPU will run it once for each of our triangle’s three vertices.
fn vs_main(@location(0) position: vec2<f32>) -> @builtin(position) vec4<f32> { //gives the function a GPU-provided vertex number. The function returns a four-component position in clip space. The GPU uses that position to determine where the vertex lands on screen.
    return vec4<f32>(position, 0.0, 1.0);
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 1.0, 0.0, 1.0);
}