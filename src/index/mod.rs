use anyhow::Result;
use std::io::{Read, Seek};

use crate::asset::{AssetReader, AssetType};
use crate::asset::{ASSET_TYPE_CHAR_MESH, ASSET_TYPE_PCAUTH};
use crate::errors::AssetErrors;

pub mod node;
pub use node::{IndexNode, IndexType, KeyNode};

/// A structure storing the offset containing a game asset
#[derive(Debug, Clone, PartialEq)]
pub struct IndexBookmark {
    pub resource_id: Option<u32>,
    pub kind: IndexType,
    pub name: Option<String>,
    pub char_name: Option<String>,
    pub asset_type: AssetType,
    pub prev: u32,
    pub next: u32,
    pub record_ofs: u32,
    pub data_ofs: u32,
    pub entry: KeyNode,
}

/// A structure representing an asset index file
#[derive(Debug, Clone)]
pub struct IdxFile {
    pub first_index_ofs: u32,
    pub tail_ofs: u32,
    pub begin: IndexNode,
    pub end: IndexNode,
    pub bookmarks: Vec<IndexBookmark>,
}

impl IdxFile {
    pub fn read<T: Read + Seek>(reader: T) -> Result<Self> {
        let mut r = AssetReader::new(reader);

        let first_index_ofs = r.u32()?;
        let tail_ofs = r.u32()?;

        let index_count = r.u32()?;

        let mut index_nodes = vec![];
        for _ in 0..index_count {
            let record_ofs = r.u32()?;
            let kind = match r.u32()? {
                0 => IndexType::Nil,
                1 => IndexType::Pair,
                2 => IndexType::Begin,
                3 => IndexType::End,
                other => {
                    return Err(AssetErrors::FormatError(format!("bad index type {other}")).into());
                }
            };

            let next = r.u32()?;
            let prev = r.u32()?;
            let data_ofs = r.u32()?;

            index_nodes.push(IndexNode {
                kind,
                prev,
                next,
                record_ofs,
                data_ofs,
            });
        }
        let key_count = r.u32()?;

        let mut key_nodes = vec![];
        for _ in 0..key_count {
            let key = r.u16_cstring()?;
            let index_ofs = r.u32()?;
            let version = r.u32()?;
            let data_size = r.u32()?;
            let name = r.u16_cestring()?.trim_end().into();
            let s = r.u16_cestring()?;
            let char_name = match s.as_str() {
                "" => None,
                _ => Some(s),
            };

            key_nodes.push(KeyNode {
                key,
                index_ofs,
                version,
                data_size,
                name,
                char_name,
            });
        }

        let begin = index_nodes
            .iter()
            .position(|e| e.kind == IndexType::Begin)
            .map(|i| index_nodes.swap_remove(i))
            .unwrap();
        index_nodes.sort_by(|a, b| a.record_ofs.cmp(&b.record_ofs));
        let end = index_nodes.pop().unwrap();

        key_nodes.sort_by(|a, b| a.index_ofs.cmp(&b.index_ofs));

        let mut bookmarks = vec![];
        for (i, k) in index_nodes.iter().zip(key_nodes.iter()) {
            let IndexNode {
                kind,
                prev,
                next,
                record_ofs,
                data_ofs,
            } = *i;

            let resource_id = match k.key.rfind(|c| c == '_') {
                Some(pos) => k.key[pos + 1..].parse::<u32>().ok(),
                None => None,
            };

            // TODO: wth is this
            let (name, asset_type): (Option<String>, AssetType) = {
                if ASSET_TYPE_CHAR_MESH == k.name {
                    (k.char_name.clone(), AssetType::Character)
                } else if k.key == ASSET_TYPE_PCAUTH {
                    (Some(k.key.clone()), AssetType::Auth)
                } else {
                    let parts: Vec<&str> = k.name.split("::").collect();
                    let asset_type = AssetType::try_from(parts[0])?;
                    (Some(parts[1].into()), asset_type)
                }
            };

            bookmarks.push(IndexBookmark {
                resource_id,
                kind,
                name,
                asset_type,
                prev,
                next,
                record_ofs,
                data_ofs,
                char_name: k.char_name.clone(),
                entry: k.clone(),
            });
        }

        bookmarks.sort_by(|a, b| a.resource_id.cmp(&b.resource_id));

        Ok(Self {
            first_index_ofs,
            tail_ofs,
            begin,
            end,
            bookmarks,
        })
    }

    /// Retrieves a list of bookmarks by their asset type
    pub fn filter_by_type(&self, asset_type: AssetType) -> Vec<IndexBookmark> {
        self.bookmarks
            .iter()
            .filter(|b| b.asset_type == asset_type)
            .map(|b| b.clone())
            .collect()
    }

    /// Retrieves an index bookmark by its resource id
    pub fn get_by_resource_id(&self, resource_id: u32) -> Option<IndexBookmark> {
        match self
            .bookmarks
            .binary_search_by(|b| b.resource_id.cmp(&Some(resource_id)))
        {
            Ok(pos) => Some(self.bookmarks[pos].clone()),
            Err(_) => None,
        }
    }
}
