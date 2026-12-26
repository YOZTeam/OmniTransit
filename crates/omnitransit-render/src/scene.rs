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
            self.materials.push(Material {
                base_color: pbr.base_color_factor(),
                metallic: pbr.metallic_factor(),
                roughness: pbr.roughness_factor(),
                texture: pbr
                    .base_color_texture()
                    .map(|t| first_texture + t.texture().source().index()),
                blend: material.alpha_mode() == gltf::material::AlphaMode::Blend,
                gloss_mask: false,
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
    }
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
