use anyhow::Result;
use std::io::{Read, Seek, Cursor};

use crate::asset::AssetReader;
use crate::errors::AssetErrors;

pub const PDATA_TYPE_I32: u8 = 0x00;
pub const PDATA_TYPE_F32: u8 = 0x01;
pub const PDATA_TYPE_STR: u8 = 0x02;
pub const PDATA_TYPE_PTR: u8 = 0x03;
pub const PDATA_TYPE_BLOB: u8 = 0x04;
pub const PDATA_TYPE_I32ARRAY: u8 = 0x05;
pub const PDATA_TYPE_STRARRAY: u8 = 0x06;
pub const PDATA_TYPE_F32ARRAY: u8 = 0x07;
pub const PDATA_TYPE_PDATA: u8 = 0x08;
pub const PDATA_TYPE_PDATAARRAY: u8 = 0x09;
pub const PDATA_TYPE_I16: u8 = 0x0a;
pub const PDATA_TYPE_I16ARRAY: u8 = 0x0b;
pub const PDATA_TYPE_BOOLARRAY: u8 = 0x0c;
pub const PDATA_TYPE_F64: u8 = 0x0d;
pub const PDATA_TYPE_F64ARRAY: u8 = 0x0e;
pub const PDATA_TYPE_BOOL: u8 = 0x0f;

/// A wrapper containing a value within a packed data entry.
#[derive(Debug, Clone)]
pub enum PackedDataValue {
    Int32(i32),
    Float32(f32),
    Str(String),
    Ptr(u32),
    Blob(Vec<u8>),
    Int32Array(Vec<i32>),
    StrArray(Vec<String>),
    Float32Array(Vec<f32>),
    PackedData(Vec<PackedData>),
    PackedDataArray(Vec<Vec<PackedData>>),
    Int16(i16),
    Int16Array(Vec<i16>),
    BoolArray(Vec<bool>),
    Float64(f64),
    Float64Array(Vec<f64>),
    Bool(bool),
}

/// A struct representing an entry in a packed data section.
#[derive(Debug, Clone)]
pub struct PackedData {
    pub name: Option<String>,
    pub id: Option<u32>,
    pub kind: u8,
    pub value: PackedDataValue,
}

impl PackedData {
    pub fn as_i32(&self) -> Option<i32> {
        match &self.value {
            PackedDataValue::Int32(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_f32(&self) -> Option<f32> {
        match &self.value {
            PackedDataValue::Float32(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match &self.value {
            PackedDataValue::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_ptr(&self) -> Option<u32> {
        match &self.value {
            PackedDataValue::Ptr(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_blob(&self) -> Option<&[u8]> {
        match &self.value {
            PackedDataValue::Blob(b) => Some(b),
            _ => None,
        }
    }

    pub fn as_i32_array(&self) -> Option<&[i32]> {
        match &self.value {
            PackedDataValue::Int32Array(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_str_array(&self) -> Option<&[String]> {
        match &self.value {
            PackedDataValue::StrArray(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_f32_array(&self) -> Option<&[f32]> {
        match &self.value {
            PackedDataValue::Float32Array(v) => Some(v),
            _ => None,
        }
    }
    pub fn as_pdata(&self) -> Option<&[PackedData]> {
        match &self.value {
            PackedDataValue::PackedData(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_pdata_array(&self) -> Option<&[Vec<PackedData>]> {
        match &self.value {
            PackedDataValue::PackedDataArray(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_i16(&self) -> Option<i16> {
        match &self.value {
            PackedDataValue::Int16(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_i16_array(&self) -> Option<&[i16]> {
        match &self.value {
            PackedDataValue::Int16Array(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_bool_array(&self) -> Option<&[bool]> {
        match &self.value {
            PackedDataValue::BoolArray(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match &self.value {
            PackedDataValue::Float64(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_f64_array(&self) -> Option<&[f64]> {
        match &self.value {
            PackedDataValue::Float64Array(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match &self.value {
            PackedDataValue::Bool(v) => Some(*v),
            _ => None,
        }
    }
}

// TODO: decode into utf-8
fn read_packed_string<T: Read + Seek>(r: &mut AssetReader<T>) -> Result<(String, usize)> {
    let n = r.u32()? as usize;
    let s = String::from_utf8_lossy(&r.bytes(n)?).into_owned();
    Ok((s, 4 + n))
}

/// Parses the contents inside a buffer into a list of entries.
pub fn parse_packed_data(buf: &[u8]) -> Result<Vec<PackedData>> {
    let cursor = Cursor::new(buf);
    let mut r = AssetReader::new(cursor);
    let mut values = Vec::new();

    while r.position()? < buf.len() as u64 {
        let key_len = r.u32()? as usize;
        let (name, id) = if key_len == 0 {
            (None, Some(r.u32()?))
        } else {
            let raw = r.bytes(key_len)?;
            (Some(String::from_utf8_lossy(&raw).into_owned()), None)
        };
        let kind = r.u8()?;
        let value = match kind {
            PDATA_TYPE_I32 => PackedDataValue::Int32(r.u32()? as i32),
            PDATA_TYPE_F32 => PackedDataValue::Float32(f32::from_bits(r.u32()?)),
            PDATA_TYPE_STR => PackedDataValue::Str(read_packed_string(&mut r)?.0),
            PDATA_TYPE_PTR => PackedDataValue::Ptr(r.u32()?),
            PDATA_TYPE_BLOB => {
                let n = r.u32()? as usize;
                PackedDataValue::Blob(r.bytes(n)?)
            }
            PDATA_TYPE_I32ARRAY => {
                let n = r.u32()? as usize;
                let mut v = Vec::with_capacity(n);
                for _ in 0..n {
                    v.push(r.u32()? as i32);
                }
                PackedDataValue::Int32Array(v)
            }
            PDATA_TYPE_STRARRAY => {
                let n = r.u32()? as usize;
                let mut v = Vec::with_capacity(n);
                for _ in 0..n {
                    v.push(read_packed_string(&mut r)?.0);
                }
                PackedDataValue::StrArray(v)
            }
            PDATA_TYPE_F32ARRAY => {
                let n = r.u32()? as usize;
                let mut v = Vec::with_capacity(n);
                for _ in 0..n {
                    v.push(f32::from_bits(r.u32()?));
                }
                PackedDataValue::Float32Array(v)
            }
            PDATA_TYPE_PDATA => {
                let n = r.u32()? as usize;
                PackedDataValue::PackedData(parse_packed_data(&r.bytes(n)?)?)
            }
            PDATA_TYPE_PDATAARRAY => {
                let n = r.u32()? as usize;
                let mut v = Vec::with_capacity(n);
                for _ in 0..n {
                    let m = r.u32()? as usize;
                    v.push(parse_packed_data(&r.bytes(m)?)?);
                }
                PackedDataValue::PackedDataArray(v)
            }
            PDATA_TYPE_I16 => PackedDataValue::Int16(r.u16()? as i16),
            PDATA_TYPE_I16ARRAY => {
                let n = r.u32()? as usize;
                let mut v = Vec::with_capacity(n);
                for _ in 0..n {
                    v.push(r.u16()? as i16);
                    // :/
                    r.skip(2)?;
                }
                PackedDataValue::Int16Array(v)
            }
            PDATA_TYPE_BOOLARRAY => {
                let n = r.u32()? as usize;
                let bits = r.bytes((n + 7) / 8)?;
                PackedDataValue::BoolArray(
                    (0..n).map(|i| bits[i / 8] & (1 << (i % 8)) != 0).collect(),
                )
            }
            PDATA_TYPE_F64 => {
                let raw = r.bytes(8)?;
                PackedDataValue::Float64(f64::from_bits(u64::from_le_bytes(
                    raw.try_into().unwrap(),
                )))
            }
            PDATA_TYPE_F64ARRAY => {
                let n = r.u32()? as usize;
                let mut v = Vec::with_capacity(n);
                for _ in 0..n {
                    let raw = r.bytes(8)?;
                    v.push(f64::from_bits(u64::from_le_bytes(raw.try_into().unwrap())));
                }
                PackedDataValue::Float64Array(v)
            }
            PDATA_TYPE_BOOL => PackedDataValue::Bool(r.u16()? != 0),
            other => {
                return Err(
                    AssetErrors::FormatError(format!("unknown packed data type: {other}")).into(),
                );
            }
        };

        values.push(PackedData {
            name,
            id,
            kind,
            value,
        });
    }

    Ok(values)
}
