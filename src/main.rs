mod editor;
mod fnt;
mod glyphs;
mod gui;
mod ktex;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
};

type R<T> = Result<T, Box<dyn std::error::Error>>;

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        let end = self.pos.checked_add(n).ok_or("overflow")?;
        if end > self.data.len() {
            return Err("Неочікуваний кінець файлу".into());
        }
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn varint(&mut self) -> R<usize> {
        let mut val = 0usize;
        let mut shift = 0;
        loop {
            let b = self.take(1)?[0];
            val |= ((b & 0x7F) as usize) << shift;
            if b & 0x80 == 0 {
                return Ok(val);
            }
            shift += 7;
            if shift > 28 {
                return Err("Некоректна довжина рядка".into());
            }
        }
    }
}

fn write_varint(out: &mut Vec<u8>, mut n: usize) {
    loop {
        let b = (n & 0x7F) as u8;
        n >>= 7;
        if n == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
}

fn decode_utf16(b: &[u8]) -> R<String> {
    if b.len() % 2 != 0 {
        return Err("Непарна кількість байтів у UTF-16 рядку".into());
    }
    let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Ok(String::from_utf16(&units)?)
}

fn encode_utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// Читає TXT: UTF-16 (LE/BE за BOM) або UTF-8 (з BOM чи без).
fn read_text(path: &Path) -> R<String> {
    let b = fs::read(path)?;
    match b.as_slice() {
        [0xFF, 0xFE, rest @ ..] => decode_utf16(rest),
        [0xFE, 0xFF, rest @ ..] => {
            let le: Vec<u8> = rest.chunks_exact(2).flat_map(|c| [c[1], c[0]]).collect();
            decode_utf16(&le)
        }
        _ => Ok(String::from_utf8(b)?),
    }
}

fn append_name(path: &Path, suffix: &str) -> PathBuf {
    let name = path.file_name().unwrap().to_string_lossy();
    path.with_file_name(format!("{name}{suffix}"))
}

pub fn export(path: &Path) -> R<String> {
    let data = fs::read(path)?;
    let mut r = Reader { data: &data, pos: 0 };
    r.take(12)?;
    let count = u32::from_le_bytes(r.take(4)?.try_into()?);

    let mut out = String::from("\u{feff}"); // BOM; TXT пишемо як UTF-16LE, як у оригіналі
    for _ in 0..count {
        r.take(16)?;
        let len = r.varint()?;
        let s = decode_utf16(r.take(len)?)?;
        out.push_str(&s.replace("\r\n", "<cf>").replace('\n', "<lf>").replace('\r', "<cr>"));
        out.push_str("\r\n");
    }

    let target = append_name(path, ".txt");
    fs::write(&target, encode_utf16(&out))?;
    Ok(format!("Готово: {} ({} рядків)", target.display(), count))
}

pub fn import(txt: &Path, orig: &Path) -> R<String> {
    let text = read_text(txt)?;
    let text = text.trim_start_matches('\u{feff}');
    let lines: Vec<&str> = text.lines().collect();

    let data = fs::read(orig)?;
    let mut r = Reader { data: &data, pos: 0 };
    let mut out: Vec<u8> = Vec::with_capacity(data.len());

    out.extend_from_slice(r.take(12)?);
    let count_bytes = r.take(4)?;
    out.extend_from_slice(count_bytes);
    let count = u32::from_le_bytes(count_bytes.try_into()?) as usize;

    if lines.len() < count {
        return Err(format!("У TXT {} рядків, а у файлі {} записів", lines.len(), count).into());
    }
    let warn = if lines.len() > count {
        format!("
Увага: у TXT більше рядків ({}) ніж записів ({}), зайві ігноруються", lines.len(), count)
    } else {
        String::new()
    };

    for line in lines.iter().take(count) {
        out.extend_from_slice(r.take(16)?);
        let old_len = r.varint()?;
        r.take(old_len)?; // старий текст пропускаємо

        let new = line
            .replace("<cf>", "\r\n")
            .replace("<lf>", "\n")
            .replace("<cr>", "\r");
        let bytes = encode_utf16(&new);
        write_varint(&mut out, bytes.len());
        out.extend_from_slice(&bytes);
    }
    out.extend_from_slice(&data[r.pos..]); // хвіст файлу без змін

    let name = orig.file_name().unwrap().to_string_lossy();
    let target = orig.with_file_name(format!("NEW_{name}"));
    fs::write(&target, out)?;
    Ok(format!("Готово: {}{warn}", target.display()))
}

fn run() -> R<String> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        // export <file.str>
        [cmd, f] if cmd == "export" => export(Path::new(f)),
        // import <file.str.txt> [file.str]
        [cmd, t] if cmd == "import" => {
            let t = Path::new(t);
            let orig = t.with_extension(""); // прибирає ".txt"
            import(t, &orig)
        }
        [cmd, t, o] if cmd == "import" => import(Path::new(t), Path::new(o)),
        [] => gui::run(None).map(|_| String::new()),
        // генерація .fnt: motn-translator-toolkit fnt atlas.dds [опції]
        [cmd, rest @ ..] if cmd == "fnt" => fnt::run_cli(rest),
        // редактор гліфів: motn-translator-toolkit editor [atlas.dds]
        [cmd] if cmd == "editor" => gui::run(Some(None)).map(|_| String::new()),
        [cmd, f] if cmd == "editor" => gui::run(Some(Some(PathBuf::from(f)))).map(|_| String::new()),
        // drag & drop (один або кілька файлів): тип визначається за розширенням
        files => {
            let mut failed = false;
            for f in files {
                match process_file(Path::new(f)) {
                    Ok(m) => println!("{m}"),
                    Err(e) => {
                        failed = true;
                        eprintln!("Помилка ({f}): {e}");
                    }
                }
            }
            if failed {
                process::exit(1);
            }
            Ok(String::new())
        }
    }
}

const USAGE: &str = "MotN Translator Toolkit

Використання:
  motn-translator-toolkit                       - графічний інтерфейс
  motn-translator-toolkit export file.str       -> file.str.txt
  motn-translator-toolkit import file.str.txt [file.str]   -> NEW_file.str
  motn-translator-toolkit file.tex              -> file.dds + file.ktex
  motn-translator-toolkit file.dds              -> file.tex_NEW
  motn-translator-toolkit fnt atlas.dds [опції] -> .fnt (без аргументів показує довідку)
  motn-translator-toolkit editor [atlas.dds]    - редактор гліфів
(файли .str/.txt/.tex/.dds можна також перетягнути на exe)";

/// Обирає дію за розширенням: .dds/.tex -> KTEX, .txt -> імпорт, інше -> експорт .str.
pub fn process_file(p: &Path) -> R<String> {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    match ext.as_str() {
        "dds" => ktex::dds_to_tex(p),
        "tex" => ktex::tex_to_dds(p),
        "txt" => import(p, &p.with_extension("")),
        "str" => export(p),
        _ => Err(format!("Невідоме розширення. {USAGE}").into()),
    }
}

fn main() {
    match run() {
        Ok(msg) if !msg.is_empty() => println!("{msg}"),
        Ok(_) => {}
        Err(e) => {
            eprintln!("Помилка: {e}");
            process::exit(1);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = env::temp_dir().join(format!("motn_test_{}_{name}", process::id()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn build_str(records: &[&str], tail: &[u8]) -> Vec<u8> {
        let mut v = vec![7u8; 12];
        v.extend_from_slice(&(records.len() as u32).to_le_bytes());
        for (i, s) in records.iter().enumerate() {
            v.extend_from_slice(&[i as u8; 16]);
            let b = encode_utf16(s);
            write_varint(&mut v, b.len());
            v.extend_from_slice(&b);
        }
        v.extend_from_slice(tail);
        v
    }

    #[test]
    fn roundtrip_real_file_is_byte_identical() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("test/strtxt/english.str");
        let d = tmp("real");
        let f = d.join("english.str");
        fs::copy(&src, &f).unwrap();
        export(&f).unwrap();
        import(&d.join("english.str.txt"), &f).unwrap();
        assert_eq!(fs::read(&f).unwrap(), fs::read(d.join("NEW_english.str")).unwrap());
    }

    #[test]
    fn newlines_and_tail_roundtrip() {
        let d = tmp("nl");
        let f = d.join("a.str");
        let data = build_str(&["a\r\nb", "c\nd", "e\rf", "звичайний"], b"TAIL");
        fs::write(&f, &data).unwrap();
        export(&f).unwrap();
        let txt = read_text(&d.join("a.str.txt")).unwrap();
        assert!(txt.contains("a<cf>b") && txt.contains("c<lf>d") && txt.contains("e<cr>f"));
        import(&d.join("a.str.txt"), &f).unwrap();
        assert_eq!(fs::read(d.join("NEW_a.str")).unwrap(), data);
    }

    #[test]
    fn edited_text_changes_length_and_keeps_ids() {
        let d = tmp("edit");
        let f = d.join("a.str");
        fs::write(&f, build_str(&["one", "two"], b"")).unwrap();
        let t = d.join("a.str.txt");
        fs::write(&t, "\u{feff}перший рядок, довший за 127 байт ".repeat(1) + &"x".repeat(200) + "\r\nдва\r\n").unwrap();
        import(&t, &f).unwrap();
        let out = fs::read(d.join("NEW_a.str")).unwrap();
        assert_eq!(&out[..12], &[7u8; 12]);
        // повторний експорт повертає ті самі рядки (varint > 1 байта працює)
        let nf = d.join("NEW_a.str");
        export(&nf).unwrap();
        let back = read_text(&d.join("NEW_a.str.txt")).unwrap();
        assert!(back.contains("два") && back.contains(&"x".repeat(200)));
    }

    #[test]
    fn empty_last_record() {
        let d = tmp("empty");
        let f = d.join("a.str");
        let data = build_str(&["x", ""], b"");
        fs::write(&f, &data).unwrap();
        export(&f).unwrap();
        import(&d.join("a.str.txt"), &f).unwrap();
        assert_eq!(fs::read(d.join("NEW_a.str")).unwrap(), data);
    }

    #[test]
    fn import_accepts_utf8_and_utf16() {
        let d = tmp("enc");
        let f = d.join("a.str");
        fs::write(&f, build_str(&["x", "y"], b"")).unwrap();
        let t = d.join("a.str.txt");
        // експорт має бути UTF-16LE з BOM
        export(&f).unwrap();
        assert_eq!(&fs::read(&t).unwrap()[..2], &[0xFF, 0xFE]);
        // UTF-8 з BOM
        fs::write(&t, "\u{feff}привіт\r\nсвіт\r\n").unwrap();
        import(&t, &f).unwrap();
        assert_eq!(fs::read(d.join("NEW_a.str")).unwrap(), build_str(&["привіт", "світ"], b""));
        // UTF-16BE з BOM
        let mut be = vec![0xFE, 0xFF];
        be.extend("a\r\nb\r\n".encode_utf16().flat_map(u16::to_be_bytes));
        fs::write(&t, be).unwrap();
        import(&t, &f).unwrap();
        assert_eq!(fs::read(d.join("NEW_a.str")).unwrap(), build_str(&["a", "b"], b""));
    }

    #[test]
    fn errors() {
        let d = tmp("err");
        let f = d.join("a.str");
        let mut data = build_str(&["hello"], b"");
        data.truncate(data.len() - 2);
        fs::write(&f, &data).unwrap();
        assert!(export(&f).is_err());

        let mut odd = build_str(&["hello"], b"");
        odd[12 + 4 + 16] -= 1; // непарна довжина в байтах
        fs::write(&f, &odd).unwrap();
        assert!(export(&f).is_err());

        fs::write(&f, build_str(&["a", "b"], b"")).unwrap();
        let t = d.join("a.str.txt");
        fs::write(&t, "лише один\r\n").unwrap();
        assert!(import(&t, &f).is_err());
    }
}
