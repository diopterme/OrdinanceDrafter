//! HWPX 봉투(zip) 풀기·묶기. `docs/hwpx-output.md` 5절.

use std::io::{Cursor, Read, Write};

use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

use crate::Error;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub data: Vec<u8>,
    pub stored: bool,
}

pub fn read(bytes: &[u8]) -> Result<Vec<Entry>, Error> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| Error::NotHwpx)?;
    let mut out = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| Error::Broken(e.to_string()))?;
        if f.encrypted() {
            return Err(Error::Encrypted);
        }
        let mut data = Vec::new();
        f.read_to_end(&mut data)
            .map_err(|e| Error::Broken(e.to_string()))?;
        out.push(Entry {
            name: f.name().to_string(),
            stored: f.compression() == CompressionMethod::Stored,
            data,
        });
    }
    if !out.iter().any(|e| e.name == "mimetype")
        || !out.iter().any(|e| e.name == "Contents/header.xml")
    {
        return Err(Error::NotHwpx);
    }
    Ok(out)
}

/// `mimetype`을 맨 앞에 압축 없이, 나머지는 원래 순서·압축 방식대로.
pub fn write(entries: &[Entry]) -> Result<Vec<u8>, Error> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let ordered = entries
        .iter()
        .filter(|e| e.name == "mimetype")
        .chain(entries.iter().filter(|e| e.name != "mimetype"));
    for e in ordered {
        let method = if e.stored || e.name == "mimetype" {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        zip.start_file(
            e.name.as_str(),
            SimpleFileOptions::default().compression_method(method),
        )
        .map_err(|x| Error::Broken(x.to_string()))?;
        zip.write_all(&e.data)
            .map_err(|x| Error::Broken(x.to_string()))?;
    }
    Ok(zip
        .finish()
        .map_err(|x| Error::Broken(x.to_string()))?
        .into_inner())
}

pub fn text(entries: &[Entry], name: &str) -> Option<String> {
    entries
        .iter()
        .find(|e| e.name == name)
        .and_then(|e| String::from_utf8(e.data.clone()).ok())
}

pub fn set_text(entries: &mut [Entry], name: &str, s: String) {
    if let Some(e) = entries.iter_mut().find(|e| e.name == name) {
        e.data = s.into_bytes();
    }
}
