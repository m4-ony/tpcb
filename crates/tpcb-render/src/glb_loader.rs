use std::collections::BTreeMap;
use glam::{Mat4, Vec3};

use crate::mesh::{CpuMesh, TextureData, Vertex3D};

pub struct GlbSubMesh {
    pub mesh: CpuMesh,
    pub texture_index: Option<usize>,
}

pub struct LoadedGlb {
    pub submeshes: Vec<GlbSubMesh>,
    pub textures: Vec<TextureData>,
}

pub fn load_custom_glb(bytes: &[u8], target_length_m: Option<f32>) -> Result<LoadedGlb, String> {
    let (doc, buffers, images) =
        gltf::import_slice(bytes).map_err(|e| format!("glTF import error: {e}"))?;

    let textures: Vec<TextureData> = images
        .iter()
        .map(|img| TextureData {
            width: img.width,
            height: img.height,
            rgba: match img.format {
                gltf::image::Format::R8G8B8A8 => img.pixels.clone(),
                gltf::image::Format::R8G8B8 => {
                    let mut out = Vec::with_capacity((img.width * img.height * 4) as usize);
                    for &[r, g, b] in img.pixels.as_chunks::<3>().0 {
                        out.extend_from_slice(&[r, g, b, 255]);
                    }
                    out
                }
                _ => vec![255u8; (img.width * img.height * 4) as usize],
            },
        })
        .collect();

    let mut buckets: BTreeMap<Option<usize>, CpuMesh> = BTreeMap::new();
    let mut aabb_min = Vec3::splat(f32::INFINITY);
    let mut aabb_max = Vec3::splat(f32::NEG_INFINITY);

    for scene in doc.scenes() {
        for node in scene.nodes() {
            visit_node(&node, Mat4::IDENTITY, &buffers, &mut buckets, &mut aabb_min, &mut aabb_max);
        }
    }

    if let Some(target_len) = target_length_m
        && !buckets.is_empty()
    {
        let size = aabb_max - aabb_min;
        let horiz = size.x.max(size.z);
        if horiz > 1e-6 {
            let already_metric = (horiz - target_len).abs() / target_len <= 0.15;
            let scale = if already_metric { 1.0 } else { target_len / horiz };
            let cx = if already_metric { 0.0 } else { (aabb_min.x + aabb_max.x) * 0.5 };
            let cz = if already_metric { 0.0 } else { (aabb_min.z + aabb_max.z) * 0.5 };
            let min_y = aabb_min.y;
            for sub in buckets.values_mut() {
                for v in &mut sub.vertices {
                    v.pos[0] = (v.pos[0] - cx) * scale;
                    v.pos[1] = (v.pos[1] - min_y) * scale + 0.0002;
                    v.pos[2] = (v.pos[2] - cz) * scale;
                }
            }
        }
    }

    let submeshes = buckets
        .into_iter()
        .filter(|(_, m)| !m.indices.is_empty())
        .map(|(texture_index, mesh)| GlbSubMesh { mesh, texture_index })
        .collect();

    Ok(LoadedGlb { submeshes, textures })
}

fn visit_node(
    node: &gltf::Node<'_>,
    parent: Mat4,
    buffers: &[gltf::buffer::Data],
    buckets: &mut BTreeMap<Option<usize>, CpuMesh>,
    aabb_min: &mut Vec3,
    aabb_max: &mut Vec3,
) {
    let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
    let normal_mat = world.inverse().transpose();

    if let Some(mesh) = node.mesh() {
        for prim in mesh.primitives() {
            let reader = prim.reader(|b| Some(&buffers[b.index()]));
            let Some(pos_it) = reader.read_positions() else { continue };
            let positions: Vec<[f32; 3]> = pos_it.collect();
            let normals: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|it| it.collect())
                .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()]);
            let uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|tc| tc.into_f32().collect())
                .unwrap_or_else(|| vec![[0.5, 0.5]; positions.len()]);

            let pbr = prim.material().pbr_metallic_roughness();
            let tex_idx = pbr.base_color_texture().map(|t| t.texture().source().index());
            let color = pbr.base_color_factor();
            let metallic = pbr.metallic_factor();
            let roughness = pbr.roughness_factor();
            let em = prim.material().emissive_factor();
            let emissive = em[0].max(em[1]).max(em[2]);

            let dst = buckets.entry(tex_idx).or_default();
            let base = dst.vertices.len() as u32;
            for ((p, n), uv) in positions.iter().zip(normals.iter()).zip(uvs.iter()) {
                let wp = (world * Vec3::from_array(*p).extend(1.0)).truncate();
                let wn = (normal_mat * Vec3::from_array(*n).extend(0.0)).truncate().normalize_or_zero();
                *aabb_min = aabb_min.min(wp);
                *aabb_max = aabb_max.max(wp);
                dst.vertices.push(Vertex3D {
                    pos: wp.to_array(),
                    normal: wn.to_array(),
                    color,
                    pbr: [metallic, roughness, emissive, 0.0],
                    uv: *uv,
                });
            }
            if let Some(ir) = reader.read_indices() {
                for idx in ir.into_u32() {
                    dst.indices.push(base + idx);
                }
            } else {
                for idx in 0..(positions.len() as u32) {
                    dst.indices.push(base + idx);
                }
            }
        }
    }

    for child in node.children() {
        visit_node(&child, world, buffers, buckets, aabb_min, aabb_max);
    }
}
