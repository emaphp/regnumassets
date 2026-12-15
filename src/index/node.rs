#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum IndexType {
    Nil = 0, // "NIL" — erased node
    Pair = 1,
    Begin = 2,
    End = 3,
    Invalid = 4,
}

/// A structure representing a node in the index file header
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexNode {
    pub kind: IndexType,
    pub prev: u32,
    pub next: u32,
    pub record_ofs: u32,
    pub data_ofs: u32,
}

/// A structure representing a node in the index file body
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyNode {
    pub key: String,
    pub index_ofs: u32,
    pub version: u32,
    pub data_size: u32,
    pub name: String,
    pub char_name: Option<String>,
}
