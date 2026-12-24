//! The container every compiled Source 2 file uses: a short header and a table of named blocks.
use crate::bytes::{array, size_at, u16_at};
use crate::error::{Result, Source2Error};

#[derive(Debug, Clone)]
pub struct ResourceBlock {
    pub name: String,
    /// From the start of the file.
    pub offset: usize,
    pub size: usize,
}

#[derive(Debug, Clone)]
pub struct Resource {
    pub data: Vec<u8>,
    pub blocks: Vec<ResourceBlock>,
}

const HEADER_VERSION: u16 = 12;
const TABLE_ENTRY: usize = 12;

impl Resource {
    pub fn parse(data: Vec<u8>) -> Result<Self> {
        let bad = |m: &str| Source2Error::Resource(m.into());
        let version = u16_at(&data, 4).ok_or_else(|| bad("shorter than its header"))?;
        if version != HEADER_VERSION {
            return Err(Source2Error::Resource(format!("header version {version}")));
        }
        let table = size_at(&data, 8).and_then(|o| o.checked_add(8)).ok_or_else(|| bad("no block table"))?;
        let count = size_at(&data, 12).ok_or_else(|| bad("no block table"))?;
        if count > data.len().saturating_sub(table) / TABLE_ENTRY {
            return Err(bad("block table does not fit the file"));
        }
        let mut blocks = Vec::with_capacity(count);
        for i in 0..count {
            let at = table + i * TABLE_ENTRY;
            let read = || {
                let name: [u8; 4] = array(&data, at)?;
                let offset = size_at(&data, at + 4)?.checked_add(at + 4)?;
                let size = size_at(&data, at + 8)?;
                (offset.checked_add(size)? <= data.len()).then(|| ResourceBlock { name: String::from_utf8_lossy(&name).into_owned(), offset, size })
            };
            blocks.push(read().ok_or_else(|| Source2Error::Resource(format!("block {i} leaves the file")))?);
        }
        Ok(Self { data, blocks })
    }

    /// The first block with this name.
    pub fn block(&self, name: &str) -> Option<&ResourceBlock> {
        self.blocks.iter().find(|b| b.name == name)
    }

    pub fn block_bytes(&self, name: &str) -> Option<&[u8]> {
        self.bytes_of(self.block(name)?)
    }

    pub(crate) fn bytes_of(&self, block: &ResourceBlock) -> Option<&[u8]> {
        crate::bytes::slice(&self.data, block.offset, block.size)
    }

    /// The main key-values of the file.
    pub(crate) fn kv(&self, name: &str) -> Result<crate::kv3::KvValue> {
        crate::kv3::parse(self.block_bytes(name).ok_or_else(|| Source2Error::Resource(format!("no {name} block")))?)
    }
}
