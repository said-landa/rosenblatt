use std::sync::Arc;

use wgpu::util::DeviceExt;
use winit::{dpi::PhysicalSize, window::Window};

use crate::hud::{HudFrame, HudRenderer};

type Point = [f32; 3];
type Vertex = [f32; 9];

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
const SKY: [f32; 4] = [0.39, 0.60, 0.74, 1.0];

pub(crate) struct Scene {
    pub eye: Point,
    pub yaw: f32,
    pub pitch: f32,
    pub stone: Option<Point>,
    pub stick: Option<Point>,
    pub workbench: Point,
    pub assembled: bool,
}

pub(crate) struct Renderer {
    instance: wgpu::Instance,
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    size: PhysicalSize<u32>,
    depth: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    camera: wgpu::Buffer,
    camera_group: wgpu::BindGroup,
    terrain: GpuMesh,
    props: Option<(Props, GpuMesh)>,
    hud: HudRenderer,
}

impl Renderer {
    pub(crate) fn new(window: Arc<Window>) -> Result<Self, String> {
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window.clone())
            .map_err(|error| format!("Could not create the rendering surface: {error}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|error| format!("Could not select a GPU for the rendering surface: {error}"))?;
        // The Metal simulator exposes 15 inter-stage variables, within the downlevel limits.
        let adapter_limits = adapter.limits();
        let device_descriptor = wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::downlevel_defaults()
                .using_resolution(adapter_limits.clone())
                .using_alignment(adapter_limits),
            ..Default::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&device_descriptor))
            .map_err(|error| format!("Could not open the GPU device: {error}"))?;

        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or_else(|| "The GPU does not support the rendering surface".to_string())?;
        if let Some(format) = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(wgpu::TextureFormat::is_srgb)
        {
            config.format = format;
        }
        if size.width != 0 && size.height != 0 {
            surface.configure(&device, &config);
        }

        let pipeline = scene_pipeline(&device, config.format);
        let camera = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Camera uniforms"),
            size: std::mem::size_of::<[[f32; 4]; 6]>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Camera uniforms"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        let terrain = GpuMesh::new(&device, "Clearing", terrain_mesh());
        let hud = HudRenderer::new(&device, config.format);
        let depth = depth_view(&device, &config);

        Ok(Self {
            instance,
            window,
            surface,
            config,
            device,
            queue,
            size,
            depth,
            pipeline,
            camera,
            camera_group,
            terrain,
            props: None,
            hud,
        })
    }

    pub(crate) fn resize(&mut self, size: PhysicalSize<u32>) {
        if self.size == size {
            return;
        }
        self.size = size;
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.device, &self.config);
        self.depth = depth_view(&self.device, &self.config);
    }

    pub(crate) fn render(&mut self, scene: &Scene, hud: &HudFrame<'_>) -> Result<bool, String> {
        if self.size.width == 0 || self.size.height == 0 {
            return Ok(false);
        }

        use wgpu::CurrentSurfaceTexture::*;
        let frame = match self.surface.get_current_texture() {
            Success(frame) | Suboptimal(frame) => frame,
            Timeout | Occluded => return Ok(false),
            Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(false);
            }
            Lost => {
                self.surface = self
                    .instance
                    .create_surface(self.window.clone())
                    .map_err(|error| format!("Could not restore the rendering surface: {error}"))?;
                self.surface.configure(&self.device, &self.config);
                return Ok(false);
            }
            Validation => return Err("Could not acquire the rendering surface".to_string()),
        };

        let props = Props {
            stone: scene.stone,
            stick: scene.stick,
            workbench: scene.workbench,
            assembled: scene.assembled,
        };
        let props_mesh = match &mut self.props {
            Some((existing, mesh)) if *existing == props => mesh,
            entry => {
                let (_, mesh) = entry.insert((
                    props,
                    GpuMesh::new(&self.device, "Clearing objects", props.mesh()),
                ));
                mesh
            }
        };
        let aspect_ratio = self.size.width as f32 / self.size.height as f32;
        self.queue.write_buffer(
            &self.camera,
            0,
            bytemuck::cast_slice(&camera_uniforms(scene, aspect_ratio)),
        );
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Rosenblatt frame"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Clearing"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: SKY[0] as f64,
                            g: SKY[1] as f64,
                            b: SKY[2] as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.camera_group, &[]);
            self.terrain.draw(&mut pass);
            props_mesh.draw(&mut pass);
        }
        self.hud
            .draw(&self.queue, &mut encoder, &view, self.size, hud);
        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.queue.present(frame);
        Ok(true)
    }
}

fn depth_view(device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("Scene depth"),
            size: wgpu::Extent3d {
                width: config.width,
                height: config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn scene_pipeline(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::include_wgsl!("scene.wgsl"));
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Lit scene"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3],
            })],
        },
        primitive: wgpu::PrimitiveState {
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState::from(format))],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn camera_uniforms(scene: &Scene, aspect_ratio: f32) -> [[f32; 4]; 6] {
    let (yaw_sine, yaw_cosine) = scene.yaw.sin_cos();
    let (pitch_sine, pitch_cosine) = scene.pitch.sin_cos();
    let forward = [
        yaw_sine * pitch_cosine,
        pitch_sine,
        -yaw_cosine * pitch_cosine,
    ];
    let right = [yaw_cosine, 0.0, yaw_sine];
    let up = cross(right, forward);
    let vertical_scale = 1.0 / (58.0_f32.to_radians() * 0.5).tan();
    let horizontal_scale = vertical_scale / aspect_ratio;
    let near = 0.08;
    let far = 66.0;
    let depth_scale = far / (far - near);
    let depth_offset = -dot(forward, scene.eye);

    // WGSL expects a column-major matrix with clip depth in [0, w].
    let mut uniforms = [[0.0; 4]; 6];
    for i in 0..3 {
        uniforms[i] = [
            right[i] * horizontal_scale,
            up[i] * vertical_scale,
            forward[i] * depth_scale,
            forward[i],
        ];
    }
    uniforms[3] = [
        -dot(right, scene.eye) * horizontal_scale,
        -dot(up, scene.eye) * vertical_scale,
        (depth_offset - near) * depth_scale,
        depth_offset,
    ];
    uniforms[4] = [scene.eye[0], scene.eye[1], scene.eye[2], 0.0];
    uniforms[5] = SKY;
    uniforms
}

struct GpuMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
}

impl GpuMesh {
    fn new(device: &wgpu::Device, label: &str, mesh: Mesh) -> Self {
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::cast_slice(&mesh.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let index_count =
            u32::try_from(mesh.indices.len()).expect("Scene mesh uses 32-bit indices");
        Self {
            vertices,
            indices,
            index_count,
        }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.index_count, 0, 0..1);
    }
}

#[derive(Default)]
struct Mesh {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}

impl Mesh {
    fn face<const N: usize>(&mut self, points: [Point; N], color: Point) {
        let normal = cross(offset(points[1], points[0]), offset(points[2], points[0]));
        let normal = scale(normal, dot(normal, normal).sqrt().recip());
        let start = u32::try_from(self.vertices.len()).expect("Scene mesh uses 32-bit indices");
        self.vertices.extend(points.map(|p| {
            [
                p[0], p[1], p[2], normal[0], normal[1], normal[2], color[0], color[1], color[2],
            ]
        }));
        for i in 1..(N as u32 - 1) {
            self.indices.extend([start, start + i, start + i + 1]);
        }
    }

    fn cuboid(&mut self, center: Point, size: Point, yaw: f32, color: Point) {
        let [x, y, z] = scale(size, 0.5);
        let (sine, cosine) = yaw.sin_cos();
        let corners = [
            [-x, -y, -z],
            [x, -y, -z],
            [x, -y, z],
            [-x, -y, z],
            [-x, y, -z],
            [x, y, -z],
            [x, y, z],
            [-x, y, z],
        ]
        .map(|[x, y, z]| translate(center, [x * cosine - z * sine, y, x * sine + z * cosine]));
        for face in [
            [0, 1, 2, 3],
            [7, 6, 5, 4],
            [0, 4, 5, 1],
            [1, 5, 6, 2],
            [2, 6, 7, 3],
            [3, 7, 4, 0],
        ] {
            self.face(face.map(|i| corners[i]), color);
        }
    }

    fn ring(&mut self, center: Point, radius: f32, thickness: f32, color: Point) {
        for segment in 0..18 {
            let a = segment as f32 * std::f32::consts::TAU / 18.0;
            let b = (segment + 1) as f32 * std::f32::consts::TAU / 18.0;
            let inner = radius - thickness;
            self.face(
                [
                    translate(center, radial(a, inner, 0.0)),
                    translate(center, radial(b, inner, 0.0)),
                    translate(center, radial(b, radius, 0.0)),
                    translate(center, radial(a, radius, 0.0)),
                ],
                color,
            );
        }
    }

    fn rock(&mut self, base: Point, size: Point, color: Point) {
        let slopes = [0.76, 0.96, 0.82, 1.0, 0.86, 0.94];
        let bottom = std::array::from_fn::<_, 6, _>(|side| {
            let angle = side as f32 * std::f32::consts::TAU / 6.0;
            translate(
                base,
                [
                    angle.cos() * size[0] * slopes[side],
                    0.0,
                    angle.sin() * size[2] * slopes[side],
                ],
            )
        });
        let shoulder = bottom.map(|point| {
            translate(
                base,
                translate(scale(offset(point, base), 0.83), [0.0, size[1] * 0.44, 0.0]),
            )
        });
        let crown = translate(base, [-size[0] * 0.16, size[1], size[2] * 0.17]);
        for side in 0..6 {
            let next = (side + 1) % 6;
            self.face(
                [bottom[side], shoulder[side], shoulder[next], bottom[next]],
                color,
            );
            self.face(
                [shoulder[side], crown, shoulder[next]],
                scale(color, 0.90 + 0.19 * slopes[side]),
            );
        }
    }

    fn pine(&mut self, base: Point, height: f32, color: Point) {
        self.cuboid(
            translate(base, [0.0, height * 0.31, 0.0]),
            [height * 0.075, height * 0.62, height * 0.075],
            0.13,
            [0.20, 0.11, 0.048],
        );
        for (low, high, width) in [(0.28, 0.83, 0.28), (0.53, 1.0, 0.21)] {
            let tip = translate(base, [0.0, height * high, 0.0]);
            let underside = translate(base, [0.0, height * low, 0.0]);
            for side in 0..7 {
                let a = side as f32 * std::f32::consts::TAU / 7.0;
                let b = (side + 1) as f32 * std::f32::consts::TAU / 7.0;
                let a = translate(base, radial(a, height * width, height * low));
                let b = translate(base, radial(b, height * width, height * low));
                self.face([a, tip, b], scale(color, 0.90 + (side % 3) as f32 * 0.09));
                self.face([a, b, underside], scale(color, 0.72));
            }
        }
    }
}

fn terrain_mesh() -> Mesh {
    let mut mesh = Mesh::default();
    for z in -17_i32..17 {
        for x in -17_i32..17 {
            let variation = (x * 19 + z * 37 + x * z * 11).rem_euclid(13) as f32 / 13.0;
            let [x, z] = [x as f32 * 2.0, z as f32 * 2.0];
            let color = scale([0.19, 0.28, 0.095], 0.91 + variation * 0.19);
            mesh.face(
                [[x, 0.0, z], [x, 0.0, z + 2.0], [x + 2.0, 0.0, z + 2.0]],
                color,
            );
            mesh.face(
                [[x, 0.0, z], [x + 2.0, 0.0, z + 2.0], [x + 2.0, 0.0, z]],
                scale(color, 0.97),
            );
        }
    }

    let path = [
        (-3.5, 1.4, 0.12),
        (-1.1, 1.0, 0.18),
        (1.6, 0.69, -0.08),
        (4.0, 0.80, 0.04),
        (6.8, 1.15, -0.12),
    ];
    for (segment, pair) in path.windows(2).enumerate() {
        let [(near, left, center), (far, right, far_center)] = [pair[0], pair[1]];
        mesh.face(
            [
                [center - left, 0.01, near],
                [far_center - right, 0.01, far],
                [far_center + right, 0.01, far],
                [center + left, 0.01, near],
            ],
            scale([0.30, 0.22, 0.107], 1.0 - (segment % 2) as f32 * 0.041),
        );
    }

    // Leave the walkable clearing open and place the trees around its perimeter.
    for (x, z, height) in [
        (-10.2, 3.2, 4.2),
        (-11.1, -1.9, 4.9),
        (-10.4, -6.1, 3.9),
        (-3.5, -10.2, 4.4),
        (0.1, -11.1, 5.4),
        (2.6, -10.0, 3.6),
        (5.2, -10.5, 4.7),
        (11.2, -2.1, 4.1),
        (10.5, 2.7, 5.3),
        (10.7, -7.5, 5.3),
        (-12.1, -5.8, 4.6),
        (-9.3, -11.5, 4.0),
        (-14.0, -13.3, 6.0),
        (-7.6, -15.0, 5.8),
        (-3.2, -16.7, 5.6),
        (4.0, -13.1, 6.2),
        (7.4, -14.9, 5.4),
        (11.6, -16.8, 6.4),
        (11.1, 6.8, 5.3),
        (-10.6, 6.5, 4.9),
    ] {
        mesh.pine([x, 0.0, z], height, [0.083, 0.24, 0.129]);
    }

    for (x, z, width, height) in [
        (-10.5, 0.4, 1.1, 0.48),
        (10.4, -4.8, 1.1, 0.65),
        (-2.4, -10.2, 1.5, 0.7),
        (3.8, -10.9, 2.0, 0.84),
        (-9.5, -15.8, 4.5, 2.8),
        (1.1, -19.5, 5.6, 3.3),
        (8.8, -17.4, 4.1, 2.4),
    ] {
        mesh.rock(
            [x, 0.0, z],
            [width, height, 0.73 * width],
            [0.21, 0.27, 0.24],
        );
    }
    mesh
}

#[derive(Clone, Copy, PartialEq)]
struct Props {
    stone: Option<Point>,
    stick: Option<Point>,
    workbench: Point,
    assembled: bool,
}

impl Props {
    fn mesh(&self) -> Mesh {
        let mut mesh = Mesh::default();
        if let Some(stone) = self.stone {
            mesh.ring(
                translate(stone, [0.0, 0.025, 0.0]),
                0.63,
                0.06,
                [0.27, 0.73, 0.75],
            );
            mesh.rock(stone, [0.36, 0.41, 0.29], [0.27, 0.40, 0.48]);
        }
        if let Some(stick) = self.stick {
            mesh.ring(
                translate(stick, [0.0, 0.025, 0.0]),
                0.67,
                0.06,
                [0.81, 0.53, 0.20],
            );
            mesh.cuboid(
                translate(stick, [0.0, 0.115, 0.0]),
                [0.95, 0.20, 0.22],
                0.51,
                [0.46, 0.21, 0.070],
            );
            mesh.cuboid(
                translate(stick, [0.12, 0.12, -0.10]),
                [0.17, 0.17, 0.50],
                0.53,
                [0.38, 0.18, 0.054],
            );
        }

        let bench = self.workbench;
        mesh.ring(
            translate(bench, [0.0, 0.024, 0.0]),
            1.22,
            0.055,
            [0.69, 0.51, 0.25],
        );
        for [x, z] in [[-0.66, -0.33], [-0.66, 0.33], [0.66, -0.33], [0.66, 0.33]] {
            mesh.cuboid(
                translate(bench, [x, 0.39, z]),
                [0.15, 0.78, 0.15],
                0.0,
                [0.21, 0.106, 0.040],
            );
        }
        for i in -1..=1 {
            mesh.cuboid(
                translate(bench, [0.0, 0.83, i as f32 * 0.34]),
                [1.65, 0.16, 0.324],
                0.0,
                [0.42, 0.21, 0.075],
            );
        }
        mesh.cuboid(
            translate(bench, [0.0, 0.928, 0.0]),
            [1.08, 0.032, 0.68],
            0.0,
            [0.22, 0.29, 0.23],
        );

        if self.assembled {
            axe_mesh(&mut mesh, translate(bench, [0.0, 0.95, 0.0]));
        }
        mesh
    }
}

fn axe_mesh(mesh: &mut Mesh, base: Point) {
    mesh.cuboid(
        translate(base, [-0.065, 0.065, 0.015]),
        [0.81, 0.13, 0.12],
        0.16,
        [0.63, 0.28, 0.085],
    );

    let head = translate(base, [0.30, 0.012, 0.07]);
    let outline = [
        [-0.09, -0.18],
        [-0.21, 0.14],
        [-0.13, 0.23],
        [0.13, 0.24],
        [0.21, 0.16],
        [0.085, -0.18],
    ];
    let bottom = outline.map(|[x, z]| translate(head, [x, 0.0, z]));
    let top = outline.map(|[x, z]| translate(head, [x, 0.19 - z * 0.48, z]));
    let ridge = translate(head, [-0.02, 0.23, -0.02]);
    for corner in 0..outline.len() {
        let next = (corner + 1) % outline.len();
        let front = (1..=3).contains(&corner);
        let color = if front {
            [0.37, 0.52, 0.55]
        } else {
            [0.24, 0.36, 0.40]
        };
        mesh.face([ridge, top[corner], top[next]], color);
        mesh.face(
            [bottom[corner], bottom[next], top[next], top[corner]],
            scale(color, 0.72),
        );
    }
    for x in [0.22, 0.27] {
        mesh.cuboid(
            translate(base, [x, 0.153, 0.021]),
            [0.033, 0.25, 0.205],
            0.14,
            [0.69, 0.52, 0.28],
        );
    }
}

fn radial(angle: f32, radius: f32, height: f32) -> Point {
    [angle.cos() * radius, height, angle.sin() * radius]
}

fn offset(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn translate(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(point: Point, factor: f32) -> Point {
    [point[0] * factor, point[1] * factor, point[2] * factor]
}

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
