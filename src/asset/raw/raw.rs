use crate::asset::{AssetType, AssetErrors};
use anyhow::Result;
use super::data::PackedData;

/// The payload body that follows the raw-asset header.
#[derive(Debug, Clone)]
pub enum RawAssetBody {
    /// Raw type-specific bytes (mesh geometry, texture header + DDS, ...).
    /// Present when storage_type is 1 or 3.
    Bytes(Vec<u8>),
    /// A DynamicDataStruct dictionary of packed-data vars (sound/music
    /// assets carry `filename` and `file_in_buffer` here). Present when
    /// storage_type is 0 or 2.
    PackedData(Vec<PackedData>),
}

impl RawAssetBody {
    /// Returns the binary content as a bytes chunk.
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            RawAssetBody::Bytes(bytes) => Some(bytes),
            _ => None,
        }
    }

    /// Returns the asset content as packed data.
    pub fn as_vars(&self) -> Option<&[PackedData]> {
        match self {
            RawAssetBody::PackedData(vars) => Some(vars),
            _ => None,
        }
    }

    /// Decodes a raw-asset body according to its storage_type.
    /// storage_type 0/2 bodies are a packed-data dictionary; 1/3 bodies are
    /// raw resource bytes; anything else is an unknown format.
    pub fn decode(storage_type: u32, data: &[u8]) -> Result<Self> {
        match storage_type {
            0 | 2 => Ok(RawAssetBody::PackedData(super::data::parse_packed_data(data)?)),
            1 | 3 => Ok(RawAssetBody::Bytes(data.to_vec())),
            other => Err(AssetErrors::FormatError(format!(
                "unknown storage_type: {other}"
            )).into()),
        }
    }
}

/// A generic representation of the binary contents in an asset.
#[derive(Debug, Clone)]
pub struct RawAsset {
    pub magic: u32,
    pub resource_id: u32,
    pub version: u32,
    pub name: String,
    pub info: String,
    pub storage_type: u32,
    pub body: RawAssetBody,
    pub asset_type: AssetType,
}


impl RawAsset {
    /// Moves a var out of the body by name. Entries with no name (id-keyed)
    /// are never matched. Returns `None` when the body holds raw bytes
    /// instead of vars. Requires `&mut self` since removing shifts entries.
    pub fn take_var(&mut self, name: &str) -> Option<PackedData> {
        match &mut self.body {
            RawAssetBody::PackedData(vars) => {
                let i = vars.iter().position(|v| v.name.as_deref() == Some(name))?;
                Some(vars.remove(i))
            }
            _ => None,
        }
    }

    /// Moves a var out of the body by id, for entries that carry no name.
    /// Returns `None` when the body holds raw bytes instead of vars.
    pub fn take_var_by_id(&mut self, id: u32) -> Option<PackedData> {
        match &mut self.body {
            RawAssetBody::PackedData(vars) => {
                let i = vars.iter().position(|v| v.id == Some(id))?;
                Some(vars.remove(i))
            }
            _ => None,
        }
    }
}
