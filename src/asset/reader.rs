use byteorder::{LittleEndian, ReadBytesExt};
use std::io::{Read, Seek, SeekFrom};
use anyhow::Result;
use encoding_rs::WINDOWS_1252;

use crate::errors::AssetErrors;


pub struct AssetReader<T: Read + Seek> {
    src: T,
}

impl<T: Read + Seek> AssetReader<T> {
    pub fn new(src: T) -> Self {
        Self { src }
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.src.read_u8()?)
    }

    pub fn u16(&mut self) -> Result<u16> {
        Ok(self.src.read_u16::<LittleEndian>()?)
    }

    pub fn u32(&mut self) -> Result<u32> {
        Ok(self.src.read_u32::<LittleEndian>()?)
    }

    pub fn bytes(&mut self, n: usize) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; n];
        self.src.read_exact(&mut buf)?;
        Ok(buf)
    }

    pub fn position(&mut self) -> Result<u64> {
        Ok(self.src.stream_position()?)
    }

    pub fn skip(&mut self, n: u64) -> Result<()> {
        self.src.seek(SeekFrom::Current(n as i64))?;
        Ok(())
    }

    pub fn tag(&mut self, expected: &[u8]) -> Result<()> {
        let got = self.bytes(expected.len())?;
        if got != expected {
            return Err(AssetErrors::FormatError(format!(
                "tag mismatch: expected {:?}, got {:?}",
                std::str::from_utf8(expected),
                String::from_utf8_lossy(&got),
            ))
            .into());
        }

        Ok(())
    }

    // u8 length + latin-1 string
    pub fn u8_estring(&mut self) -> Result<String> {
        let len = self.u8()? as usize;
        let mut buf = vec![0u8; len];
        self.src.read_exact(&mut buf)?;
        let (value, _, _) = WINDOWS_1252.decode(&buf[..len]);
        Ok(value.into_owned())
    }

    // u16 length + utf-8 c-string
    pub fn u16_cstring(&mut self) -> Result<String> {
        let len = self.u16()? as usize;
        let mut buf = vec![0u8; len + 1]; // include C-string NUL terminator
        self.src.read_exact(&mut buf)?;
        Ok(String::from_utf8_lossy(&buf[..len]).into_owned())
    }

    // u16 length + latin-1 c-string
    pub fn u16_cestring(&mut self) -> Result<String> {
        let len = self.u16()? as usize;
        let mut buf = vec![0u8; len + 1]; // include C-string NUL terminator
        self.src.read_exact(&mut buf)?;
        let (value, _, _) = WINDOWS_1252.decode(&buf[..len]);
        Ok(value.into_owned())
    }

    pub fn u16_string(&mut self) -> Result<String> {
        let len = self.u16()? as usize;
        let mut buf = vec![0u8; len + 1]; // include C-string NUL terminator
        self.src.read_exact(&mut buf)?;
        let (value, _, _) = WINDOWS_1252.decode(&buf[..len]);
        Ok(value.into_owned())
    }

    // TODO: verificar
    pub fn u16_string_lossy(&mut self) -> Result<String> {
        let len = self.u16()? as usize;
        let mut buf = vec![0u8; len + 1];
        self.src.read_exact(&mut buf)?;
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    // u32 length + latin-1 string
    pub fn u32_estring(&mut self) -> Result<String> {
        let len = self.u32()? as usize;
        let mut buf = vec![0u8; len];
        self.src.read_exact(&mut buf)?;
        let (value, _, _) = WINDOWS_1252.decode(&buf[..len]);
        Ok(value.into_owned())
    }

    pub fn u32_string(&mut self) -> Result<String> {
        let len = self.u32()? as usize;
        let mut buf = vec![0u8; len];
        self.src.read_exact(&mut buf)?;
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }
}
