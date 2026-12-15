//! Material parsing.
//!
//! Materials come in two encodings that describe the same structure:
//!
//! - `storage_type` 0: a DynamicDataStruct dictionary under the
//!   `material_info` var, with named properties (`shader`, `properties`,
//!   `name`). Property types here are 0 = float, 3 = color, 6 = texture.
//! - `storage_type` 1: the legacy binary format. A fixed header, the shader
//!   name, a run of per-param type codes, then a u32 offset table pointing
//!   at the param name strings, and finally the values in param order.
//!
//! The dictionary form is the semantic reference; the legacy form was
//! mapped against it using a material stored in both encodings.

use anyhow::{anyhow, Result};
use crate::errors::AssetErrors;
use super::raw::data::{PackedData, PackedDataValue};

/// The value of a material property.
#[derive(Debug, Clone, PartialEq)]
pub enum MaterialParamValue {
    /// Scalar float (dictionary type 0, legacy code 0x00)
    Float(f32),
    /// RGBA color (dictionary type 3, legacy code 0x01)
    Color([f32; 4]),
    /// Integer (legacy code 0x04)
    Int(u32),
    /// Texture reference: the resource id of a TEXTURE asset
    /// (dictionary type 6, legacy code 0x05)
    Texture(u32),
}

/// A named material property.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialParam {
    pub name: String,
    /// Human-readable description; only present in the dictionary form
    pub desc: Option<String>,
    pub value: MaterialParamValue,
}

/// A parsed material: a shader program plus its property values.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    /// Shader program the material renders with (e.g. "character.armor")
    pub shader: String,
    /// Material display name; only present in the dictionary form
    pub name: Option<String>,
    pub params: Vec<MaterialParam>,
}

fn fmt_err(reason: &str) -> anyhow::Error {
    anyhow!(AssetErrors::FormatError(reason.to_string()))
}

fn rd16(b: &[u8], p: usize) -> Result<u16> {
    b.get(p..p + 2)
        .map(|s| u16::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| fmt_err("material body truncated"))
}

fn rd32(b: &[u8], p: usize) -> Result<u32> {
    b.get(p..p + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| fmt_err("material body truncated"))
}

/// printable NUL-terminated string at `p`
fn cstr_at(b: &[u8], p: usize) -> Option<&str> {
    let rest = b.get(p..)?;
    let end = rest.iter().position(|&c| c == 0)?;
    if !rest[..end].iter().all(|&c| (0x20..0x7f).contains(&c)) {
        return None;
    }
    std::str::from_utf8(&rest[..end]).ok()
}

impl Material {
    /// Parses the legacy binary encoding (storage_type 1).
    ///
    /// ```text
    /// u32  values_offset            // where the value block starts
    /// u16  param_count
    /// u16  scalar_count             // type 0x00 params
    /// u32  color_count              // type 0x01 params
    /// u16  int_count                // type 0x04 params
    /// u16  texture_count            // type 0x05 params
    /// u32  shader_len + shader bytes + NUL
    /// u8   type codes, grouped scalars → colors → ints → textures
    /// u32[param_count]              // absolute offsets to the name strings
    /// u8[] param name C-strings
    /// values, in param order, sized by type code
    /// ```
    pub fn from_legacy(bytes: &[u8]) -> Result<Self> {
        let values_ofs = rd32(bytes, 0)? as usize;
        let param_count = rd16(bytes, 4)? as usize;
        let scalar_count = rd16(bytes, 6)? as usize;
        let color_count = rd32(bytes, 8)? as usize;
        let int_count = rd16(bytes, 12)? as usize;
        let texture_count = rd16(bytes, 14)? as usize;

        if scalar_count + color_count + int_count + texture_count != param_count {
            return Err(fmt_err("material type-code counts don't add up to param_count"));
        }

        let shader_len = rd32(bytes, 16)? as usize;
        let shader = bytes
            .get(20..20 + shader_len)
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .ok_or_else(|| fmt_err("material shader name out of bounds"))?;

        // after the shader C-string: one type-code byte per param,
        // grouped scalars → colors → ints → textures
        let mut p = 20 + shader_len + 1;
        let mut codes = Vec::with_capacity(param_count);
        codes.extend(std::iter::repeat(0x00u8).take(scalar_count));
        codes.extend(std::iter::repeat(0x01u8).take(color_count));
        codes.extend(std::iter::repeat(0x04u8).take(int_count));
        codes.extend(std::iter::repeat(0x05u8).take(texture_count));
        p += codes.len();

        // absolute offsets to the param name strings
        let mut names = Vec::with_capacity(param_count);
        for k in 0..param_count {
            let off = rd32(bytes, p + 4 * k)? as usize;
            let name = cstr_at(bytes, off)
                .ok_or_else(|| fmt_err("material param name offset out of bounds"))?;
            names.push(name.to_string());
        }
        p += 4 * param_count;

        // values follow, in param order, sized by type code
        let mut params = Vec::with_capacity(param_count);
        let mut c = values_ofs;
        for (name, code) in names.into_iter().zip(codes) {
            let value = match code {
                0x00 => {
                    let v = f32::from_bits(rd32(bytes, c)?);
                    c += 4;
                    MaterialParamValue::Float(v)
                }
                0x01 => {
                    let mut rgba = [0f32; 4];
                    for (i, slot) in rgba.iter_mut().enumerate() {
                        *slot = f32::from_bits(rd32(bytes, c + 4 * i)?);
                    }
                    c += 16;
                    MaterialParamValue::Color(rgba)
                }
                0x04 => {
                    let v = rd32(bytes, c)?;
                    c += 4;
                    MaterialParamValue::Int(v)
                }
                0x05 => {
                    let v = rd32(bytes, c)?;
                    c += 4;
                    MaterialParamValue::Texture(v)
                }
                _ => return Err(fmt_err("unreachable material type code")),
            };
            params.push(MaterialParam { name, desc: None, value });
        }

        // trailing bytes are zero padding; ignored
        Ok(Material { shader, name: None, params })
    }

    /// Parses the DynamicDataStruct dictionary encoding (storage_type 0):
    /// a `material_info` var holding `shader`, `properties` and `name`.
    pub fn from_dict(vars: &[PackedData]) -> Result<Self> {
        let info = vars
            .iter()
            .find(|v| v.name.as_deref() == Some("material_info"))
            .ok_or_else(|| fmt_err("material body has no material_info var"))?;
        let children = match &info.value {
            PackedDataValue::PackedData(children) => children,
            _ => return Err(fmt_err("material_info is not a nested dictionary")),
        };

        let mut shader = String::new();
        let mut name = None;
        let mut params = Vec::new();
        for c in children {
            match c.name.as_deref() {
                Some("shader") => {
                    if let PackedDataValue::Str(s) = &c.value {
                        shader = s.clone();
                    }
                }
                Some("name") => {
                    if let PackedDataValue::Str(s) = &c.value {
                        name = Some(s.clone());
                    }
                }
                Some("properties") => {
                    if let PackedDataValue::PackedDataArray(list) = &c.value {
                        for entries in list {
                            if let Some(param) = dict_prop(entries) {
                                params.push(param);
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        Ok(Material { shader, name, params })
    }
}

/// Flattens one property entry (a var list holding name/desc/type/value(s)).
fn dict_prop(entries: &[PackedData]) -> Option<MaterialParam> {
    let mut name = None;
    let mut desc = None;
    let mut ty = None;
    let mut value = None;
    let mut rgba = [None; 4];

    for e in entries {
        match e.name.as_deref() {
            Some("name") => {
                if let PackedDataValue::Str(s) = &e.value {
                    name = Some(s.clone());
                }
            }
            Some("desc") => {
                if let PackedDataValue::Str(s) = &e.value {
                    desc = Some(s.clone());
                }
            }
            Some("type") => {
                if let PackedDataValue::Int32(i) = &e.value {
                    ty = Some(*i);
                }
            }
            Some("value") => value = Some(&e.value),
            Some("value_x") => {
                if let PackedDataValue::Float32(f) = &e.value {
                    rgba[0] = Some(*f);
                }
            }
            Some("value_y") => {
                if let PackedDataValue::Float32(f) = &e.value {
                    rgba[1] = Some(*f);
                }
            }
            Some("value_z") => {
                if let PackedDataValue::Float32(f) = &e.value {
                    rgba[2] = Some(*f);
                }
            }
            Some("value_w") => {
                if let PackedDataValue::Float32(f) = &e.value {
                    rgba[3] = Some(*f);
                }
            }
            _ => {}
        }
    }

    let value = match ty? {
        // scalar float
        0 => match value? {
            PackedDataValue::Float32(f) => MaterialParamValue::Float(*f),
            PackedDataValue::Int32(i) => MaterialParamValue::Int(*i as u32),
            _ => return None,
        },
        // color
        3 => MaterialParamValue::Color([
            rgba[0]?,
            rgba[1]?,
            rgba[2]?,
            rgba[3]?,
        ]),
        // texture resource id
        6 => match value? {
            PackedDataValue::Int32(i) => MaterialParamValue::Texture(*i as u32),
            _ => return None,
        },
        // unhandled dictionary property type
        _ => return None,
    };

    Some(MaterialParam { name: name?, desc, value })
}
