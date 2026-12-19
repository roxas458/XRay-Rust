// Compute output uses six contiguous f32 per existing 24-byte Vertex.
struct SkinVertex {
    position: vec4<f32>,
    indices: vec4<u32>,
    weights: vec4<f32>,
    surface: vec4<f32>,
}
struct Settings {
    origin: vec4<f32>,
    rotation: vec4<f32>,
}
@group(0) @binding(0) var<storage, read> rest_vertices: array<SkinVertex>;
@group(0) @binding(1) var<storage, read> joint_matrices: array<mat4x4<f32>>;
@group(0) @binding(2) var<storage, read_write> out_vertices: array<f32>;
@group(0) @binding(3) var<uniform> settings: Settings;

@compute @workgroup_size(64)
fn skin(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&rest_vertices) || i >= arrayLength(&out_vertices)/6u { return; }
    let v = rest_vertices[i];
    let mirrored = vec4<f32>(v.position.x, v.position.y, -v.position.z, 1.0);
    var sum = vec3<f32>(0.0);
    var total = 0.0;
    var valid = true;
    for (var k = 0u; k < 4u; k += 1u) {
        let w = v.weights[k];
        if w > 0.0 {
            let j = v.indices[k];
            if j >= arrayLength(&joint_matrices) { valid = false; break; }
            sum += (joint_matrices[j] * mirrored).xyz * w;
            total += w;
        }
    }
    var p = v.position.xyz;
    if valid && total > 0.0 && all(abs(sum) <= vec3<f32>(3.402823e38)) { p = vec3<f32>(sum.x, sum.y, -sum.z)/total; }
    let s = settings.rotation.x;
    let c = settings.rotation.y;
    let world = settings.origin.xyz + vec3<f32>(c*p.x+s*p.z,p.y,-s*p.x+c*p.z);
    let offset = i*6u;
    out_vertices[offset] = world.x;
    out_vertices[offset+1u] = world.y;
    out_vertices[offset+2u] = world.z;
    out_vertices[offset+3u] = v.surface.x;
    out_vertices[offset+4u] = v.surface.y;
    out_vertices[offset+5u] = v.surface.z;
}
