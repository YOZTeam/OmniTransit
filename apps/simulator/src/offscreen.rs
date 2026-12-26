//! Renders one frame without a window, for bug reports and checks.

use crate::game::Game;
use omnitransit_render::{Quality, Renderer, hud::Hud};
use std::{error::Error, fs::File, io::BufWriter, path::Path};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;

pub fn screenshot(path: &Path, quality: Quality, game: &Game) -> Result<(), Box<dyn Error>> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    println!("Graphics: {}", adapter.get_info().name);
    let (device, queue) = pollster::block_on(crate::window::device(&adapter))?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let size = wgpu::Extent3d {
        width: WIDTH,
        height: HEIGHT,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("screenshot"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let mut renderer = Renderer::new(&device, &queue, format, quality, &game.scene);
    let view = texture.create_view(&Default::default());
    renderer.render(
        &device,
        &queue,
        &view,
        WIDTH,
        HEIGHT,
        &game.camera(),
        &game.scene,
    );

    Hud::new(&device, format).draw(&device, &queue, &view, (WIDTH, HEIGHT), &game.panels());

    // WIDTH * 4 is a multiple of the 256 byte row alignment.
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(WIDTH * HEIGHT * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(WIDTH * 4),
                rows_per_image: None,
            },
        },
        size,
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely())?;

    let mut png = png::Encoder::new(BufWriter::new(File::create(path)?), WIDTH, HEIGHT);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    png.write_header()?
        .write_image_data(&buffer.slice(..).get_mapped_range()?)?;
    println!("Saved {}", path.display());
    Ok(())
}
