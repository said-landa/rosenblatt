@vertex //marks the function as a vertex shader. The GPU will run it once for each of our triangle’s three vertices.
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> { //gives the function a GPU-provided vertex number. The function returns a four-component position in clip space. The GPU uses that position to determine where the vertex lands on screen.
    let positions = array<vec2<f32>, 3>( //specifies three elements, each holding two 32-bit floating-point coordinates.
        vec2<f32>(0.0, 0.5), //sets vertex 0 on the horizontal centerline and above the middle of the frame. This will be the triangle’s top corner.
        vec2<f32>(-0.5, -0.5), //places vertex 1 left of center and below the midpoint.
        vec2<f32>(0.5, -0.5), //places vertex 2 just as far to the right. Both corners have the same y coordinate, so they form a horizontal base.
    );
    let corner = positions[index];
    return vec4<f32>(corner, 0.0, 1.0);
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 1.0, 0.0, 1.0);
}