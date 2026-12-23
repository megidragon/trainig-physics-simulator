struct Frame {
    camera: mat4x4<f32>,
    sun: mat4x4<f32>,
    eye: vec4<f32>,       // w: distancia a la que el suelo se funde con el fondo
    to_sun: vec4<f32>,
    background: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var shadow_map: texture_depth_2d;
@group(1) @binding(1) var shadow_sampler: sampler_comparison;

struct Vertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // En cápsulas, a qué tapa pertenece el vértice: −1 o 1.
    @location(2) cap: f32,
    // Por instancia. `center.w` es el semilargo que separa las tapas.
    @location(3) center: vec4<f32>,
    @location(4) row_x: vec3<f32>,
    @location(5) row_y: vec3<f32>,
    @location(6) row_z: vec3<f32>,
    // `scale.w` vale 1 en los planos, que se dibujan cuadriculados.
    @location(7) scale: vec4<f32>,
    @location(8) color: vec4<f32>,
}

struct Fragment {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) local: vec2<f32>,
    @location(4) @interpolate(flat) plane: f32,
}

fn rotate(v: Vertex, p: vec3<f32>) -> vec3<f32> {
    return vec3(dot(v.row_x, p), dot(v.row_y, p), dot(v.row_z, p));
}

fn place(v: Vertex) -> vec3<f32> {
    let local = v.position * v.scale.xyz + vec3(0.0, 0.0, v.cap * v.center.w);
    return rotate(v, local) + v.center.xyz;
}

@vertex
fn vs_shadow(v: Vertex) -> @builtin(position) vec4<f32> {
    return frame.sun * vec4(place(v), 1.0);
}

@vertex
fn vs_main(v: Vertex) -> Fragment {
    var out: Fragment;
    out.world = place(v);
    out.clip = frame.camera * vec4(out.world, 1.0);
    out.normal = rotate(v, v.normal / v.scale.xyz);
    out.color = v.color;
    out.local = v.position.xy * v.scale.xy;
    out.plane = v.scale.w;
    return out;
}

// Fracción de luz que llega, suavizada con nueve muestras.
fn sunlight(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    let p = frame.sun * vec4(world + normal * 0.012, 1.0);
    let uv = p.xy * vec2(0.5, -0.5) + 0.5;
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) || p.z > 1.0 {
        return 1.0;
    }
    let texel = 1.0 / vec2<f32>(textureDimensions(shadow_map));
    var sum = 0.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            let offset = vec2(f32(x), f32(y)) * texel;
            sum += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + offset, p.z - 0.0008);
        }
    }
    return sum / 9.0;
}

// Papel milimetrado: una línea cada `step` metros, con grosor constante en pantalla.
fn lines(p: vec2<f32>, step: f32, width: f32) -> f32 {
    let q = p / step;
    let pixel = max(fwidth(q), vec2(1e-6));
    let distance = abs(fract(q - 0.5) - 0.5) / pixel;
    let strength = 1.0 - smoothstep(vec2(width - 0.5), vec2(width + 0.5), distance);
    // Al alejarse, las líneas que ya no se distinguen desaparecen en vez de parpadear.
    let visible = 1.0 - smoothstep(vec2(0.03), vec2(0.25), pixel);
    return max(strength.x * visible.x, strength.y * visible.y);
}

@fragment
fn fs_main(in: Fragment, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    // En las mallas abiertas también se ve la cara de atrás.
    let normal = normalize(select(-in.normal, in.normal, front));
    let light = max(dot(normal, frame.to_sun.xyz), 0.0) * sunlight(in.world, normal);
    let sky = 0.5 + 0.5 * normal.z;
    var color = in.color.rgb;
    if in.plane > 0.5 {
        let paper = mix(frame.background.rgb, vec3(1.0), 0.25);
        let ink = vec3(0.23, 0.50, 0.50);
        let fine = lines(in.local, 0.1, 0.5) * 0.18;
        let grid = max(fine, max(lines(in.local, 1.0, 0.7) * 0.45, lines(in.local, 10.0, 1.1) * 0.6));
        color = mix(paper, ink, grid) * mix(0.72, 1.0, light / max(frame.to_sun.z, 0.1));
        let away = distance(in.world, frame.eye.xyz) / frame.eye.w;
        color = mix(color, frame.background.rgb, smoothstep(0.35, 1.0, away));
    } else {
        color *= mix(vec3(0.34, 0.37, 0.38), vec3(0.56, 0.58, 0.60), sky) + light * vec3(0.52, 0.50, 0.46);
    }
    return vec4(color, 1.0);
}
