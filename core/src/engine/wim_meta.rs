//! Read a WIM image table without shelling out.
//!
//! Both external paths fail on an ordinary Windows install: `wimlib-imagex` does not ship with
//! Windows, and `dism.exe` carries a `requireAdministrator` manifest, so even the read-only
//! `/Get-WimInfo` exits with 740 unless the whole app is elevated. The same table lives inside the
//! file itself: a fixed 208-byte header points at an XML resource holding `<IMAGE>` entries.

use crate::engine::wim_manager::{WimImage, WimImageInfo};
use regex::Regex;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

const HEADER_SIZE: usize = 208;
/// The XML resource is the third resource entry of the header: 48 bytes of fixed fields, then
/// offset table, XML, boot metadata, integrity table and reserved space.
const XML_ENTRY_OFFSET: usize = 72;
/// Size and offset are stored in the low 56 bits; the top byte of `size` carries the flags.
const SIZE_MASK: u64 = 0x00FF_FFFF_FFFF_FFFF;

/// Read the image table of `wim_path`.
pub fn read(wim_path: &str) -> Result<WimImageInfo, String> {
    let mut file =
        File::open(wim_path).map_err(|e| format!("cannot open WIM {wim_path:?}: {e}"))?;

    let mut header = [0u8; HEADER_SIZE];
    file.read_exact(&mut header)
        .map_err(|e| format!("cannot read the WIM header of {wim_path:?}: {e}"))?;
    if &header[0..8] != b"MSWIM\0\0\0" {
        return Err(format!("not a WIM file (bad magic): {wim_path:?}"));
    }
    let image_count = u32::from_le_bytes(header[44..48].try_into().unwrap());

    let entry = &header[XML_ENTRY_OFFSET..XML_ENTRY_OFFSET + 24];
    let packed = u64::from_le_bytes(entry[0..8].try_into().unwrap());
    let stored_offset = u64::from_le_bytes(entry[8..16].try_into().unwrap());
    let original_size = u64::from_le_bytes(entry[16..24].try_into().unwrap());
    let stored_size = packed & SIZE_MASK;
    let flag_says_compressed = packed >> 56 != 0;

    // Windows writers set the compressed bit on the XML resource but store the text verbatim:
    // in every retail WIM checked the stored size equals the original size. Only a smaller stored
    // size means the XML is really compressed, and that needs the WIM's own decompressor.
    let stored_verbatim = stored_size == original_size;
    if flag_says_compressed && !stored_verbatim {
        return Err(format!(
            "the XML resource of {wim_path:?} is compressed (stored {stored_size} B, \
             original {original_size} B); this reader only handles a verbatim XML resource"
        ));
    }
    if stored_offset + stored_size > file_len(&file) {
        return Err(format!(
            "the XML resource of {wim_path:?} points past the end of the file \
             (offset {stored_offset}, size {stored_size})"
        ));
    }

    let xml = read_at(&mut file, stored_offset, stored_size as usize)?;
    let text = decode(&xml).ok_or_else(|| {
        format!("the XML resource of {wim_path:?} is not readable UTF-8/UTF-16LE text")
    })?;
    let text = match text.find("</WIM>") {
        Some(end) => &text[..end + "</WIM>".len()],
        None => text.as_str(),
    };

    let mut info = parse_xml(text);
    info.image_count = Some(image_count);
    if info.images.is_empty() {
        return Err(format!(
            "the XML resource of {wim_path:?} lists no images (header says {image_count})"
        ));
    }
    // The convenience fields mirror the first image, exactly like the retired `wimlib` parser.
    if let Some(image) = info.images.first() {
        info.version = image.build.as_ref().map(|build| format!("10.0.{build}"));
        info.arch = image.arch.clone();
        info.lang = image.lang.clone();
        info.build = image.build.clone();
        info.name = image.name.clone();
    }
    Ok(info)
}

fn file_len(file: &File) -> u64 {
    file.metadata().map(|meta| meta.len()).unwrap_or(0)
}

fn read_at(file: &mut File, offset: u64, len: usize) -> Result<Vec<u8>, String> {
    file.seek(SeekFrom::Start(offset))
        .map_err(|e| format!("cannot seek to the XML resource: {e}"))?;
    let mut buf = vec![0u8; len];
    file.read_exact(&mut buf)
        .map_err(|e| format!("cannot read the XML resource: {e}"))?;
    Ok(buf)
}

/// WIM XML is UTF-16LE from every Windows writer; wimlib may write UTF-8. Accept both.
fn decode(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return Some(decode_utf16le(&bytes[2..]));
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        if text.contains("<WIM") {
            return Some(text.to_string());
        }
    }
    let text = decode_utf16le(bytes);
    text.contains("<WIM").then_some(text)
}

// `slice::as_chunks` is still unstable, so the fixed-size split stays on `chunks_exact`.
#[allow(clippy::chunks_exact_to_as_chunks)]
fn decode_utf16le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

fn parse_xml(text: &str) -> WimImageInfo {
    let mut info = WimImageInfo {
        image_count: None,
        images: Vec::new(),
        version: None,
        arch: None,
        lang: None,
        build: None,
        name: None,
    };

    let block = Regex::new(r"(?s)<IMAGE\b([^>]*)>(.*?)</IMAGE>").unwrap();
    let index_attr = Regex::new(r#"INDEX\s*=\s*"(\d+)""#).unwrap();

    for capture in block.captures_iter(text) {
        let attrs = capture.get(1).map(|m| m.as_str()).unwrap_or("");
        let body = capture.get(2).map(|m| m.as_str()).unwrap_or("");
        info.images.push(WimImage {
            index: index_attr
                .captures(attrs)
                .and_then(|c| c.get(1))
                .and_then(|m| m.as_str().parse().ok()),
            name: tag(body, "NAME"),
            arch: tag(body, "ARCH"),
            build: tag(body, "BUILD"),
            lang: tag(body, "LANGUAGE"),
        });
    }
    info
}

/// First `<TAG>value</TAG>` inside `body`, trimmed.
fn tag(body: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = body.find(&open)? + open.len();
    let end = body[start..].find(&close)? + start;
    let value = body[start..end].trim();
    (!value.is_empty()).then(|| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect()
    }

    /// Build a minimal WIM: 208-byte header with an uncompressed XML resource behind it.
    fn write_fake_wim(path: &PathBuf, images: &[(&str, &str)], arch: &str, build: &str) {
        let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-16\"?><WIM>");
        for (index, name) in images {
            xml.push_str(&format!(
                "<IMAGE INDEX=\"{index}\"><NAME>{name}</NAME><ARCH>{arch}</ARCH>\
                 <LANGUAGE>en-US</LANGUAGE><VERSION><BUILD>{build}</BUILD></VERSION></IMAGE>"
            ));
        }
        xml.push_str("</WIM>");
        let xml_bytes: Vec<u8> = utf16(&xml);

        let mut header = vec![0u8; HEADER_SIZE];
        header[0..8].copy_from_slice(b"MSWIM\0\0\0");
        header[12..16].copy_from_slice(&0x010D00u32.to_le_bytes());
        header[44..48].copy_from_slice(&(images.len() as u32).to_le_bytes());
        let entry = &mut header[XML_ENTRY_OFFSET..XML_ENTRY_OFFSET + 24];
        entry[0..8].copy_from_slice(&(xml_bytes.len() as u64).to_le_bytes());
        entry[8..16].copy_from_slice(&(HEADER_SIZE as u64).to_le_bytes());
        entry[16..24].copy_from_slice(&(xml_bytes.len() as u64).to_le_bytes());

        let mut file = File::create(path).unwrap();
        file.write_all(&header).unwrap();
        file.write_all(&xml_bytes).unwrap();
    }

    #[test]
    fn reads_the_image_table_from_the_header_pointer() {
        let path = crate::engine::scratch::root("wim-meta").join("fake.wim");
        write_fake_wim(
            &path,
            &[
                ("1", "Microsoft Windows PE (x64)"),
                ("2", "Microsoft Windows Setup (x64)"),
            ],
            "0x9",
            "26100",
        );

        let info = read(&path.to_string_lossy()).expect("the fake WIM must parse");
        assert_eq!(info.image_count, Some(2));
        assert_eq!(info.images.len(), 2);
        assert_eq!(info.images[0].index, Some(1));
        assert_eq!(
            info.images[0].name.as_deref(),
            Some("Microsoft Windows PE (x64)")
        );
        assert_eq!(info.images[1].index, Some(2));
        assert_eq!(info.arch.as_deref(), Some("0x9"));
        assert_eq!(info.build.as_deref(), Some("26100"));
        assert_eq!(info.version.as_deref(), Some("10.0.26100"));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn rejects_a_file_that_is_not_a_wim() {
        let path = crate::engine::scratch::root("wim-meta").join("not-a-wim.bin");
        std::fs::write(&path, vec![0u8; HEADER_SIZE]).unwrap();
        let error = read(&path.to_string_lossy()).expect_err("zero magic must be rejected");
        assert!(error.contains("bad magic"), "{error}");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn refuses_a_really_compressed_xml_resource_instead_of_guessing() {
        let path = crate::engine::scratch::root("wim-meta").join("compressed-xml.wim");
        let mut header = vec![0u8; HEADER_SIZE];
        header[0..8].copy_from_slice(b"MSWIM\0\0\0");
        header[44..48].copy_from_slice(&1u32.to_le_bytes());
        let entry = &mut header[XML_ENTRY_OFFSET..XML_ENTRY_OFFSET + 24];
        // top byte 2 = compressed, stored size 100 B against an original of 6720 B.
        entry[0..8].copy_from_slice(&((2u64 << 56) | 100).to_le_bytes());
        entry[8..16].copy_from_slice(&(HEADER_SIZE as u64).to_le_bytes());
        entry[16..24].copy_from_slice(&6720u64.to_le_bytes());
        let mut bytes = header;
        bytes.extend(std::iter::repeat_n(0u8, 100));
        std::fs::write(&path, bytes).unwrap();

        let error = read(&path.to_string_lossy()).expect_err("compressed XML must be reported");
        assert!(error.contains("compressed"), "{error}");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn reads_the_real_boot_wim_when_one_is_configured() {
        // Either an extracted media directory (`BANAPE_TEST_SOURCE/<sources>/boot.wim`) or a
        // single file (`BANAPE_TEST_BOOT_WIM`), because both shapes show up on this machine.
        let boot_wim = if let Ok(file) = std::env::var("BANAPE_TEST_BOOT_WIM") {
            PathBuf::from(file)
        } else if let Ok(source) = std::env::var("BANAPE_TEST_SOURCE") {
            PathBuf::from(source).join("sources").join("boot.wim")
        } else {
            // SKIP: no media configured on this host. Not a pass.
            eprintln!(
                "SKIP: no BANAPE_TEST_SOURCE / BANAPE_TEST_BOOT_WIM, no real boot.wim to read"
            );
            return;
        };

        let info = read(&boot_wim.to_string_lossy()).expect("the real boot.wim must parse");
        eprintln!("{boot_wim:?} -> {info:?}");
        assert!(info.image_count.unwrap_or(0) >= 1, "{info:?}");
        assert!(
            info.name.as_deref().unwrap_or("").contains("Windows"),
            "{info:?}"
        );
    }
}
