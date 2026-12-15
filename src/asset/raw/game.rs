use anyhow::Result;
use std::io::{Read, Seek, SeekFrom, Cursor};

use crate::asset::{ AssetType, AssetReader, TAG_PAIR, TAG_PAIR_END };
use crate::index::IndexBookmark;
use super::raw::{RawAsset, RawAssetBody};

/// An intermediate representation of an asset.
#[derive(Debug, Clone)]
pub struct GameAsset {
    pub version: u32,
    pub key_md5: [u8; 16],
    pub key: String,
    pub name: String,
    pub info: String,
    pub data_size: usize,
    pub data_md5: [u8; 16],
    pub data: Vec<u8>,
    pub asset_type: AssetType,
}

impl GameAsset {
    /// Returns an asset pointed by a bookmark.
    pub fn read<T: Read + Seek>(mut reader: T, bookmark: &IndexBookmark) -> Result<Self> {
        let data_ofs = bookmark.data_ofs as u64;
        reader.seek(SeekFrom::Start(data_ofs))?;
        let mut r = AssetReader::new(reader);
        r.tag(TAG_PAIR)?;
        let version = r.u32()?;
        let key_len = r.u8()? as usize;
        let key_md5: [u8; 16] = r.bytes(16)?.try_into().unwrap();
        let key = String::from_utf8_lossy(&r.bytes(key_len)?).into_owned();
        let name = r.u8_estring()?.trim_end().into();
        let info = r.u32_string()?.trim_end().into();
        let data_size = r.u32()? as usize;
        let data_md5 = r.bytes(16)?.try_into().unwrap();
        let data = r.bytes(data_size)?;
        r.tag(TAG_PAIR_END)?;

        Ok(Self {
            version,
            key_md5,
            key,
            name,
            info,
            data_size,
            data_md5,
            data,
            asset_type: bookmark.asset_type,
        })
    }

    /// Extracts the binary contents of an asset into generic representation.
    pub fn decode(&self) -> Result<RawAsset> {
        let mut cursor = Cursor::new(&self.data);
        let mut r = AssetReader::new(&mut cursor);
        let magic = r.u32()?;
        let resource_id = r.u32()?;
        let version = r.u32()?;
        let name = r.u32_estring()?.trim_end().into();
        let info = r.u32_estring()?.trim_end().into();
        let storage_type = r.u32()?;

        r.skip(12)?;
        let body = RawAssetBody::decode(storage_type, &self.data[r.position()? as usize..])?;

        Ok(RawAsset {
            magic,
            resource_id,
            version,
            name,
            info,
            storage_type,
            body,
            asset_type: self.asset_type,
        })
    }
}
