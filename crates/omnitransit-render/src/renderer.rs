//! Forward renderer: shadow pass, then sky, opaque and blended meshes.

use crate::atmosphere;
use crate::scene::{Material, Scene, Texture, Vertex};
use crate::upscale::Upscale;
use glam::camera::rh::{proj::directx, view::look_to_mat4};
use glam::{DVec3, Mat3, Mat4, Vec3, Vec4};
use omnitransit_core::camera::FlyCamera;

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Half width in metres of the area around the camera that casts shadows.
const SHADOW_RANGE: f32 = 70.0;

/// Settings that trade looks for speed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// For integrated graphics: no MSAA, small hard shadows.
    Low,
    High,
}

impl Quality {
    fn samples(self) -> u32 {
        match self {
            Self::Low => 1,
            Self::High => 4,
        }
    }
    /// The most lines the 3D picture gets unless a scale is chosen. High
    /// resolution screens are costly, above all on integrated graphics.
    fn max_height(self) -> u32 {
        match self {
            Self::Low => 720,
            Self::High => 900,
        }
    }
    fn anisotropy(self) -> u16 {
        match self {
            Self::Low => 1,
            Self::High => 4,
        }
    }
    fn shadow_size(self) -> u32 {
        match self {
            Self::Low => 1024,
            Self::High => 2048,
        }
    }
}

/// Vertical field of view in radians.
pub const FOV_Y: f32 = 65.0 * std::f32::consts::PI / 180.0;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameData {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    light_view_proj: [[f32; 4]; 4],
    /// Towards the light; w is how much it is night.
    light_dir: [f32; 4],
    /// w is the exposure.
    light_color: [f32; 4],
    /// Towards the sun; w is how golden the light is.
    sun_dir: [f32; 4],
    ambient_up: [f32; 4],
    ambient_down: [f32; 4],
    /// Width and height of the picture.
    screen: [f32; 4],
    shadow: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct InstanceData {
    model: [[f32; 4]; 4],
    normal: [[f32; 4]; 3],
}

struct GpuMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
    material: usize,
    /// Sphere around the vertices, for skipping what cannot be seen.
    centre: Vec3,
    radius: f32,
}

struct GpuMaterial {
    bind: wgpu::BindGroup,
    blend: bool,
}

struct Targets {
    window: (u32, u32),
    /// Size of the 3D picture.
    size: (u32, u32),
    depth: wgpu::TextureView,
    /// With MSAA.
    samples: Option<wgpu::TextureView>,
    /// When the picture is smaller than the window.
    smaller: Option<(wgpu::TextureView, wgpu::BindGroup)>,
}

pub struct Renderer {
    quality: Quality,
    format: wgpu::TextureFormat,
    frame_buffer: wgpu::Buffer,
    frame_bind: wgpu::BindGroup,
    sky_table: wgpu::Texture,
    /// The sky for the clock it was computed at.
    sky: Option<(f64, atmosphere::Sky)>,
    shadow_bind: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
    shadow_pipeline: wgpu::RenderPipeline,
    opaque_pipeline: wgpu::RenderPipeline,
    blend_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    meshes: Vec<GpuMesh>,
    materials: Vec<GpuMaterial>,
    instance_buffer: wgpu::Buffer,
    /// What the scene is drawn into, for the current window size.
    targets: Option<Targets>,
    upscale: Upscale,
    /// Chosen size of the 3D picture as a part of the window's.
    scale: Option<f32>,
}

fn entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
    ty: wgpu::BindingType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    }
}

const UNIFORM: wgpu::BindingType = wgpu::BindingType::Buffer {
    ty: wgpu::BufferBindingType::Uniform,
    has_dynamic_offset: false,
    min_binding_size: None,
};

fn buffer(device: &wgpu::Device, data: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: data.len() as u64,
        usage,
        mapped_at_creation: true,
    });
    buffer
        .slice(..)
        .get_mapped_range_mut()
        .expect("buffer is mapped at creation")
        .copy_from_slice(data);
    buffer.unmap();
    buffer
}

fn target(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    samples: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// Halves an RGBA image with a box filter.
fn halve(pixels: &[u8], width: u32, height: u32) -> (Vec<u8>, u32, u32) {
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            for c in 0..4 {
                let mut sum = 0u32;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let sx = (x * 2 + dx).min(width - 1);
                    let sy = (y * 2 + dy).min(height - 1);
                    sum += u32::from(pixels[((sy * width + sx) * 4 + c) as usize]);
                }
                out.push((sum / 4) as u8);
            }
        }
    }
    (out, w, h)
}

fn upload_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &Texture,
) -> wgpu::TextureView {
    // Images larger than the minimum hardware limit are scaled down.
    let limit = device.limits().max_texture_dimension_2d;
    let (mut pixels, mut width, mut height) = (texture.rgba.clone(), texture.width, texture.height);
    while width > limit || height > limit {
        (pixels, width, height) = halve(&pixels, width, height);
    }
    let levels = 32 - width.max(height).leading_zeros();
    let gpu = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if texture.linear {
            wgpu::TextureFormat::Rgba8Unorm
        } else {
            wgpu::TextureFormat::Rgba8UnormSrgb
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for level in 0..levels {
        let mut destination = gpu.as_image_copy();
        destination.mip_level = level;
        queue.write_texture(
            destination,
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        (pixels, width, height) = halve(&pixels, width, height);
    }
    gpu.create_view(&wgpu::TextureViewDescriptor::default())
}

impl Renderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        quality: Quality,
        scene: &Scene,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries,
            })
        };
        let frame_layout = layout(&[
            entry(0, both, UNIFORM),
            entry(
                1,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                2,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ]);
        let material_layout = layout(&[
            entry(
                3,
                fragment,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(0, fragment, UNIFORM),
            entry(
                1,
                fragment,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                2,
                fragment,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ]);
        let shadow_layout = layout(&[
            entry(
                0,
                fragment,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                1,
                fragment,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
            ),
        ]);

        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame"),
            size: size_of::<FrameData>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky_table = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sky"),
            size: wgpu::Extent3d {
                width: atmosphere::WIDTH,
                height: atmosphere::HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let sky_view = sky_table.create_view(&Default::default());
        let sky_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let frame_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &frame_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: frame_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&sky_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sky_sampler),
                },
            ],
        });

        let shadow_view = target(
            device,
            quality.shadow_size(),
            quality.shadow_size(),
            DEPTH,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let shadow_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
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

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: quality.anisotropy(),
            ..Default::default()
        });
        let white = upload_texture(
            device,
            queue,
            &Texture {
                width: 1,
                height: 1,
                rgba: vec![255; 4],
                linear: false,
            },
        );
        let textures: Vec<_> = scene
            .textures
            .iter()
            .map(|t| upload_texture(device, queue, t))
            .collect();
        // Flat, fully rough and unshaded.
        let flat = upload_texture(
            device,
            queue,
            &Texture {
                width: 1,
                height: 1,
                rgba: vec![128, 128, 255, 255],
                linear: true,
            },
        );
        let make_material = |material: &Material| {
            // Weak graphics cards do without surface maps.
            let surface = material.surface.filter(|_| quality == Quality::High);
            let data = [
                material.base_color,
                [
                    material.metallic,
                    material.roughness,
                    f32::from(u8::from(material.gloss_mask)),
                    f32::from(u8::from(material.night_light)),
                ],
                [f32::from(u8::from(surface.is_some())), 0.0, 0.0, 0.0],
            ];
            let uniform = buffer(
                device,
                bytemuck::cast_slice(&data),
                wgpu::BufferUsages::UNIFORM,
            );
            let view = material.texture.map_or(&white, |i| &textures[i]);
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &material_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(
                            surface.map_or(&flat, |i| &textures[i]),
                        ),
                    },
                ],
            });
            GpuMaterial {
                bind,
                blend: material.blend,
            }
        };
        let materials = scene.materials.iter().map(make_material).collect();
        let meshes = scene
            .meshes
            .iter()
            .map(|mesh| GpuMesh {
                centre: bounding_sphere(&mesh.vertices).0,
                radius: bounding_sphere(&mesh.vertices).1,
                vertices: buffer(
                    device,
                    bytemuck::cast_slice(&mesh.vertices),
                    wgpu::BufferUsages::VERTEX,
                ),
                indices: buffer(
                    device,
                    bytemuck::cast_slice(&mesh.indices),
                    wgpu::BufferUsages::INDEX,
                ),
                count: mesh.indices.len() as u32,
                material: mesh.material,
            })
            .collect();
        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instances"),
            size: (scene.instances.len().max(1) * size_of::<InstanceData>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let pipeline_layout = |layouts: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: layouts,
                immediate_size: 0,
            })
        };
        let main_layout = pipeline_layout(&[
            Some(&frame_layout),
            Some(&material_layout),
            Some(&shadow_layout),
        ]);
        let frame_only = pipeline_layout(&[Some(&frame_layout)]);

        let vertex_attributes =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];
        let instance_attributes = wgpu::vertex_attr_array![
            3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4,
            7 => Float32x4, 8 => Float32x4, 9 => Float32x4
        ];
        let mesh_buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &vertex_attributes,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<InstanceData>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &instance_attributes,
            }),
        ];

        struct Pass<'a> {
            layout: &'a wgpu::PipelineLayout,
            vertex: &'a str,
            fragment: Option<&'a str>,
            meshes: bool,
            samples: u32,
            depth_write: bool,
            depth_compare: wgpu::CompareFunction,
            blend: Option<wgpu::BlendState>,
        }
        let pipeline = |pass: Pass| {
            let targets = [Some(wgpu::ColorTargetState {
                format,
                blend: pass.blend,
                write_mask: wgpu::ColorWrites::ALL,
            })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(pass.vertex),
                layout: Some(pass.layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(pass.vertex),
                    compilation_options: Default::default(),
                    buffers: if pass.meshes { &mesh_buffers } else { &[] },
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(pass.depth_write),
                    depth_compare: Some(pass.depth_compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: pass.samples,
                    ..Default::default()
                },
                fragment: pass.fragment.map(|entry| wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let samples = quality.samples();
        let shadow_pipeline = pipeline(Pass {
            layout: &frame_only,
            vertex: "vs_shadow",
            fragment: None,
            meshes: true,
            samples: 1,
            depth_write: true,
            depth_compare: wgpu::CompareFunction::LessEqual,
            blend: None,
        });
        let opaque_pipeline = pipeline(Pass {
            layout: &main_layout,
            vertex: "vs_main",
            fragment: Some("fs_main"),
            meshes: true,
            samples,
            depth_write: true,
            depth_compare: wgpu::CompareFunction::Greater,
            blend: None,
        });
        let blend_pipeline = pipeline(Pass {
            layout: &main_layout,
            vertex: "vs_main",
            fragment: Some("fs_main"),
            meshes: true,
            samples,
            depth_write: false,
            depth_compare: wgpu::CompareFunction::Greater,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
        });
        let sky_pipeline = pipeline(Pass {
            layout: &frame_only,
            vertex: "vs_sky",
            fragment: Some("fs_sky"),
            meshes: false,
            samples,
            depth_write: false,
            depth_compare: wgpu::CompareFunction::GreaterEqual,
            blend: None,
        });

        Self {
            quality,
            format,
            frame_buffer,
            frame_bind,
            sky_table,
            sky: None,
            shadow_bind,
            shadow_view,
            shadow_pipeline,
            opaque_pipeline,
            blend_pipeline,
            sky_pipeline,
            meshes,
            materials,
            instance_buffer,
            targets: None,
            upscale: Upscale::new(device, format),
            scale: None,
        }
    }

    /// Draws the 3D picture at this part of the window's width and height,
    /// from 0.25 to 1, in place of the automatic choice.
    pub fn set_scale(&mut self, scale: Option<f32>) {
        self.scale = scale.map(|s| s.clamp(0.25, 1.0));
        self.targets = None;
    }

    /// Draws `scene` (the one given to [`Renderer::new`]) into `view`.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        camera: &FlyCamera,
        scene: &Scene,
    ) {
        let window = (width, height);
        if self.targets.as_ref().is_none_or(|t| t.window != window) {
            let scale = self.scale.unwrap_or_else(|| {
                (self.quality.max_height() as f32 / height.max(1) as f32).min(1.0)
            });
            let part = |full: u32| ((full as f32 * scale).round() as u32).max(1);
            let size = (part(width), part(height));
            let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
            let samples = self.quality.samples();
            let depth = target(device, size.0, size.1, DEPTH, samples, usage);
            let multisampled =
                (samples > 1).then(|| target(device, size.0, size.1, self.format, samples, usage));
            let smaller = (size != window).then(|| {
                let usage = usage | wgpu::TextureUsages::TEXTURE_BINDING;
                let picture = target(device, size.0, size.1, self.format, 1, usage);
                let bind = self.upscale.bind(device, &picture);
                (picture, bind)
            });
            self.targets = Some(Targets {
                window,
                size,
                depth,
                samples: multisampled,
                smaller,
            });
        }
        let Some(targets) = &self.targets else {
            return;
        };
        let (width, height) = targets.size;

        // Everything is drawn relative to the camera, which sits at the origin.
        let projection =
            directx::perspective(FOV_Y, width as f32 / height.max(1) as f32, 2000.0, 0.2);
        let view_proj = projection * look_to_mat4(Vec3::ZERO, camera.forward(), Vec3::Y);
        // The sun moves slowly, so the sky is only worked out once a minute.
        let clock = scene.clock.unwrap_or(10.0 * 3600.0);
        if self
            .sky
            .as_ref()
            .is_none_or(|(at, _)| (clock - at).abs() >= 60.0)
        {
            let sky = atmosphere::sky(clock);
            upload_sky(queue, &self.sky_table, &sky.table);
            self.sky = Some((clock, sky));
        }
        let Some((_, sky)) = &self.sky else {
            return;
        };
        let light_view_proj = shadow_matrix(camera, sky.light, self.quality.shadow_size());
        let radius = match self.quality {
            Quality::Low => 0.0,
            Quality::High => 1.0,
        };
        let frame = FrameData {
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            light_view_proj: light_view_proj.to_cols_array_2d(),
            light_dir: sky.light.extend(sky.night).to_array(),
            light_color: sky.light_color.extend(sky.exposure).to_array(),
            sun_dir: sky.sun.extend(sky.golden).to_array(),
            ambient_up: sky.ambient_up.extend(0.0).to_array(),
            ambient_down: sky.ambient_down.extend(0.0).to_array(),
            screen: [width as f32, height as f32, 0.0, 0.0],
            // Samples 1.4 texels apart keep soft edges with fewer of them.
            shadow: [1.4 / self.quality.shadow_size() as f32, radius, 0.0, 0.0],
        };
        queue.write_buffer(&self.frame_buffer, 0, bytemuck::bytes_of(&frame));

        let instances: Vec<InstanceData> = scene
            .instances
            .iter()
            .map(|instance| {
                let offset = Vec3::from(instance.position.relative_to(camera.position));
                let model = Mat4::from_translation(offset) * instance.local;
                let normal = Mat3::from_mat4(model).inverse().transpose();
                InstanceData {
                    model: model.to_cols_array_2d(),
                    normal: [
                        normal.x_axis.extend(instance.glow).to_array(),
                        normal.y_axis.extend(0.0).to_array(),
                        normal.z_axis.extend(0.0).to_array(),
                    ],
                }
            })
            .collect();
        queue.write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(&instances));

        // Which instances are worth drawing in each pass.
        let spheres: Vec<(Vec3, f32)> = scene
            .instances
            .iter()
            .zip(&instances)
            .map(|(instance, data)| {
                let mesh = &self.meshes[instance.mesh];
                let model = Mat4::from_cols_array_2d(&data.model);
                let scale = model
                    .x_axis
                    .length()
                    .max(model.y_axis.length())
                    .max(model.z_axis.length());
                (model.transform_point3(mesh.centre), mesh.radius * scale)
            })
            .collect();
        let planes = side_planes(view_proj);
        let seen: Vec<bool> = spheres
            .iter()
            .map(|&(centre, radius)| {
                planes
                    .iter()
                    .all(|p| p.truncate().dot(centre) + p.w >= -radius)
            })
            .collect();
        // Near things first, so that what they hide is not shaded. Huge
        // meshes like the ground go last.
        let far = |i: usize| {
            let (centre, radius) = spheres[i];
            (radius > 600.0, centre.length())
        };
        let mut order: Vec<usize> = (0..spheres.len()).collect();
        order.sort_by(|&a, &b| {
            let (a, b) = (far(a), far(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        let casts: Vec<bool> = spheres
            .iter()
            .map(|&(centre, radius)| centre.length() < radius + SHADOW_RANGE * 2.0)
            .collect();

        let mut encoder = device.create_command_encoder(&Default::default());
        let depth = &targets.depth;
        let msaa = &targets.samples;
        let picture = targets.smaller.as_ref().map_or(view, |s| &s.0);
        let depth_attachment = |view, clear| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(clear),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadows"),
                color_attachments: &[],
                depth_stencil_attachment: Some(depth_attachment(&self.shadow_view, 1.0)),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow_pipeline);
            pass.set_bind_group(0, &self.frame_bind, &[]);
            self.draw(
                &mut pass,
                scene,
                false,
                false,
                &casts,
                order.iter().copied(),
            );
        }
        {
            let color = wgpu::RenderPassColorAttachment {
                view: msaa.as_ref().unwrap_or(picture),
                depth_slice: None,
                resolve_target: msaa.as_ref().map(|_| picture),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main"),
                color_attachments: &[Some(color)],
                // Reversed: near is 1, far is 0.
                depth_stencil_attachment: Some(depth_attachment(depth, 0.0)),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.frame_bind, &[]);
            pass.set_bind_group(2, &self.shadow_bind, &[]);
            pass.set_pipeline(&self.opaque_pipeline);
            self.draw(&mut pass, scene, true, false, &seen, order.iter().copied());
            // After the solid things, so it is only shaded where it shows.
            pass.set_pipeline(&self.sky_pipeline);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.blend_pipeline);
            // Glass the other way round: far panes first.
            self.draw(
                &mut pass,
                scene,
                true,
                true,
                &seen,
                order.iter().rev().copied(),
            );
        }
        if let Some((_, bind)) = &targets.smaller {
            self.upscale.draw(&mut encoder, bind, view);
        }
        queue.submit([encoder.finish()]);
    }

    fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        scene: &Scene,
        materials: bool,
        blend: bool,
        wanted: &[bool],
        order: impl Iterator<Item = usize>,
    ) {
        for index in order {
            let instance = &scene.instances[index];
            let mesh = &self.meshes[instance.mesh];
            let material = &self.materials[mesh.material];
            if material.blend != blend || !instance.visible || !wanted[index] {
                continue;
            }
            if materials {
                pass.set_bind_group(1, &material.bind, &[]);
            }
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            let index = index as u32;
            pass.draw_indexed(0..mesh.count, 0, index..index + 1);
        }
    }
}

/// A 16-bit float, for the positive values of the sky table.
fn half(value: f32) -> u16 {
    let bits = value.clamp(0.0, 60_000.0).to_bits();
    let exponent = (bits >> 23) as i32 - 112;
    if exponent <= 0 {
        0
    } else {
        ((exponent as u32) << 10 | (bits & 0x007F_FFFF) >> 13) as u16
    }
}

fn upload_sky(queue: &wgpu::Queue, texture: &wgpu::Texture, table: &[Vec3]) {
    let data: Vec<u16> = table
        .iter()
        .flat_map(|c| [half(c.x), half(c.y), half(c.z), half(1.0)])
        .collect();
    queue.write_texture(
        texture.as_image_copy(),
        bytemuck::cast_slice(&data),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(atmosphere::WIDTH * 8),
            rows_per_image: None,
        },
        texture.size(),
    );
}

fn bounding_sphere(vertices: &[Vertex]) -> (Vec3, f32) {
    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    for v in vertices {
        min = min.min(Vec3::from(v.position));
        max = max.max(Vec3::from(v.position));
    }
    ((min + max) / 2.0, (max - min).length() / 2.0)
}

/// The left, right, bottom, top and near-side planes of the view, pointing
/// inwards, with unit normals.
fn side_planes(view_proj: Mat4) -> [Vec4; 5] {
    let [x, y, w] = [0, 1, 3].map(|i| view_proj.row(i));
    [w + x, w - x, w + y, w - y, w].map(|p| p / p.truncate().length())
}

/// Orthographic sun view around the camera, snapped to whole shadow texels so
/// shadow edges do not crawl while the camera moves.
fn shadow_matrix(camera: &FlyCamera, sun: Vec3, size: u32) -> Mat4 {
    let rotation = look_to_mat4(Vec3::ZERO, -sun, Vec3::Y);
    let world = DVec3::new(camera.position.x, camera.position.y, camera.position.z);
    let basis = Mat3::from_mat4(rotation).as_dmat3();
    let in_light = basis * world;
    let texel = f64::from(SHADOW_RANGE * 2.0) / f64::from(size);
    let snapped = (in_light / texel).floor() * texel;
    let offset = (in_light - snapped).as_vec3();
    let projection = directx::orthographic(
        -SHADOW_RANGE,
        SHADOW_RANGE,
        -SHADOW_RANGE,
        SHADOW_RANGE,
        -200.0,
        200.0,
    );
    projection * Mat4::from_translation(offset) * rotation
}
