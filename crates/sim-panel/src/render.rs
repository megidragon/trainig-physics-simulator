//! Dibuja la escena en una textura que egui muestra como imagen.

use std::{
    f32::consts::{PI, TAU},
    ops::Range,
    sync::{Arc, Weak},
};

use eframe::{egui_wgpu::RenderState, wgpu};
use glam::{
    Mat3, Mat4, Quat, Vec3,
    camera::rh::{proj, view},
};
use sim_core::{Geom, Mesh, RigidInfo, Segment, Shape, Tendon, WorldView};
use wgpu::util::DeviceExt;

use crate::camera::Camera;

const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;
const SHADOW_SIZE: u32 = 2048;
const TO_SUN: Vec3 = Vec3::new(-0.42, -0.36, 0.83);
/// Semilado con el que se dibuja un plano infinito.
const PLANE_EXTENT: f32 = 400.0;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    cap: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    center: [f32; 4],
    rotation: [f32; 9],
    scale: [f32; 4],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Frame {
    camera: [[f32; 4]; 4],
    sun: [[f32; 4]; 4],
    eye: [f32; 4],
    to_sun: [f32; 4],
    background: [f32; 4],
}

/// Sólidos distintos. Las demás formas son deformaciones de estos.
#[derive(Clone, Copy)]
enum Solid {
    Plane,
    Box,
    Sphere,
    Capsule,
    Cylinder,
    /// Una cápsula con pocas caras: un cuerpo puede tener miles de tramos.
    Tendon,
}

const SOLIDS: [Solid; 6] =
    [Solid::Plane, Solid::Box, Solid::Sphere, Solid::Capsule, Solid::Cylinder, Solid::Tendon];

struct Target {
    size: [u32; 2],
    color: wgpu::TextureView,
    resolved: wgpu::TextureView,
    depth: wgpu::TextureView,
}

/// Vértices e índices de varias superficies, ya en la tarjeta gráfica.
struct Shapes {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Rango de índices y primer vértice de cada una.
    ranges: Vec<(Range<u32>, i32)>,
}

/// Cómo se dibuja un grupo de superficies: a la vista y en las sombras.
struct Pipelines {
    scene: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
}

pub struct Renderer {
    state: RenderState,
    /// Las caras de atrás de un sólido nunca se ven.
    closed: Pipelines,
    /// Una malla puede estar abierta, o tener caras al revés: se dibujan las dos.
    open: Pipelines,
    frame: wgpu::Buffer,
    frame_group: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
    shadow_group: wgpu::BindGroup,
    solids: Shapes,
    /// Las mallas de cada modelo a la vista. Se sueltan cuando se cierra su simulación.
    models: Vec<(Weak<[Mesh]>, Shapes)>,
    instances: wgpu::Buffer,
    target: Option<Target>,
    texture: Option<egui::TextureId>,
    /// Qué dibujar con cada sólido y, después, con cada malla del modelo.
    batches: Vec<Vec<Instance>>,
}

impl Renderer {
    pub fn new(state: RenderState) -> Self {
        let device = &state.device;
        let shader = device.create_shader_module(wgpu::include_wgsl!("scene.wgsl"));

        let frame = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cuadro"),
            size: size_of::<Frame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cuadro"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let frame_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cuadro"),
            layout: &frame_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: frame.as_entire_binding() }],
        });

        let shadow_view = texture(
            device,
            "sombras",
            [SHADOW_SIZE; 2],
            DEPTH,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sombras"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sombras"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let shadow_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sombras"),
            layout: &shadow_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
            ],
        });

        let vertex_attributes =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32];
        let instance_attributes = wgpu::vertex_attr_array![
            3 => Float32x4, 4 => Float32x3, 5 => Float32x3, 6 => Float32x3,
            7 => Float32x4, 8 => Float32x4
        ];
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &vertex_attributes,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &instance_attributes,
            }),
        ];
        let pipeline = |label, entry, groups: &[_], samples, color: Option<_>, cull_mode| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: groups,
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                primitive: wgpu::PrimitiveState { cull_mode, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: color.as_ref().map(|targets: &[Option<wgpu::ColorTargetState>; 1]| {
                    wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some("fs_main"),
                        compilation_options: Default::default(),
                        targets,
                    }
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipelines = |cull| Pipelines {
            scene: pipeline(
                "escena",
                "vs_main",
                &[Some(&frame_layout), Some(&shadow_layout)],
                SAMPLES,
                Some([Some(COLOR.into())]),
                cull,
            ),
            shadow: pipeline("sombras", "vs_shadow", &[Some(&frame_layout)], 1, None, cull),
        };
        Self {
            instances: instance_buffer(device, 256),
            closed: pipelines(Some(wgpu::Face::Back)),
            open: pipelines(None),
            frame,
            frame_group,
            shadow_view,
            shadow_group,
            solids: Shapes::new(device, SOLIDS.into_iter().map(build)),
            models: Vec::new(),
            target: None,
            texture: None,
            batches: Vec::new(),
            state,
        }
    }

    /// Dibuja los mundos, cada uno corrido según `offsets`, y devuelve la imagen.
    pub fn draw(
        &mut self,
        size: [u32; 2],
        camera: &Camera,
        background: [f32; 3],
        info: &RigidInfo,
        views: &[WorldView],
        offsets: &[Vec3],
    ) -> egui::TextureId {
        let limit = self.state.device.limits().max_texture_dimension_2d;
        let size = size.map(|s| s.clamp(1, limit));
        let id = self.resize(size);

        let model = self.model(&info.meshes);
        self.batches.iter_mut().for_each(Vec::clear);
        let count = SOLIDS.len() + info.meshes.len();
        self.batches.resize_with(count.max(self.batches.len()), Vec::new);
        for (n, (view, &offset)) in views.iter().zip(offsets).enumerate() {
            for (i, geom) in info.geoms.iter().enumerate() {
                // El suelo es el mismo para todos los mundos: basta con uno.
                if !geom.visible || (n > 0 && geom.shape == Shape::Plane) {
                    continue;
                }
                if let Some((mesh, instance)) =
                    instance(geom, view.positions[i], view.rotations[i], offset)
                {
                    self.batches[mesh].push(instance);
                }
            }
            for segment in &view.tendons {
                let instance = strand(&info.tendons[segment.tendon], segment, offset);
                self.batches[Solid::Tendon as usize].push(instance);
            }
        }
        let all = self.batches.concat();
        let (device, queue) = (&self.state.device, &self.state.queue);
        if self.instances.size() < size_of_val(&all[..]) as u64 {
            self.instances = instance_buffer(device, all.len().next_power_of_two());
        }
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&all));

        let to_sun = TO_SUN.normalize();
        let [r, g, b] = background;
        let frame = Frame {
            camera: camera.matrix(size[0] as f32 / size[1] as f32).to_cols_array_2d(),
            sun: sun_matrix(camera, to_sun).to_cols_array_2d(),
            eye: camera.eye().extend(camera.distance * 4.0 + 20.0).into(),
            to_sun: to_sun.extend(0.0).into(),
            background: [r, g, b, 1.0],
        };
        queue.write_buffer(&self.frame, 0, bytemuck::bytes_of(&frame));

        let target = self.target.as_ref().expect("creado en resize");
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sombras"),
                depth_stencil_attachment: Some(depth_attachment(&self.shadow_view, true)),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.frame_group, &[]);
            self.draw_batches(&mut pass, model, true);
        }
        {
            let clear = wgpu::Color { r: r.into(), g: g.into(), b: b.into(), a: 1.0 };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("escena"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.color,
                    depth_slice: None,
                    resolve_target: Some(&target.resolved),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(depth_attachment(&target.depth, false)),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.frame_group, &[]);
            pass.set_bind_group(1, &self.shadow_group, &[]);
            self.draw_batches(&mut pass, model, false);
        }
        queue.submit([encoder.finish()]);
        id
    }

    /// Las mallas de un modelo, por su lugar en `models`. Se copian una sola vez a la tarjeta.
    fn model(&mut self, meshes: &Arc<[Mesh]>) -> Option<usize> {
        self.models.retain(|(owner, _)| owner.strong_count() > 0);
        if meshes.is_empty() {
            return None;
        }
        let same =
            |(owner, _): &(Weak<[Mesh]>, _)| std::ptr::addr_eq(owner.as_ptr(), Arc::as_ptr(meshes));
        Some(self.models.iter().position(same).unwrap_or_else(|| {
            let shapes = Shapes::new(&self.state.device, meshes.iter().map(vertices));
            self.models.push((Arc::downgrade(meshes), shapes));
            self.models.len() - 1
        }))
    }

    fn draw_batches(&self, pass: &mut wgpu::RenderPass<'_>, model: Option<usize>, shadows: bool) {
        pass.set_vertex_buffer(1, self.instances.slice(..));
        let (solids, meshes) = self.batches.split_at(SOLIDS.len());
        let model = model.map(|i| (&self.models[i].1, &self.open, meshes));
        let mut first = 0;
        for (shapes, pipelines, batches) in
            [Some((&self.solids, &self.closed, solids)), model].into_iter().flatten()
        {
            pass.set_pipeline(if shadows { &pipelines.shadow } else { &pipelines.scene });
            pass.set_vertex_buffer(0, shapes.vertices.slice(..));
            pass.set_index_buffer(shapes.indices.slice(..), wgpu::IndexFormat::Uint32);
            for (n, ((indices, base), batch)) in shapes.ranges.iter().zip(batches).enumerate() {
                let last = first + batch.len() as u32;
                // El suelo recibe sombras pero no las produce.
                let floor = std::ptr::eq(shapes, &self.solids) && n == Solid::Plane as usize;
                if !batch.is_empty() && !indices.is_empty() && !(shadows && floor) {
                    pass.draw_indexed(indices.clone(), *base, first..last);
                }
                first = last;
            }
        }
    }

    fn resize(&mut self, size: [u32; 2]) -> egui::TextureId {
        if let (Some(target), Some(id)) = (&self.target, self.texture)
            && target.size == size
        {
            return id;
        }
        let device = &self.state.device;
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let target = Target {
            size,
            color: texture(device, "color", size, COLOR, SAMPLES, attachment),
            resolved: texture(
                device,
                "imagen",
                size,
                COLOR,
                1,
                attachment | wgpu::TextureUsages::TEXTURE_BINDING,
            ),
            depth: texture(device, "profundidad", size, DEPTH, SAMPLES, attachment),
        };
        let mut renderer = self.state.renderer.write();
        let filter = wgpu::FilterMode::Linear;
        let id = match self.texture {
            Some(id) => {
                renderer.update_egui_texture_from_wgpu_texture(
                    device,
                    &target.resolved,
                    filter,
                    id,
                );
                id
            }
            None => renderer.register_native_texture(device, &target.resolved, filter),
        };
        drop(renderer);
        self.target = Some(target);
        self.texture = Some(id);
        id
    }
}

impl Shapes {
    fn new(device: &wgpu::Device, parts: impl Iterator<Item = (Vec<Vertex>, Vec<u32>)>) -> Self {
        let limit = device.limits().max_buffer_size as usize;
        let (mut vertices, mut indices, mut ranges) = (Vec::new(), Vec::new(), Vec::new());
        for (v, i) in parts {
            let first = indices.len() as u32;
            // Lo que no entra en la tarjeta queda sin dibujar, en lugar de cerrar el panel.
            let fits = (vertices.len() + v.len()) * size_of::<Vertex>() <= limit
                && (indices.len() + i.len()) * size_of::<u32>() <= limit;
            if !fits {
                ranges.push((first..first, 0));
                continue;
            }
            ranges.push((first..first + i.len() as u32, vertices.len() as i32));
            vertices.extend(v);
            indices.extend(i);
        }
        let buffer = |label, contents, usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        Self {
            vertices: buffer(
                "vértices",
                bytemuck::cast_slice(&vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer("índices", bytemuck::cast_slice(&indices), wgpu::BufferUsages::INDEX),
            ranges,
        }
    }
}

fn vertices(mesh: &Mesh) -> (Vec<Vertex>, Vec<u32>) {
    let vertices = mesh.vertices.iter().zip(&mesh.normals);
    let vertices = vertices.map(|(&position, &normal)| Vertex { position, normal, cap: 0.0 });
    (vertices.collect(), mesh.triangles.concat())
}

/// Tramo de un tendón.
fn strand(tendon: &Tendon, segment: &Segment, offset: Vec3) -> Instance {
    let [a, b] = segment.ends.map(Vec3::from);
    let axis = (b - a).normalize_or(Vec3::Z);
    let r = tendon.radius;
    Instance {
        center: ((a + b) * 0.5 + offset).extend(a.distance(b) * 0.5).into(),
        rotation: Mat3::from_quat(Quat::from_rotation_arc(Vec3::Z, axis))
            .transpose()
            .to_cols_array(),
        scale: [r, r, r, 0.0],
        color: tendon.color,
    }
}

/// Con qué se dibuja una forma, por su lugar en `Renderer::batches`, y cómo.
fn instance(
    geom: &Geom,
    position: [f32; 3],
    rotation: [f32; 9],
    offset: Vec3,
) -> Option<(usize, Instance)> {
    let [a, b, c] = geom.size;
    let (solid, scale, half) = match geom.shape {
        Shape::Plane => {
            // En MuJoCo, un plano de tamaño cero es infinito.
            let side = |s: f32| if s > 0.0 { s } else { PLANE_EXTENT };
            (Solid::Plane, [side(a), side(b), 1.0], 0.0)
        }
        Shape::Box => (Solid::Box, [a, b, c], 0.0),
        Shape::Sphere => (Solid::Sphere, [a; 3], 0.0),
        Shape::Ellipsoid => (Solid::Sphere, [a, b, c], 0.0),
        Shape::Capsule => (Solid::Capsule, [a; 3], b),
        Shape::Cylinder => (Solid::Cylinder, [a, a, b], 0.0),
        Shape::Mesh(_) | Shape::Terrain(_) => (Solid::Box, [1.0; 3], 0.0),
        Shape::Other => return None,
    };
    let batch = match geom.shape {
        Shape::Mesh(i) | Shape::Terrain(i) => SOLIDS.len() + i,
        _ => solid as usize,
    };
    let center = Vec3::from(position) + offset;
    let plane = if matches!(solid, Solid::Plane) { 1.0 } else { 0.0 };
    let instance = Instance {
        center: center.extend(half).into(),
        rotation,
        scale: [scale[0], scale[1], scale[2], plane],
        color: geom.color,
    };
    Some((batch, instance))
}

/// Encuadra las sombras alrededor de lo que mira la cámara.
fn sun_matrix(camera: &Camera, to_sun: Vec3) -> Mat4 {
    let radius = (camera.distance * 1.3).clamp(2.0, 60.0);
    // Se mueve en saltos de un texel para que los bordes no tiemblen al seguir a alguien.
    let step = 2.0 * radius / SHADOW_SIZE as f32;
    let view = view::look_to_mat4(Vec3::ZERO, -to_sun, Vec3::Z);
    let c = view.transform_point3(camera.target);
    let c = Vec3::new((c.x / step).round() * step, (c.y / step).round() * step, c.z);
    let (near, far) = (-c.z - 3.0 * radius, -c.z + 3.0 * radius);
    proj::directx::orthographic(c.x - radius, c.x + radius, c.y - radius, c.y + radius, near, far)
        * view
}

fn depth_attachment(
    view: &wgpu::TextureView,
    keep: bool,
) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations {
            load: wgpu::LoadOp::Clear(1.0),
            store: if keep { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard },
        }),
        stencil_ops: None,
    }
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    [width, height]: [u32; 2],
    format: wgpu::TextureFormat,
    samples: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn instance_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instancias"),
        size: (count * size_of::<Instance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Malla de tamaño unitario, con las caras visibles en sentido antihorario.
fn build(solid: Solid) -> (Vec<Vertex>, Vec<u32>) {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    let mut quad = |corners: [Vec3; 4], normals: [Vec3; 4], caps: [f32; 4]| {
        let first = vertices.len() as u32;
        for i in 0..4 {
            let (position, normal) = (corners[i].into(), normals[i].into());
            vertices.push(Vertex { position, normal, cap: caps[i] });
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    };
    match solid {
        Solid::Plane => {
            let corner = |x, y| Vec3::new(x, y, 0.0);
            let corners = [corner(-1., -1.), corner(1., -1.), corner(1., 1.), corner(-1., 1.)];
            quad(corners, [Vec3::Z; 4], [0.0; 4]);
        }
        Solid::Box => {
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                for n in [axis, -axis] {
                    let u = Vec3::new(axis.z, axis.x, axis.y);
                    let v = n.cross(u);
                    quad([n - u - v, n + u - v, n + u + v, n - u + v], [n; 4], [0.0; 4]);
                }
            }
        }
        Solid::Sphere | Solid::Capsule | Solid::Tendon => {
            let (around, rings) = if matches!(solid, Solid::Tendon) { (8, 4) } else { (32, 16) };
            let point = |ring: usize, i: usize| {
                let (polar, turn) =
                    (PI * ring as f32 / rings as f32, TAU * i as f32 / around as f32);
                Vec3::new(polar.sin() * turn.cos(), polar.sin() * turn.sin(), polar.cos())
            };
            let stretch = if matches!(solid, Solid::Sphere) { 0.0 } else { 1.0 };
            let mut band = |top: usize, bottom: usize, cap_top: f32, cap_bottom: f32| {
                for i in 0..around {
                    let p =
                        [point(top, i), point(bottom, i), point(bottom, i + 1), point(top, i + 1)];
                    quad(p, p, [cap_top, cap_bottom, cap_bottom, cap_top]);
                }
            };
            for ring in 0..rings {
                let cap = if ring < rings / 2 { stretch } else { -stretch };
                band(ring, ring + 1, cap, cap);
            }
            if stretch > 0.0 {
                band(rings / 2, rings / 2, 1.0, -1.0);
            }
        }
        Solid::Cylinder => {
            const AROUND: usize = 40;
            for i in 0..AROUND {
                let side = |i: usize| {
                    let turn = TAU * i as f32 / AROUND as f32;
                    Vec3::new(turn.cos(), turn.sin(), 0.0)
                };
                let (a, b, z) = (side(i), side(i + 1), Vec3::Z);
                quad([a + z, a - z, b - z, b + z], [a, a, b, b], [0.0; 4]);
                quad([z, a + z, b + z, z], [z; 4], [0.0; 4]);
                quad([-z, b - z, a - z, -z], [-z; 4], [0.0; 4]);
            }
        }
    }
    (vertices, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Una cara al revés no se dibuja, y a simple vista puede pasar inadvertida.
    #[test]
    fn faces_look_outwards() {
        for solid in SOLIDS {
            let (vertices, indices) = build(solid);
            for t in indices.as_chunks::<3>().0 {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| {
                    let v = vertices[i as usize];
                    Vec3::from(v.position) + Vec3::Z * v.cap
                });
                let face = (b - a).cross(c - a);
                let normal = Vec3::from(vertices[t[0] as usize].normal)
                    + Vec3::from(vertices[t[1] as usize].normal)
                    + Vec3::from(vertices[t[2] as usize].normal);
                assert!(
                    face.length() < 1e-6 || face.dot(normal) > 0.0,
                    "sólido {}",
                    solid as usize
                );
            }
        }
    }

    #[test]
    fn shadows_cover_the_target() {
        let camera = Camera::default();
        let p = sun_matrix(&camera, TO_SUN.normalize()).project_point3(camera.target);
        assert!(p.x.abs() < 0.01 && p.y.abs() < 0.01 && (0.4..0.6).contains(&p.z), "{p}");
    }
}
