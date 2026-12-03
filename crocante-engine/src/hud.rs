use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::mem::size_of;

use winit::dpi::PhysicalSize;

type Color = [f32; 4];
type Vertex = [f32; 6];

const PANEL: Color = [0.012, 0.022, 0.018, 0.92];
const INK: Color = [0.022, 0.031, 0.021, 1.0];
const LIGHT: Color = [0.92, 0.91, 0.80, 1.0];
const MUTED: Color = [0.49, 0.58, 0.50, 1.0];
const GOLD: Color = [0.92, 0.60, 0.22, 1.0];
pub(crate) const JOYSTICK_RADIUS: f32 = 0.125;
const ACTION: Rect = Rect {
    left: 0.69,
    top: 0.75,
    right: 0.90,
    bottom: 0.90,
};

pub struct HudFrame<'a> {
    pub goal: &'a str,
    pub inventory: &'a str,
    pub action: Option<&'a str>,
    pub joystick: Option<([f32; 2], [f32; 2])>,
}

pub fn action_hit([x, y]: [f32; 2]) -> bool {
    (ACTION.left..=ACTION.right).contains(&x) && (ACTION.top..=ACTION.bottom).contains(&y)
}

pub struct HudRenderer {
    device: wgpu::Device,
    pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    vertices: Vec<Vertex>,
}

impl HudRenderer {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("hud.wgsl"));
        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4],
        };
        let target = wgpu::ColorTargetState {
            format,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Gameplay HUD"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(vertex_layout)],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(target)],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            device: device.clone(),
            pipeline,
            vertex_buffer: create_vertex_buffer(device, 256 * 1024),
            vertices: Vec::with_capacity(8192),
        }
    }

    pub fn draw(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        size: PhysicalSize<u32>,
        frame: &HudFrame<'_>,
    ) {
        self.vertices.clear();
        Canvas {
            size: [size.width as f32, size.height as f32],
            vertices: &mut self.vertices,
        }
        .draw_frame(frame);

        let bytes: &[u8] = bytemuck::cast_slice(&self.vertices);
        if bytes.len() as u64 > self.vertex_buffer.size() {
            self.vertex_buffer =
                create_vertex_buffer(&self.device, bytes.len().next_power_of_two());
        }
        queue.write_buffer(&self.vertex_buffer, 0, bytes);

        let attachment = wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Draw gameplay HUD"),
            color_attachments: &[Some(attachment)],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        pass.draw(0..self.vertices.len() as u32, 0..1);
    }
}

fn create_vertex_buffer(device: &wgpu::Device, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("HUD vertices"),
        size: size as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[derive(Clone, Copy)]
struct Rect {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Rect {
    fn from_size(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        }
    }

    fn scaled(self, [width, height]: [f32; 2]) -> Self {
        Self {
            left: self.left * width,
            top: self.top * height,
            right: self.right * width,
            bottom: self.bottom * height,
        }
    }

    fn center(self) -> [f32; 2] {
        [
            (self.left + self.right) * 0.5,
            (self.top + self.bottom) * 0.5,
        ]
    }
}

struct Canvas<'a> {
    size: [f32; 2],
    vertices: &'a mut Vec<Vertex>,
}

impl Canvas<'_> {
    fn draw_frame(&mut self, frame: &HudFrame<'_>) {
        let [width, height] = self.size;
        let safe_left = width * 0.10;
        let pad = height * 0.02;
        let gap = height * 0.016;
        let max_text_width = width * 0.80 - pad * 2.0;
        let goal_pixel = text_scale(frame.goal, height * 0.0072, max_text_width);
        let inventory_pixel = text_scale(frame.inventory, height * 0.0057, max_text_width);
        let card_width = text_width(frame.goal, goal_pixel)
            .max(text_width(frame.inventory, inventory_pixel))
            + pad * 2.0;
        let card_height = (goal_pixel + inventory_pixel) * 7.0 + gap + pad * 2.0;
        let card = Rect::from_size(safe_left, height * 0.085, card_width, card_height);
        self.rounded_panel(card, pad * 0.8, PANEL);
        let text_x = card.left + pad;
        let text_y = card.top + pad;
        self.text([text_x, text_y], frame.goal, goal_pixel, LIGHT);
        self.text(
            [text_x, text_y + goal_pixel * 7.0 + gap],
            frame.inventory,
            inventory_pixel,
            MUTED,
        );

        let button = ACTION.scaled(self.size);
        let (button_color, text_color) = if frame.action.is_some() {
            (GOLD, INK)
        } else {
            (PANEL, MUTED)
        };
        self.rounded_panel(button, height * 0.028, button_color);
        let action_text = frame.action.unwrap_or("ACTION");
        let pixel = text_scale(
            action_text,
            height * 0.0052,
            button.right - button.left - pad,
        );
        let center = button.center();
        self.text(
            [
                center[0] - text_width(action_text, pixel) * 0.5,
                center[1] - pixel * 3.5,
            ],
            action_text,
            pixel,
            text_color,
        );

        let hint_pixel = (height * 0.0055).round().max(1.0);
        let hint_pad = height * 0.013;
        let hint_width = text_width("DRAG TO LOOK", hint_pixel) + hint_pad * 2.0;
        self.hint(
            [button.right - hint_width, height * 0.668],
            "DRAG TO LOOK",
            hint_pixel,
            hint_pad,
        );
        if let Some((base, thumb)) = frame.joystick {
            self.joystick(base, thumb);
        } else {
            self.hint(
                [safe_left, height * 0.84],
                "DRAG TO MOVE",
                hint_pixel,
                hint_pad,
            );
        }
    }

    fn hint(&mut self, [x, y]: [f32; 2], text: &str, pixel: f32, pad: f32) {
        let width = text_width(text, pixel) + pad * 2.0;
        let height = pixel * 7.0 + pad * 2.0;
        self.rounded_panel(Rect::from_size(x, y, width, height), pad * 0.8, PANEL);
        self.text([x + pad, y + pad], text, pixel, LIGHT);
    }

    fn joystick(&mut self, base: [f32; 2], thumb: [f32; 2]) {
        let [width, height] = self.size;
        let base = [base[0] * width, base[1] * height];
        let thumb = [thumb[0] * width, thumb[1] * height];
        let radius = height * JOYSTICK_RADIUS;
        self.circle(base, radius, [0.018, 0.032, 0.023, 0.38]);
        self.ring(base, radius, height * 0.005, [0.65, 0.77, 0.65, 0.68]);
        self.circle(thumb, height * 0.032, [0.81, 0.84, 0.70, 0.84]);
    }

    fn text(&mut self, [x, y]: [f32; 2], text: &str, pixel: f32, color: Color) {
        for (index, letter) in text.chars().enumerate() {
            let left = x + index as f32 * 6.0 * pixel;
            for (row, mask) in glyph(letter).into_iter().enumerate() {
                for column in 0..5 {
                    if mask & (1 << (4 - column)) != 0 {
                        self.quad(
                            Rect::from_size(
                                left + column as f32 * pixel,
                                y + row as f32 * pixel,
                                pixel,
                                pixel,
                            ),
                            color,
                        );
                    }
                }
            }
        }
    }

    fn rounded_panel(&mut self, rect: Rect, radius: f32, color: Color) {
        let radius = radius
            .min((rect.right - rect.left) * 0.5)
            .min((rect.bottom - rect.top) * 0.5);
        let center = rect.center();
        let corners = [
            ([rect.left + radius, rect.top + radius], PI),
            ([rect.right - radius, rect.top + radius], PI + FRAC_PI_2),
            ([rect.right - radius, rect.bottom - radius], 0.0),
            ([rect.left + radius, rect.bottom - radius], FRAC_PI_2),
        ];
        let mut previous = [rect.left, rect.bottom - radius];
        for (corner, angle) in corners {
            for step in 0..=4 {
                let point = point_on_circle(corner, radius, angle + FRAC_PI_2 * step as f32 / 4.0);
                self.triangle([center, previous, point], color);
                previous = point;
            }
        }
    }

    fn circle(&mut self, center: [f32; 2], radius: f32, color: Color) {
        let mut previous = [center[0] + radius, center[1]];
        for step in 1..=24 {
            let point = point_on_circle(center, radius, TAU * step as f32 / 24.0);
            self.triangle([center, previous, point], color);
            previous = point;
        }
    }

    fn ring(&mut self, center: [f32; 2], radius: f32, thickness: f32, color: Color) {
        let inner = radius - thickness;
        let mut outer_previous = [center[0] + radius, center[1]];
        let mut inner_previous = [center[0] + inner, center[1]];
        for step in 1..=24 {
            let angle = TAU * step as f32 / 24.0;
            let outer_point = point_on_circle(center, radius, angle);
            let inner_point = point_on_circle(center, inner, angle);
            self.triangle([outer_previous, inner_previous, outer_point], color);
            self.triangle([outer_point, inner_previous, inner_point], color);
            outer_previous = outer_point;
            inner_previous = inner_point;
        }
    }

    fn quad(&mut self, rect: Rect, color: Color) {
        let top_left = [rect.left, rect.top];
        let top_right = [rect.right, rect.top];
        let bottom_left = [rect.left, rect.bottom];
        let bottom_right = [rect.right, rect.bottom];
        self.triangle([top_left, bottom_left, bottom_right], color);
        self.triangle([top_left, bottom_right, top_right], color);
    }

    fn triangle(&mut self, points: [[f32; 2]; 3], [r, g, b, a]: Color) {
        let [width, height] = self.size;
        self.vertices.extend(
            points.map(|[x, y]| [x * 2.0 / width - 1.0, 1.0 - y * 2.0 / height, r, g, b, a]),
        );
    }
}

fn point_on_circle([x, y]: [f32; 2], radius: f32, angle: f32) -> [f32; 2] {
    let (sin, cos) = angle.sin_cos();
    [x + radius * cos, y + radius * sin]
}

fn text_width(text: &str, pixel: f32) -> f32 {
    (text.chars().count() * 6).saturating_sub(1) as f32 * pixel
}

fn text_scale(text: &str, preferred: f32, max_width: f32) -> f32 {
    preferred
        .round()
        .max(1.0)
        .min(max_width.max(1.0) / text_width(text, 1.0).max(1.0))
}

// Each glyph is a five-bit bitmap for each of its seven rows.
fn glyph(letter: char) -> [u8; 7] {
    match letter.to_ascii_uppercase() {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 14],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 17, 17, 17, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        ':' => [0, 0, 4, 0, 4, 0, 0],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        '-' => [0, 0, 0, 14, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 0, 4],
        '!' => [4, 4, 4, 4, 4, 0, 4],
        ' ' => [0; 7],
        _ => [14, 17, 1, 2, 4, 0, 4],
    }
}
