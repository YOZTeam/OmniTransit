//! CPU-side scene data and glTF loading.

use glam::{Mat4, Quat, Vec3};
use omnitransit_core::position::WorldPosition;
use std::path::Path;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub material: usize,
}

pub struct Texture {
    pub width: u32,
    pub height: u32,
    /// sRGB, 8 bits per channel, RGBA.
    pub rgba: Vec<u8>,
    /// Numbers rather than colours, as in a surface map.
    pub linear: bool,
}

#[derive(Clone)]
pub struct Material {
    /// Linear RGBA.
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub texture: Option<usize>,
    pub blend: bool,
    /// The texture's alpha marks glass: 0 is shiny, 1 keeps `roughness`.
    pub gloss_mask: bool,
    /// Lit by itself after dark, like a street lamp.
    pub night_light: bool,
    /// Surface map: red and green lean the normal along u and v, blue scales
    /// the roughness, alpha is the ambient light that reaches the spot.
    pub surface: Option<usize>,
}

impl Material {
    pub fn plain(rgb: [f32; 3], roughness: f32) -> Self {
        Self {
            base_color: [rgb[0], rgb[1], rgb[2], 1.0],
            metallic: 0.0,
            roughness,
            texture: None,
            blend: false,
            gloss_mask: false,
            night_light: false,
            surface: None,
        }
    }
}

/// One placed mesh. `local` is applied first, then the world position.
pub struct Instance {
    pub mesh: usize,
    pub position: WorldPosition,
    pub local: Mat4,
    /// Node name from the model file, empty for generated geometry.
    pub name: String,
    pub visible: bool,
    /// Light given off by the surface itself, as a multiple of its colour.
    pub glow: f32,
}

#[derive(Default)]
pub struct Scene {
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub textures: Vec<Texture>,
    pub instances: Vec<Instance>,
    /// Seconds after midnight, for the sky. Mid-morning when not set.
    pub clock: Option<f64>,
}

impl Scene {
    pub fn add_material(&mut self, material: Material) -> usize {
        self.materials.push(material);
        self.materials.len() - 1
    }

    pub fn add_mesh(&mut self, mesh: Mesh) -> usize {
        self.meshes.push(mesh);
        self.meshes.len() - 1
    }

    pub fn place(&mut self, mesh: usize, position: WorldPosition, local: Mat4) {
        self.instances.push(Instance {
            mesh,
            position,
            local,
            name: String::new(),
            visible: true,
            glow: 0.0,
        });
    }

    /// Loads a `.glb` or `.gltf` file and places its default scene at
    /// `position`, turned `yaw` radians around the vertical axis.
    pub fn load_gltf(
        &mut self,
        path: &Path,
        position: WorldPosition,
        yaw: f32,
    ) -> Result<(), gltf::Error> {
        let (document, buffers, images) = gltf::import(path)?;
        let first_texture = self.textures.len();
        for image in &images {
            self.textures.push(to_rgba(image));
        }
        let first_material = self.materials.len();
        for material in document.materials() {
            let pbr = material.pbr_metallic_roughness();
            let surface = surface_map(&material, &images).map(|map| {
                self.textures.push(map);
                self.textures.len() - 1
            });
            self.materials.push(Material {
                surface,
                base_color: pbr.base_color_factor(),
                metallic: pbr.metallic_factor(),
                roughness: pbr.roughness_factor(),
                texture: pbr
                    .base_color_texture()
                    .map(|t| first_texture + t.texture().source().index()),
                blend: material.alpha_mode() == gltf::material::AlphaMode::Blend,
                gloss_mask: false,
                night_light: false,
            });
        }
        let fallback = self.add_material(Material::plain([0.8, 0.8, 0.8], 0.8));

        let Some(scene) = document
            .default_scene()
            .or_else(|| document.scenes().next())
        else {
            return Ok(());
        };
        let root = Mat4::from_quat(Quat::from_rotation_y(yaw));
        let mut stack: Vec<_> = scene.nodes().map(|node| (node, root)).collect();
        while let Some((node, parent)) = stack.pop() {
            let local = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
            stack.extend(node.children().map(|child| (child, local)));
            let Some(mesh) = node.mesh() else { continue };
            for primitive in mesh.primitives() {
                if primitive.mode() != gltf::mesh::Mode::Triangles {
                    continue;
                }
                let reader = primitive.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
                let Some(positions) = reader.read_positions() else {
                    continue;
                };
                let mut vertices: Vec<Vertex> = positions
                    .map(|position| Vertex {
                        position,
                        normal: [0.0; 3],
                        uv: [0.0; 2],
                    })
                    .collect();
                if let Some(uvs) = reader.read_tex_coords(0) {
                    for (vertex, uv) in vertices.iter_mut().zip(uvs.into_f32()) {
                        vertex.uv = uv;
                    }
                }
                let mut indices: Vec<u32> = match reader.read_indices() {
                    Some(indices) => indices.into_u32().collect(),
                    None => (0..vertices.len() as u32).collect(),
                };
                indices.truncate(indices.len() / 3 * 3);
                if indices.iter().any(|&i| i as usize >= vertices.len()) {
                    continue;
                }
                match reader.read_normals() {
                    Some(normals) => {
                        for (vertex, normal) in vertices.iter_mut().zip(normals) {
                            vertex.normal = normal;
                        }
                    }
                    None => flat_normals(&mut vertices, &mut indices),
                }
                if indices.is_empty() {
                    continue;
                }
                let material = primitive
                    .material()
                    .index()
                    .map_or(fallback, |i| first_material + i);
                let mesh = self.add_mesh(Mesh {
                    vertices,
                    indices,
                    material,
                });
                self.place(mesh, position, local);
                if let (Some(instance), Some(name)) = (self.instances.last_mut(), node.name()) {
                    instance.name = name.to_string();
                }
            }
        }
        Ok(())
    }
}

/// Gives every triangle its own vertices and face normal.
fn flat_normals(vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    let mut out = Vec::with_capacity(indices.len());
    for triangle in indices.as_chunks::<3>().0 {
        let corner = |i: usize| vertices[triangle[i] as usize];
        let [a, b, c] = [corner(0), corner(1), corner(2)];
        let pa = Vec3::from(a.position);
        let normal = (Vec3::from(b.position) - pa)
            .cross(Vec3::from(c.position) - pa)
            .normalize_or_zero()
            .to_array();
        out.extend([a, b, c].map(|v| Vertex { normal, ..v }));
    }
    *indices = (0..out.len() as u32).collect();
    *vertices = out;
}

fn to_rgba(image: &gltf::image::Data) -> Texture {
    use gltf::image::Format;
    let pixels = (image.width * image.height) as usize;
    let rgba = match image.format {
        Format::R8G8B8A8 => image.pixels.clone(),
        Format::R8G8B8 => image
            .pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        Format::R8 => image.pixels.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        // Other formats (16-bit, float) are rare for colour textures.
        _ => vec![255; pixels * 4],
    };
    Texture {
        width: image.width,
        height: image.height,
        rgba,
        linear: false,
    }
}

/// Packs a model's normal, roughness and occlusion textures into one surface
/// map, or `None` when it has none of them.
fn surface_map(material: &gltf::Material<'_>, images: &[gltf::image::Data]) -> Option<Texture> {
    let load = |texture: gltf::Texture<'_>| images.get(texture.source().index()).map(to_rgba);
    let normal = material.normal_texture();
    let scale = normal.as_ref().map_or(1.0, |n| n.scale());
    let normal = normal.and_then(|n| load(n.texture()));
    let rough = material
        .pbr_metallic_roughness()
        .metallic_roughness_texture()
        .and_then(|t| load(t.texture()));
    let occlusion = material.occlusion_texture();
    let strength = occlusion.as_ref().map_or(0.0, |o| o.strength());
    let occlusion = occlusion.and_then(|o| load(o.texture()));

    let maps = [&normal, &rough, &occlusion];
    let width = maps
        .iter()
        .filter_map(|m| m.as_ref())
        .map(|t| t.width)
        .max()?;
    let height = maps
        .iter()
        .filter_map(|m| m.as_ref())
        .map(|t| t.height)
        .max()?;
    let sample = |map: &Option<Texture>, x: u32, y: u32| {
        map.as_ref().map(|t| {
            let i = ((y * t.height / height) * t.width + x * t.width / width) as usize * 4;
            [t.rgba[i], t.rgba[i + 1], t.rgba[i + 2]]
        })
    };
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            // glTF's green points up the picture, ours down it.
            let (nx, ny) = sample(&normal, x, y).map_or((128, 128), |p| {
                let lean = |v: f32| ((v - 127.5) * scale + 127.5).clamp(0.0, 255.0) as u8;
                (lean(f32::from(p[0])), lean(255.0 - f32::from(p[1])))
            });
            let r = sample(&rough, x, y).map_or(255, |p| p[1]);
            let ao = sample(&occlusion, x, y).map_or(255, |p| {
                (255.0 - f32::from(255 - p[0]) * strength).clamp(0.0, 255.0) as u8
            });
            rgba.extend([nx, ny, r, ao]);
        }
    }
    Some(Texture {
        width,
        height,
        rgba,
        linear: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_placeholder_bus() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models/placeholder_bus.glb");
        let mut scene = Scene::default();
        scene
            .load_gltf(&path, WorldPosition::default(), 0.0)
            .expect("bus model loads");
        assert!(!scene.instances.is_empty());
        for mesh in &scene.meshes {
            assert!(mesh.material < scene.materials.len());
        }
    }
}
