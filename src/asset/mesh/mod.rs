//! Mesh parsing (storage_type 1 raw bodies).
//!
//! The layout was reverse-engineered from the live client
//! (`Resource_MESH::set_mesh_from_packed_resource`, verified byte-level
//! against every mesh in the shipped data files):
//!
//! ```text
//! [varint version]                    // 7, 8, 10 observed (≥ 4 required)
//! [varint lod_count]
//! [f32 scale]                         // only when version > 9
//! per LOD:
//!   [varint lod_field]                // only when version > 8
//!   [varint surface_count]
//!   per surface:
//!     [varint flag][u32 a][u32 b]
//!     [varint name_len][name]
//!     [varint f1][varint f2]                       (v4..6 adds 17 varints + u32)
//!     [varint f3][u32 color]                       // version ≥ 7 (v≤6: only if v > 2)
//!     [varint tex_count]
//!     per texture: [varint a][varint resource_id]
//!     [varint polyarray_count]
//!     per polyarray:
//!       [u32 a][u32 b][varint rgba_flag][varint c][4 × varint rgba]
//!       [varint vertex_count]    + n × 12B (3 × f32)
//!       [varint normal_count]    + n × 12B (3 × f32)
//!       [varint index_count]     + n × varint (u16 indices)
//!       [varint color_count]     + n × 4 varint (rgba bytes)
//!       [varint texcoord_sets]   per set: [varint n] + n × 8B (2 × f32)
//!       [varint weight_count]    per vertex: [varint n] +
//!                                per influence: [varint ?][varint bone] + 7 × u32
//!   [varint has_skeleton]
//!   if nonzero:
//!     [varint bone_count]
//!     per bone: [7 × u32: quat(4) + pos(3)][varint name_len][name]
//!               [u32 parent][u32 order]                    (order only if v > 1)
//!   [varint area_count]                // influences; layout differs by version
//!   per area (v < 8): [varint type]
//!        if type == 3: polygon volume [varint vc] + vc×12B + [varint fc] +
//!                      fc × (3 × varint u16) + [varint nc] + nc×12B
//!        [varint name_len][name]
//!        non-polygon volumes abort the import after their name
//!   per area (v ≥ 8): [varint name_len][name][u32 type]
//!        [varint extra if header flag ≥ 2]
//!        if type == 3: polygon volume (same as above)
//!        non-polygon volumes abort after the area
//!   [varint unknown]
//!   [varint anim_count] + anim_count × u32      // only when version > 4
//!   [varint impostor]
//!   if nonzero (v ≥ 7): [u32 level_count]
//!     if ≥ 1: [varint len][len bytes = embedded PackedResource texture]
//!     if != 1: [varint len][len bytes = embedded PackedResource texture]
//!   [varint tag]                       // renderable chunk; tag 5 observed
//!   if tag == 5:
//!     [varint render_type][varint geometry_type]
//!     [u32 vertex_count]
//!     [varint len][len bytes]          // GPU vertex buffer (64B/vertex)
//!     [u32 index_count]
//!     [varint index_type][varint len][len bytes]  // GPU index buffer
//!     [varint drawset_count] × [varint][5×u32][varint name_len][name]
//!     [varint atlas_count]  × same
//!   the body ends with zero padding (verified: all shipped meshes)
//! ```
//!
//! Integers use a variable-length encoding throughout: the low 2 bits of the
//! first byte select the length (1-4 bytes), the value is the remaining 6
//! bits of the first byte plus the following bytes in little-endian 6/14/22
//! bit groups.

use anyhow::{anyhow, Result};
use crate::errors::AssetErrors;

/// A single influence (bone weight) of a vertex.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshWeight {
    /// First varint of the influence record (semantics unverified)
    pub unknown: u32,
    /// Bone index into the skeleton
    pub bone: u32,
    /// Raw weight value
    pub weight: f32,
    /// Remaining unverified u32s of the influence record
    pub extra: Vec<u32>,
}

/// One geometry block of a surface (one material group / draw call).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshPolyArray {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Triangle indices into `positions`
    pub indices: Vec<u16>,
    /// Per-vertex colors (rgba bytes)
    pub colors: Vec<[u8; 4]>,
    /// One entry per texcoord set, each a list of (u, v)
    pub texcoords: Vec<Vec<[f32; 2]>>,
    /// One entry per vertex, its bone influences
    pub weights: Vec<Vec<MeshWeight>>,
}

/// A surface of a mesh: a name, render/material parameters and geometry.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshSurface {
    pub name: String,
    pub flag: u32,
    /// Raw u32 read after the flag (semantics unverified)
    pub field_a: u32,
    /// Raw u32 read after `field_a` (semantics unverified)
    pub field_b: u32,
    pub textures: Vec<(u32, u32)>,
    pub polyarrays: Vec<MeshPolyArray>,
}

/// A skeleton bone.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshBone {
    pub name: String,
    /// Local rotation quaternion (x, y, z, w)
    pub rotation: [f32; 4],
    /// Local position
    pub position: [f32; 3],
    /// Parent bone index, -1 = root
    pub parent: u32,
    pub order: u32,
}

/// An influence area: a named polygon volume (collision / attachment zone).
#[derive(Debug, Clone, PartialEq)]
pub struct InfluenceArea {
    pub name: String,
    pub vertices: Vec<[f32; 3]>,
    /// Triangle indices into `vertices`
    pub faces: Vec<[u16; 3]>,
    pub normals: Vec<[f32; 3]>,
}

/// A draw call bound to one surface of a LOD.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawSet {
    /// Surface index this draw set renders
    pub surface_index: usize,
    pub name: String,
    /// Five raw u32 parameters (draw ranges / offsets; semantics unverified)
    pub params: [u32; 5],
}

/// The per-LOD renderable chunk (tag 5): GPU vertex/index buffers plus the
/// draw-call lists that reference the surfaces.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RenderChunk {
    pub vertex_count: u32,
    pub index_count: u32,
    pub drawsets: Vec<DrawSet>,
    pub atlas_drawsets: Vec<DrawSet>,
}

/// An embedded impostor texture (a full PackedResource payload).
#[derive(Debug, Clone, PartialEq)]
pub struct EmbeddedTexture {
    pub bytes: Vec<u8>,
}

/// One LOD level of a mesh.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshLod {
    pub surfaces: Vec<MeshSurface>,
    pub bones: Option<Vec<MeshBone>>,
    pub influence_areas: Vec<InfluenceArea>,
    /// Animation resource ids
    pub animations: Vec<u32>,
    pub impostor: Option<Vec<EmbeddedTexture>>,
    pub render_chunk: Option<RenderChunk>,
}

/// A parsed mesh resource.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    pub version: u32,
    pub lods: Vec<MeshLod>,
    /// Byte offset where the verified structure ends; the remainder of the
    /// body holds renderable/GPU chunk data (tag-based, not yet mapped).
    /// Byte offset where the parsed structure ends. The remainder of the
    /// body is zero padding (verified against every shipped mesh).
    pub geometry_end: usize,
}

fn err(reason: &str) -> anyhow::Error {
    anyhow!(AssetErrors::FormatError(reason.to_string()))
}

struct Buf<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> Buf<'a> {
    fn new(d: &'a [u8]) -> Self {
        Buf { d, p: 0 }
    }

    fn byte(&mut self) -> Result<u8> {
        let b = *self
            .d
            .get(self.p)
            .ok_or_else(|| err("mesh body truncated"))?;
        self.p += 1;
        Ok(b)
    }

    /// Variable-length integer: low 2 bits of the first byte select the
    /// length, the value is b0>>2 | b1<<6 | b2<<14 | b3<<22.
    fn varint(&mut self) -> Result<u32> {
        let b0 = self.byte()?;
        let code = (b0 & 3) as usize;
        let mut v = (b0 >> 2) as u32;
        for i in 0..code {
            v += (self.byte()? as u32) << (6 + 8 * i);
        }
        Ok(v)
    }

    fn raw_u32(&mut self) -> Result<u32> {
        let s = self
            .d
            .get(self.p..self.p + 4)
            .ok_or_else(|| err("mesh body truncated"))?;
        self.p += 4;
        Ok(u32::from_le_bytes(s.try_into().unwrap()))
    }

    fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.raw_u32()?))
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let s = self
            .d
            .get(self.p..self.p + n)
            .ok_or_else(|| err("mesh body truncated"))?;
        self.p += n;
        Ok(s)
    }

    fn f32x3(&mut self) -> Result<[f32; 3]> {
        Ok([self.f32()?, self.f32()?, self.f32()?])
    }
}

fn read_volume(
    b: &mut Buf,
) -> Result<(Vec<[f32; 3]>, Vec<[u16; 3]>, Vec<[f32; 3]>)> {
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    let mut normals = Vec::new();
    let vcount = b.varint()? as usize;
    for _ in 0..vcount {
        vertices.push(b.f32x3()?);
    }
    let fcount = b.varint()? as usize;
    for _ in 0..fcount {
        faces.push([b.varint()? as u16, b.varint()? as u16, b.varint()? as u16]);
    }
    let ncount = b.varint()? as usize;
    for _ in 0..ncount {
        normals.push(b.f32x3()?);
    }
    Ok((vertices, faces, normals))
}

impl Mesh {
    /// Parses the raw body of a MESH resource (storage_type 1).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let mut b = Buf::new(bytes);
        let version = b.varint()?;
        let lod_count = b.varint()?;
        if version < 4 {
            return Err(err("unsupported mesh version"));
        }
        if version > 9 {
            let _scale = b.f32()?;
        }

        let mut lods = Vec::new();
        for _lod in 0..lod_count {
            let mut lod = MeshLod::default();

            if version > 8 {
                let _lod_field = b.varint()?;
            }

            let surface_count = b.varint()? as usize;
            for _s in 0..surface_count {
                let flag = b.varint()?;
                let field_a = b.raw_u32()?;
                let field_b = b.raw_u32()?;
                let name_len = b.varint()? as usize;
                let name = String::from_utf8_lossy(b.take(name_len)?).into_owned();

                if (4..=6).contains(&version) {
                    let _ = b.varint()?;
                    for _ in 0..16 {
                        let _ = b.varint()?;
                    }
                    let _ = b.raw_u32()?;
                }

                let _f1 = b.varint()?;
                let _f2 = b.varint()?;
                if version >= 7 {
                    let _f3 = b.varint()?;
                    let _color = b.raw_u32()?;
                } else if version > 2 {
                    let _ = b.varint()?;
                    let _ = b.varint()?;
                    let _f3 = b.varint()?;
                    let _color = b.raw_u32()?;
                }

                let tex_count = b.varint()? as usize;
                let mut textures = Vec::new();
                for _ in 0..tex_count {
                    let a = b.varint()?;
                    let resource_id = b.varint()?;
                    textures.push((a, resource_id));
                }

                let pa_count = b.varint()? as usize;
                let mut polyarrays = Vec::new();
                for _pa in 0..pa_count {
                    let _pa_a = b.raw_u32()?;
                    let _pa_b = b.raw_u32()?;
                    let _rgba_flag = b.varint()?;
                    let _pa_c = b.varint()?;
                    for _ in 0..4 {
                        let _ = b.varint()?;
                    }

                    let vcount = b.varint()? as usize;
                    let mut positions = Vec::new();
                    for _ in 0..vcount {
                        positions.push(b.f32x3()?);
                    }
                    let ncount = b.varint()? as usize;
                    let mut normals = Vec::new();
                    for _ in 0..ncount {
                        normals.push(b.f32x3()?);
                    }
                    let icount = b.varint()? as usize;
                    let mut indices = Vec::new();
                    for _ in 0..icount {
                        indices.push(b.varint()? as u16);
                    }
                    let ccount = b.varint()? as usize;
                    let mut colors = Vec::new();
                    for _ in 0..ccount {
                        colors.push([
                            b.varint()? as u8,
                            b.varint()? as u8,
                            b.varint()? as u8,
                            b.varint()? as u8,
                        ]);
                    }
                    let tset_count = b.varint()? as usize;
                    let mut texcoords = Vec::new();
                    for _ in 0..tset_count {
                        let tcount = b.varint()? as usize;
                        let mut set = Vec::new();
                        for _ in 0..tcount {
                            set.push([b.f32()?, b.f32()?]);
                        }
                        texcoords.push(set);
                    }
                    let wcount = b.varint()? as usize;
                    let mut weights = Vec::new();
                    for _ in 0..wcount {
                        let n = b.varint()? as usize;
                        let mut vw = Vec::new();
                        for _ in 0..n {
                            let unknown = b.varint()?;
                            let bone = b.varint()?;
                            let weight = b.f32()?;
                            let mut extra = Vec::with_capacity(6);
                            for _ in 0..6 {
                                extra.push(b.raw_u32()?);
                            }
                            vw.push(MeshWeight { unknown, bone, weight, extra });
                        }
                        weights.push(vw);
                    }

                    polyarrays.push(MeshPolyArray {
                        positions,
                        normals,
                        indices,
                        colors,
                        texcoords,
                        weights,
                    });
                }

                lod.surfaces.push(MeshSurface {
                    name,
                    flag,
                    field_a,
                    field_b,
                    textures,
                    polyarrays,
                });
            }

            // skeleton
            let has_skeleton = b.varint()?;
            if has_skeleton != 0 {
                let bone_count = b.varint()? as usize;
                let mut bones = Vec::new();
                for _bi in 0..bone_count {
                    let rotation = [b.f32()?, b.f32()?, b.f32()?, b.f32()?];
                    let position = b.f32x3()?;
                    let name_len = b.varint()? as usize;
                    let name = String::from_utf8_lossy(b.take(name_len)?).into_owned();
                    let parent = b.raw_u32()?;
                    let order = if version > 1 { b.raw_u32()? } else { 0 };
                    bones.push(MeshBone { name, rotation, position, parent, order });
                }
                lod.bones = Some(bones);
            }

            // influence areas
            let mut extra_flag = false;
            let area_count = if version >= 8 {
                let a = b.varint()?;
                if a == 0 {
                    let flag = b.varint()?;
                    let count = b.varint()?;
                    extra_flag = flag >= 2;
                    count as usize
                } else {
                    a as usize
                }
            } else {
                b.varint()? as usize
            };
            for _ai in 0..area_count {
                if version >= 8 {
                    let name_len = b.varint()? as usize;
                    let name = String::from_utf8_lossy(b.take(name_len)?).into_owned();
                    let vtype = b.raw_u32()?;
                    if extra_flag {
                        let _ = b.varint()?;
                    }
                    if vtype == 3 {
                        let (vertices, faces, normals) = read_volume(&mut b)?;
                        lod.influence_areas.push(InfluenceArea { name, vertices, faces, normals });
                    } else {
                        // non-polygon volume: creation fails, the import
                        // aborts right after this area's name
                        break;
                    }
                } else {
                    let vtype = b.varint()?;
                    if vtype == 3 {
                        let (vertices, faces, normals) = read_volume(&mut b)?;
                        let name_len = b.varint()? as usize;
                        let name = String::from_utf8_lossy(b.take(name_len)?).into_owned();
                        lod.influence_areas.push(InfluenceArea { name, vertices, faces, normals });
                    } else {
                        let name_len = b.varint()? as usize;
                        let _name = b.take(name_len)?;
                        // non-polygon volume aborts the import
                        break;
                    }
                }
            }

            let _post_influences = b.varint()?;

            if version > 4 {
                let anim_count = b.varint()? as usize;
                for _ in 0..anim_count {
                    lod.animations.push(b.raw_u32()?);
                }
            }

            let impostor_flag = b.varint()?;
            if impostor_flag != 0 {
                if version < 7 {
                    return Err(err("unsupported impostor block (version < 7)"));
                }
                let level_count = b.raw_u32()? as usize;
                let mut textures = Vec::new();
                if level_count >= 1 {
                    let l1 = b.varint()? as usize;
                    textures.push(EmbeddedTexture { bytes: b.take(l1)?.to_vec() });
                    if level_count != 1 {
                        let l2 = b.varint()? as usize;
                        textures.push(EmbeddedTexture { bytes: b.take(l2)?.to_vec() });
                    }
                }
                lod.impostor = Some(textures);
            }

            // renderable chunk: GPU buffers + draw calls for this LOD.
            // tag -1 would mean none; every shipped mesh carries tag 5.
            let tag = b.varint()?;
            if tag == 5 {
                let _render_type = b.varint()?;
                let _geometry_type = b.varint()?;
                let vertex_count = b.raw_u32()?;
                let vlen = b.varint()? as usize;
                let _vertex_data = b.take(vlen)?;
                let index_count = b.raw_u32()?;
                let _index_type = b.varint()?;
                let ilen = b.varint()? as usize;
                let _index_data = b.take(ilen)?;
                let mut chunk = RenderChunk { vertex_count, index_count, ..Default::default() };
                for pass in 0..2 {
                    let ds_count = b.varint()? as usize;
                    let list = if pass == 0 { &mut chunk.drawsets } else { &mut chunk.atlas_drawsets };
                    for k in 0..ds_count {
                        let _field = b.varint()?;
                        let mut params = [0u32; 5];
                        for p in &mut params {
                            *p = b.raw_u32()?;
                        }
                        let name_len = b.varint()? as usize;
                        let name = String::from_utf8_lossy(b.take(name_len)?).into_owned();
                        list.push(DrawSet { surface_index: k, name, params });
                    }
                }
                lod.render_chunk = Some(chunk);
            }

            // trailing renderable/GPU chunk data follows per LOD; not yet
            // mapped — it sits between LODs, so parsing continues and the
            // next LOD header may fail on meshes that embed it.
            lods.push(lod);
        }

        Ok(Mesh { version, lods, geometry_end: b.p })
    }
}
