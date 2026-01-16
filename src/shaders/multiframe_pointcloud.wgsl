struct VertexInput {
    @location(0) offset: vec2<f32>, // quad vertex offset in -0.5..0.5 range
}

struct InstanceInput {
    @location(1) pos_size: vec4<f32>, // xyz position, w = size in pixels
    @location(2) color_pad: vec4<f32>, // rgb color, pad
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) v_color: vec3<f32>,
}

struct UniformData {
    view_proj: mat4x4<f32>,
    screen: vec4<f32>, // width, height, point_size_pixels (optional), pad
}

@group(0) @binding(0)
var<uniform> uniforms: UniformData;

@vertex
fn vs_main(v: VertexInput, i: InstanceInput) -> VertexOutput {
    var out: VertexOutput;

    // Project instance world position to clip space
    let world_pos = vec4<f32>(i.pos_size.xyz, 1.0);
    let clip = uniforms.view_proj * world_pos;

    // NDC coordinates
    let ndc = clip.xy / clip.w;

    // Determine size in pixels (instance.w if >0 else uniform.screen.z)
    let size_pixels = select(uniforms.screen.z, i.pos_size.w, i.pos_size.w > 0.0);

    // Compute offset in pixels (flip Y because screen Y is typically down)
    let offset_pixels = vec2<f32>(v.offset.x * size_pixels, -v.offset.y * size_pixels);

    // Convert pixel offset to clip-space offset directly: delta_clip = (offset_pixels / screen) * 2.0 * clip.w
    let delta_ndc = (offset_pixels / vec2<f32>(uniforms.screen.x, uniforms.screen.y)) * 2.0;
    let delta_clip = delta_ndc * clip.w;

    out.clip_position = vec4<f32>(clip.xy + delta_clip, clip.z, clip.w);
    out.v_color = i.color_pad.xyz;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // simple color output with slight gamma correction
    let color = pow(in.v_color, vec3<f32>(1.0/2.2));
    return vec4<f32>(color, 1.0);
}