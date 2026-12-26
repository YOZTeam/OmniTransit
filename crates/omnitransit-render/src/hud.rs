//! Text panels drawn over the picture, with a built-in 5x7 capital font.

/// Where a panel sits on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    Centre,
}

pub struct Panel {
    pub corner: Corner,
    pub lines: Vec<String>,
}

/// Seven rows per character, five bits per row, the left pixel highest.
fn glyph(character: char) -> [u8; 7] {
    match character {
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
        'W' => [17, 17, 17, 21, 21, 27, 17],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        ':' => [0, 4, 4, 0, 4, 4, 0],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        ',' => [0, 0, 0, 0, 12, 4, 8],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '+' => [0, 4, 4, 31, 4, 4, 0],
        '=' => [0, 0, 31, 0, 31, 0, 0],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        '(' => [2, 4, 8, 8, 8, 4, 2],
        ')' => [8, 4, 2, 2, 2, 4, 8],
        '\'' => [4, 4, 8, 0, 0, 0, 0],
        '?' => [14, 17, 1, 2, 4, 0, 4],
        '<' => [2, 4, 8, 16, 8, 4, 2],
        '>' => [8, 4, 2, 1, 2, 4, 8],
        _ => [0; 7],
    }
}

/// Capitals without accents, which is all the font has.
fn plain(character: char) -> char {
    match character {
        'à' | 'â' | 'á' | 'À' | 'Â' => 'A',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' => 'E',
        'î' | 'ï' | 'Î' => 'I',
        'ô' | 'Ô' => 'O',
        'ù' | 'û' | 'ü' => 'U',
        'ç' | 'Ç' => 'C',
        other => other.to_ascii_uppercase(),
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Point {
    position: [f32; 2],
    color: [f32; 4],
}

fn rectangle(
    out: &mut Vec<Point>,
    screen: (f32, f32),
    at: (f32, f32),
    size: (f32, f32),
    color: [f32; 4],
) {
    let corner = |x: f32, y: f32| Point {
        position: [x / screen.0 * 2.0 - 1.0, 1.0 - y / screen.1 * 2.0],
        color,
    };
    let (x0, y0, x1, y1) = (at.0, at.1, at.0 + size.0, at.1 + size.1);
    out.extend([
        corner(x0, y0),
        corner(x1, y0),
        corner(x1, y1),
        corner(x0, y0),
        corner(x1, y1),
        corner(x0, y1),
    ]);
}

/// Triangles for the panels on a screen of the given size in pixels.
fn layout(panels: &[Panel], width: u32, height: u32) -> Vec<Point> {
    let screen = (width as f32, height as f32);
    // One font pixel, growing with the window.
    let dot = (height / 360).max(2) as f32;
    let mut out = Vec::new();
    for panel in panels.iter().filter(|p| !p.lines.is_empty()) {
        let longest = panel
            .lines
            .iter()
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(0);
        let size = (
            (longest * 6) as f32 * dot + 7.0 * dot,
            (panel.lines.len() * 10) as f32 * dot + 5.0 * dot,
        );
        let at = match panel.corner {
            Corner::TopLeft => (4.0 * dot, 4.0 * dot),
            Corner::TopRight => (screen.0 - size.0 - 4.0 * dot, 4.0 * dot),
            // Above the middle, clear of the dashboard.
            Corner::Centre => ((screen.0 - size.0) / 2.0, screen.1 * 0.22),
        };
        rectangle(&mut out, screen, at, size, [0.004, 0.006, 0.01, 0.78]);
        for (row, line) in panel.lines.iter().enumerate() {
            for (column, character) in line.chars().enumerate() {
                for (y, bits) in glyph(plain(character)).iter().enumerate() {
                    for x in 0..5 {
                        if bits & (16 >> x) != 0 {
                            let pixel = (
                                at.0 + (4 + column * 6 + x) as f32 * dot,
                                at.1 + (4 + row * 10 + y) as f32 * dot,
                            );
                            rectangle(&mut out, screen, pixel, (dot, dot), [0.85, 0.85, 0.8, 1.0]);
                        }
                    }
                }
            }
        }
    }
    out
}

const SHADER: &str = "
struct Out { @builtin(position) clip: vec4f, @location(0) color: vec4f };
@vertex fn vs(@location(0) position: vec2f, @location(1) color: vec4f) -> Out {
    return Out(vec4f(position, 0.0, 1.0), color);
}
@fragment fn fs(in: Out) -> @location(0) vec4f { return in.color; }
";

pub struct Hud {
    pipeline: wgpu::RenderPipeline,
}

impl Hud {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hud"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hud"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Point>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { pipeline }
    }

    /// Draws the panels over what is already in `view`.
    pub fn draw(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        (width, height): (u32, u32),
        panels: &[Panel],
    ) {
        let points = layout(panels, width, height);
        if points.is_empty() {
            return;
        }
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hud"),
            size: size_of_val(points.as_slice()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&points));
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hud"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..points.len() as u32, 0..1);
        }
        queue.submit([encoder.finish()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_becomes_triangles_inside_the_screen() {
        let panel = Panel {
            corner: Corner::TopRight,
            lines: vec!["Hôpital 5 DH".into()],
        };
        let points = layout(&[panel], 1280, 720);
        assert!(points.len() > 6);
        assert!(
            points
                .iter()
                .all(|p| p.position.iter().all(|v| v.abs() <= 1.0))
        );
        assert_ne!(glyph(plain('é')), [0; 7]);
    }
}
