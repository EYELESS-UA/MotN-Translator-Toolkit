//! Конвертація KTEX (.tex) <-> DDS (DXT5).

use std::{fs, path::Path};

use crate::R;

const KTEX_HEADER: usize = 0x12;
const DDS_HEADER: usize = 0x80;

fn u16le(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([d[o], d[o + 1]])
}

pub fn dds_to_tex(path: &Path) -> R<String> {
    let data = fs::read(path)?;
    if data.len() < DDS_HEADER || &data[0..4] != b"DDS " {
        return Err("Це не DDS-файл".into());
    }
    if &data[0x54..0x58] != b"DXT5" {
        return Err("Підтримується лише DDS у форматі DXT5".into());
    }
    let height = u16le(&data, 0x0C);
    let width = u16le(&data, 0x10);

    // 6 невідомих байтів з <ім'я>.ktex (створюється при TEX -> DDS)
    let ktex_path = path.with_extension("ktex");
    let mut warn = String::new();
    let unk: [u8; 6] = match fs::read(&ktex_path) {
        Ok(b) if b.len() >= 6 => b[..6].try_into()?,
        _ => {
            warn = format!("\nУвага: {} не знайдено, використано нулі", ktex_path.display());
            [0; 6]
        }
    };

    let mut out = Vec::with_capacity(KTEX_HEADER + data.len() - DDS_HEADER);
    out.extend_from_slice(b"KTEX");
    out.extend_from_slice(&[0x00, 0x00, 0x01, 0x02]);
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&unk);
    out.extend_from_slice(&data[DDS_HEADER..]);

    let stem = path.file_stem().unwrap().to_string_lossy();
    let target = path.with_file_name(format!("{stem}.tex_NEW"));
    fs::write(&target, out)?;
    Ok(format!("Готово: {} ({}x{}){warn}", target.display(), width, height))
}

pub fn tex_to_dds(path: &Path) -> R<String> {
    let data = fs::read(path)?;
    if data.len() < KTEX_HEADER || &data[0..4] != b"KTEX" {
        return Err("Це не KTEX-файл".into());
    }
    let width = u16le(&data, 0x08) as u32;
    let height = u16le(&data, 0x0A) as u32;
    let unk = &data[0x0C..KTEX_HEADER];

    // DDS-заголовок DXT5 (128 байтів)
    let mut h = [0u8; DDS_HEADER];
    h[0..4].copy_from_slice(b"DDS ");
    h[0x04..0x08].copy_from_slice(&0x7Cu32.to_le_bytes()); // розмір заголовка
    h[0x08..0x0C].copy_from_slice(&0x1007u32.to_le_bytes()); // flags
    h[0x0C..0x10].copy_from_slice(&height.to_le_bytes());
    h[0x10..0x14].copy_from_slice(&width.to_le_bytes());
    h[0x4C..0x50].copy_from_slice(&0x20u32.to_le_bytes()); // розмір pixel format
    h[0x50..0x54].copy_from_slice(&0x04u32.to_le_bytes()); // FOURCC
    h[0x54..0x58].copy_from_slice(b"DXT5");
    h[0x6C..0x70].copy_from_slice(&0x1000u32.to_le_bytes()); // caps: TEXTURE

    let mut out = Vec::with_capacity(DDS_HEADER + data.len() - KTEX_HEADER);
    out.extend_from_slice(&h);
    out.extend_from_slice(&data[KTEX_HEADER..]);

    let stem = path.file_stem().unwrap().to_string_lossy();
    let dds = path.with_file_name(format!("{stem}.dds"));
    let ktex = path.with_file_name(format!("{stem}.ktex"));
    fs::write(&dds, out)?;
    fs::write(&ktex, unk)?;
    Ok(format!("Готово: {} і {} ({}x{})", dds.display(), ktex.display(), width, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process_file;
    use std::{env, path::PathBuf, process};

    fn tmp(name: &str) -> PathBuf {
        let d = env::temp_dir().join(format!("motn_ktex_{}_{name}", process::id()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// KTEX 8x4 (два DXT5-блоки по 16 байт) з "невідомими" байтами 1..=6.
    fn sample_tex() -> Vec<u8> {
        let mut v = b"KTEX".to_vec();
        v.extend_from_slice(&[0, 0, 1, 2]);
        v.extend_from_slice(&8u16.to_le_bytes());
        v.extend_from_slice(&4u16.to_le_bytes());
        v.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
        v.extend((0..32u8).map(|i| i.wrapping_mul(7)));
        v
    }

    #[test]
    fn tex_dds_tex_roundtrip_is_byte_identical() {
        let d = tmp("rt");
        let tex = d.join("a.tex");
        fs::write(&tex, sample_tex()).unwrap();
        tex_to_dds(&tex).unwrap();

        let dds = fs::read(d.join("a.dds")).unwrap();
        assert_eq!(dds.len(), DDS_HEADER + 32);
        assert_eq!(&dds[..4], b"DDS ");
        assert_eq!(u32::from_le_bytes(dds[0x0C..0x10].try_into().unwrap()), 4); // height
        assert_eq!(u32::from_le_bytes(dds[0x10..0x14].try_into().unwrap()), 8); // width
        assert_eq!(&dds[0x54..0x58], b"DXT5");
        assert_eq!(fs::read(d.join("a.ktex")).unwrap(), [1, 2, 3, 4, 5, 6]);

        dds_to_tex(&d.join("a.dds")).unwrap();
        assert_eq!(fs::read(d.join("a.tex_NEW")).unwrap(), sample_tex());
    }

    #[test]
    fn missing_ktex_uses_zeros_and_warns() {
        let d = tmp("nok");
        let tex = d.join("a.tex");
        fs::write(&tex, sample_tex()).unwrap();
        tex_to_dds(&tex).unwrap();
        fs::remove_file(d.join("a.ktex")).unwrap();

        let msg = dds_to_tex(&d.join("a.dds")).unwrap();
        assert!(msg.contains("Увага"));
        let out = fs::read(d.join("a.tex_NEW")).unwrap();
        assert_eq!(&out[0x0C..0x12], &[0; 6]);
        assert_eq!(&out[..0x0C], &sample_tex()[..0x0C]);
    }

    #[test]
    fn rejects_bad_input() {
        let d = tmp("bad");
        let f = d.join("x.tex");
        fs::write(&f, b"NOPE0000000000000000").unwrap();
        assert!(tex_to_dds(&f).is_err());
        fs::write(&f, b"KTEX").unwrap(); // обрізаний
        assert!(tex_to_dds(&f).is_err());

        let g = d.join("x.dds");
        fs::write(&g, b"DDS short").unwrap();
        assert!(dds_to_tex(&g).is_err());

        // не DXT5
        let tex = d.join("a.tex");
        fs::write(&tex, sample_tex()).unwrap();
        tex_to_dds(&tex).unwrap();
        let mut dds = fs::read(d.join("a.dds")).unwrap();
        dds[0x54..0x58].copy_from_slice(b"DXT1");
        fs::write(d.join("a.dds"), dds).unwrap();
        assert!(dds_to_tex(&d.join("a.dds")).is_err());
    }

    #[test]
    fn dispatch_by_extension_case_insensitive() {
        let d = tmp("disp");
        fs::write(d.join("A.TEX"), sample_tex()).unwrap();
        process_file(&d.join("A.TEX")).unwrap();
        assert!(d.join("A.dds").exists());
        process_file(&d.join("A.dds")).unwrap();
        assert!(d.join("A.tex_NEW").exists());
        assert!(process_file(&d.join("file.xyz")).is_err());
    }

    #[test]
    fn real_tex_files_roundtrip_byte_identical() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("test/texdds");
        let d = tmp("real");
        let mut n = 0;
        let mut bad = Vec::new();
        for e in fs::read_dir(&src).unwrap().map(|e| e.unwrap().path()) {
            if e.extension().and_then(|x| x.to_str()) != Some("tex") {
                continue;
            }
            n += 1;
            let name = e.file_name().unwrap().to_string_lossy().to_string();
            let tex = d.join(&name);
            fs::copy(&e, &tex).unwrap();
            tex_to_dds(&tex).unwrap();
            let stem = tex.file_stem().unwrap().to_string_lossy().to_string();
            dds_to_tex(&d.join(format!("{stem}.dds"))).unwrap();
            if fs::read(d.join(format!("{stem}.tex_NEW"))).unwrap() != fs::read(&e).unwrap() {
                bad.push(name);
            }
        }
        assert!(n > 0, "немає .tex у test/texdds");
        assert!(bad.is_empty(), "round-trip відрізняється: {bad:?}");
    }
}
