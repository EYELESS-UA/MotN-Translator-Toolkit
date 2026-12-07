//! Генерація BMFont (.fnt, XML) з атласу DDS: пошук гліфів за альфа-каналом,
//! зіставлення з шаблоном та явні призначення символів (ручний вибір).

use std::{collections::HashSet, fs, path::Path};

use crate::R;

// ───────────── DDS: тільки альфа-канал ─────────────
pub struct Alpha {
    pub w: usize,
    pub h: usize,
    pub a: Vec<u8>,
}

pub fn load_alpha(path: &Path) -> R<Alpha> {
    parse_alpha(&fs::read(path)?)
}

pub fn parse_alpha(d: &[u8]) -> R<Alpha> {
    if d.len() < 128 || &d[0..4] != b"DDS " {
        return Err("Це не DDS-файл".into());
    }
    let u = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
    let h = u(12) as usize;
    let w = u(16) as usize;
    if w == 0 || h == 0 || w > 16384 || h > 16384 {
        return Err(format!("Некоректні розміри DDS: {w}x{h}").into());
    }
    let pf_flags = u(80);
    let fourcc = &d[84..88];
    let mut a = vec![0u8; w * h];

    if pf_flags & 0x4 != 0 {
        let bw = w.div_ceil(4);
        let bh = h.div_ceil(4);
        if d.len() < 128 + bw * bh * 16 {
            return Err("DDS обрізаний".into());
        }
        let dxt5 = fourcc == b"DXT5";
        if !dxt5 && fourcc != b"DXT3" {
            return Err("Підтримуються лише DXT5, DXT3 та 32-бітний RGBA".into());
        }
        for by in 0..bh {
            for bx in 0..bw {
                let o = 128 + (by * bw + bx) * 16;
                let mut block = [0u8; 16];
                if dxt5 {
                    let (a0, a1) = (d[o] as u32, d[o + 1] as u32);
                    let mut p = [0u32; 8];
                    p[0] = a0;
                    p[1] = a1;
                    if a0 > a1 {
                        for i in 1..7u32 {
                            p[(i + 1) as usize] = ((7 - i) * a0 + i * a1) / 7;
                        }
                    } else {
                        for i in 1..5u32 {
                            p[(i + 1) as usize] = ((5 - i) * a0 + i * a1) / 5;
                        }
                        p[6] = 0;
                        p[7] = 255;
                    }
                    let mut bits = 0u64;
                    for k in 0..6 {
                        bits |= (d[o + 2 + k] as u64) << (8 * k);
                    }
                    for (i, b) in block.iter_mut().enumerate() {
                        *b = p[((bits >> (3 * i)) & 7) as usize] as u8;
                    }
                } else {
                    for (i, b) in block.iter_mut().enumerate() {
                        let byte = d[o + i / 2];
                        let n = if i % 2 == 0 { byte & 0xF } else { byte >> 4 };
                        *b = n * 17;
                    }
                }
                for (i, &v) in block.iter().enumerate() {
                    let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                    if x < w && y < h {
                        a[y * w + x] = v;
                    }
                }
            }
        }
    } else if u(88) == 32 && u(104) != 0 {
        let mask = u(104);
        let shift = mask.trailing_zeros();
        if d.len() < 128 + w * h * 4 {
            return Err("DDS обрізаний".into());
        }
        for (i, px) in a.iter_mut().enumerate() {
            *px = ((u(128 + i * 4) & mask) >> shift) as u8;
        }
    } else {
        return Err("Непідтримуваний формат пікселів DDS".into());
    }
    Ok(Alpha { w, h, a })
}

// ───────────── Прямокутники ─────────────
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

fn union(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = (a.x + a.w).max(b.x + b.w);
    let y1 = (a.y + a.h).max(b.y + b.h);
    Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

pub fn components(al: &Alpha, thr: u8, min_px: usize) -> Vec<Rect> {
    let (w, h) = (al.w, al.h);
    let mut seen = vec![false; w * h];
    let mut out = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for sy in 0..h {
        for sx in 0..w {
            let i = sy * w + sx;
            if seen[i] || al.a[i] < thr {
                continue;
            }
            seen[i] = true;
            stack.push((sx, sy));
            let (mut x0, mut y0, mut x1, mut y1, mut n) = (sx, sy, sx, sy, 0usize);
            while let Some((cx, cy)) = stack.pop() {
                n += 1;
                x0 = x0.min(cx);
                y0 = y0.min(cy);
                x1 = x1.max(cx);
                y1 = y1.max(cy);
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let nx = cx as i32 + dx;
                        let ny = cy as i32 + dy;
                        if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                            continue;
                        }
                        let j = ny as usize * w + nx as usize;
                        if !seen[j] && al.a[j] >= thr {
                            seen[j] = true;
                            stack.push((nx as usize, ny as usize));
                        }
                    }
                }
            }
            if n >= min_px {
                out.push(Rect {
                    x: x0 as i32,
                    y: y0 as i32,
                    w: (x1 - x0 + 1) as i32,
                    h: (y1 - y0 + 1) as i32,
                });
            }
        }
    }
    out
}

pub fn merge_overlapping(v: &mut Vec<Rect>) {
    loop {
        let mut merged = false;
        'outer: for i in 0..v.len() {
            for j in i + 1..v.len() {
                if overlaps(&v[i], &v[j]) {
                    let a = v[i];
                    let b = v.remove(j);
                    v[i] = union(a, b);
                    merged = true;
                    break 'outer;
                }
            }
        }
        if !merged {
            break;
        }
    }
}

/// Тісний bbox пікселів >= thr у межах [x0,x1) x [y0,y1)
pub fn bbox_in(al: &Alpha, x0: i32, y0: i32, x1: i32, y1: i32, thr: u8) -> Option<Rect> {
    let (mut mx0, mut my0, mut mx1, mut my1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in y0.max(0)..y1.min(al.h as i32) {
        for x in x0.max(0)..x1.min(al.w as i32) {
            if al.a[y as usize * al.w + x as usize] >= thr {
                mx0 = mx0.min(x);
                my0 = my0.min(y);
                mx1 = mx1.max(x);
                my1 = my1.max(y);
            }
        }
    }
    if mx1 < mx0 {
        None
    } else {
        Some(Rect { x: mx0, y: my0, w: mx1 - mx0 + 1, h: my1 - my0 + 1 })
    }
}

/// Перестановка індексів у порядку читання (рядками зверху вниз, зліва направо).
pub fn reading_order_idx(v: &[Rect]) -> Vec<usize> {
    if v.is_empty() {
        return Vec::new();
    }
    let mut hs: Vec<i32> = v.iter().map(|r| r.h).collect();
    hs.sort();
    let tol = (hs[hs.len() / 2] / 2).max(2);
    let mut idx: Vec<usize> = (0..v.len()).collect();
    idx.sort_by_key(|&i| (v[i].y, v[i].x));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for i in idx {
        match rows.last_mut() {
            Some(row) if (v[i].y - v[row[0]].y).abs() <= tol => row.push(i),
            _ => rows.push(vec![i]),
        }
    }
    for row in rows.iter_mut() {
        row.sort_by_key(|&i| v[i].x);
    }
    rows.into_iter().flatten().collect()
}

pub fn reading_order(v: &mut Vec<Rect>) {
    let idx = reading_order_idx(v);
    *v = idx.into_iter().map(|i| v[i]).collect();
}

/// Знаходить прямокутники гліфів (сітка або зв'язні компоненти).
pub fn detect(al: &Alpha, grid: Option<(i32, i32)>, thr: u8, min_px: usize) -> Vec<Rect> {
    let mut rects: Vec<Rect> = Vec::new();
    if let Some((cw, ch)) = grid.filter(|&(cw, ch)| cw > 0 && ch > 0) {
        let cols = (al.w as i32 + cw - 1) / cw;
        let rows = (al.h as i32 + ch - 1) / ch;
        for r in 0..rows {
            for c in 0..cols {
                if let Some(b) = bbox_in(al, c * cw, r * ch, (c + 1) * cw, (r + 1) * ch, thr) {
                    rects.push(b);
                }
            }
        }
    } else {
        rects = components(al, thr, min_px);
        merge_overlapping(&mut rects);
    }
    reading_order(&mut rects);
    rects
}

// ───────────── Прості XML-теги BMFont ─────────────
#[derive(Clone, Default)]
pub struct Tag {
    attrs: Vec<(String, String)>,
}

impl Tag {
    pub fn parse(line: &str) -> Tag {
        let s = line.trim().trim_start_matches('<');
        let mut rest = s.split_once(char::is_whitespace).map(|p| p.1).unwrap_or("");
        let mut attrs = Vec::new();
        while let Some(eq) = rest.find("=\"") {
            let key = rest[..eq].trim().to_string();
            let after = &rest[eq + 2..];
            let Some(end) = after.find('"') else { break };
            attrs.push((key, after[..end].to_string()));
            rest = &after[end + 1..];
        }
        Tag { attrs }
    }
    fn from(pairs: &[(&str, String)]) -> Tag {
        Tag { attrs: pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect() }
    }
    pub fn get(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
    pub fn int(&self, k: &str) -> i32 {
        self.get(k).and_then(|v| v.parse().ok()).unwrap_or(0)
    }
    fn set(&mut self, k: &str, v: i32) {
        self.set_str(k, v.to_string());
    }
    fn set_str(&mut self, k: &str, v: String) {
        if let Some(a) = self.attrs.iter_mut().find(|(n, _)| n == k) {
            a.1 = v;
        } else {
            self.attrs.push((k.to_string(), v));
        }
    }
    fn render(&self, name: &str, indent: &str) -> String {
        let body: Vec<String> = self.attrs.iter().map(|(k, v)| format!("{k}=\"{v}\"")).collect();
        format!("{indent}<{name} {} />\n", body.join(" "))
    }
}

// ───────────── Параметри та збірка ─────────────
#[derive(Clone)]
pub struct Params {
    pub thr: u8,
    pub min_px: usize,
    pub tol: i32,
    pub face: String,
    pub size: i32,
    pub line_height: Option<i32>,
    pub base: Option<i32>,
}

impl Default for Params {
    fn default() -> Self {
        Params { thr: 16, min_px: 3, tol: 2, face: "Font".into(), size: 32, line_height: None, base: None }
    }
}

pub struct Input<'a> {
    pub al: &'a Alpha,
    /// Прямокутники; `Some(id)` — символ призначено вручну.
    pub rects: &'a [(Rect, Option<i32>)],
    pub template: Option<&'a str>,
    /// Символи для нових гліфів без призначення (у порядку прямокутників).
    pub chars: Option<&'a str>,
    /// Ім'я сторінки, яке примусово записується в `<page file=...>`; `None` — ім'я з шаблону.
    pub page_file: Option<&'a str>,
    /// Ім'я за замовчуванням, якщо в шаблоні немає `<page>` (зазвичай ім'я DDS).
    pub dds_name: &'a str,
    pub p: &'a Params,
}

pub struct Output {
    pub xml: String,
    pub log: Vec<String>,
    pub glyphs: usize,
    pub kernings: usize,
}

fn new_glyph(id: i32, r: &Rect, base: i32) -> Tag {
    Tag::from(&[
        ("id", id.to_string()),
        ("x", r.x.to_string()),
        ("y", r.y.to_string()),
        ("width", r.w.to_string()),
        ("height", r.h.to_string()),
        ("xoffset", "0".into()),
        ("yoffset", (base - r.h).max(0).to_string()),
        ("xadvance", (r.w + 1).to_string()),
        ("page", "0".into()),
        ("chnl", "15".into()),
    ])
}

/// Переносить існуючий гліф шаблону на новий прямокутник.
fn retarget(g: &mut Tag, r: &Rect, tol: i32, base: i32) {
    let (gx, gy, gw, gh) = (g.int("x"), g.int("y"), g.int("width"), g.int("height"));
    if gw == 0 || gh == 0 {
        g.set("xoffset", 0);
        g.set("yoffset", (base - r.h).max(0));
        g.set("xadvance", r.w + 1);
    } else if (r.x - gx).abs() + (r.y - gy).abs() + (r.w - gw).abs() + (r.h - gh).abs() <= tol * 4 {
        // гліф на тому ж місці: лишається на тому ж місці на екрані
        g.set("xoffset", g.int("xoffset") + r.x - gx);
        g.set("yoffset", g.int("yoffset") + r.y - gy);
    } else {
        // гліф перенесено в інше місце атласу: вирівнюємо за низом
        g.set("yoffset", g.int("yoffset") + gh - r.h);
        g.set("xadvance", g.int("xadvance") + r.w - gw);
    }
    g.set("x", r.x);
    g.set("y", r.y);
    g.set("width", r.w);
    g.set("height", r.h);
}

pub fn build(inp: &Input) -> R<Output> {
    let (al, rects, p) = (inp.al, inp.rects, inp.p);
    let mut log: Vec<String> = Vec::new();

    // Шаблон
    let mut info = Tag::default();
    let mut common = Tag::default();
    let mut page = Tag::default();
    let mut glyphs: Vec<Tag> = Vec::new();
    let mut kernings: Vec<Tag> = Vec::new();
    let has_template = inp.template.is_some();
    if let Some(t) = inp.template {
        for line in t.lines() {
            let l = line.trim_start();
            if l.starts_with("<info ") {
                info = Tag::parse(l);
            } else if l.starts_with("<common ") {
                common = Tag::parse(l);
            } else if l.starts_with("<page ") {
                page = Tag::parse(l);
            } else if l.starts_with("<char ") {
                glyphs.push(Tag::parse(l));
            } else if l.starts_with("<kerning ") {
                kernings.push(Tag::parse(l));
            }
        }
    }

    let max_h = rects.iter().map(|(r, _)| r.h).max().unwrap_or(0);
    let line_h = p
        .line_height
        .unwrap_or(if common.get("lineHeight").is_some() { common.int("lineHeight") } else { max_h });
    let mut base = p.base.unwrap_or(common.int("base"));
    if base == 0 {
        base = line_h * 4 / 5;
    }

    let mut used = vec![false; rects.len()];
    let mut glyph_done = vec![false; glyphs.len()];

    // 1. Символи, призначені вручну
    let mut explicit_ids: HashSet<i32> = HashSet::new();
    let mut explicit_new: Vec<(Rect, i32)> = Vec::new();
    let mut explicit_upd = 0;
    for (k, (r, id)) in rects.iter().enumerate() {
        let Some(id) = *id else { continue };
        used[k] = true;
        if !explicit_ids.insert(id) {
            log.push(format!("Увага: символ U+{id:04X} призначено кільком прямокутникам, використано перший"));
            continue;
        }
        match glyphs.iter().position(|g| g.int("id") == id) {
            Some(gi) => {
                retarget(&mut glyphs[gi], r, p.tol, base);
                glyph_done[gi] = true;
                explicit_upd += 1;
            }
            None => explicit_new.push((*r, id)),
        }
    }

    // 2. Автоматичне зіставлення решти гліфів шаблону
    let (mut matched, mut kept) = (0, 0);
    let mut empty_ids: Vec<i32> = Vec::new();
    for (gi, g) in glyphs.iter_mut().enumerate() {
        if glyph_done[gi] {
            continue;
        }
        let (gx, gy, gw, gh) = (g.int("x"), g.int("y"), g.int("width"), g.int("height"));
        if gw == 0 || gh == 0 {
            continue;
        }
        let mut best: Option<(i32, usize)> = None;
        for (k, (r, _)) in rects.iter().enumerate() {
            if used[k] {
                continue;
            }
            let s = (r.x - gx).abs() + (r.y - gy).abs() + (r.w - gw).abs() + (r.h - gh).abs();
            if best.is_none_or(|b| s < b.0) {
                best = Some((s, k));
            }
        }
        match best {
            Some((s, k)) if s <= p.tol * 4 => {
                used[k] = true;
                retarget(g, &rects[k].0, p.tol, base);
                matched += 1;
            }
            _ => {
                kept += 1; // гліф з кількох частин або крихітний: лишаємо як є
                if bbox_in(al, gx, gy, gx + gw, gy + gh, p.thr).is_none() {
                    empty_ids.push(g.int("id"));
                }
            }
        }
    }
    if has_template {
        log.push(format!(
            "Збіглося з шаблоном: {matched}, призначено вручну (у шаблоні): {explicit_upd}, залишено без змін: {kept}"
        ));
        if !empty_ids.is_empty() {
            log.push(format!("Увага: у цих id порожня область у текстурі: {empty_ids:?}"));
        }
    }

    // 3. Нові гліфи: призначені вручну + прямокутники, що не належать жодному гліфу шаблону
    let mut new_rects: Vec<Rect> = Vec::new();
    for (k, (r, _)) in rects.iter().enumerate() {
        if used[k] {
            continue;
        }
        let inside_old = glyphs.iter().any(|g| {
            let gr = Rect { x: g.int("x"), y: g.int("y"), w: g.int("width"), h: g.int("height") };
            gr.w > 0 && overlaps(&gr, r)
        });
        if !inside_old {
            new_rects.push(*r);
        }
    }
    let mut added = 0;
    for (r, id) in &explicit_new {
        glyphs.push(new_glyph(*id, r, base));
        added += 1;
    }
    if !new_rects.is_empty() {
        let existing: HashSet<i32> = glyphs.iter().map(|g| g.int("id")).collect();
        let mut seen = HashSet::new();
        let free: Vec<i32> = match inp.chars {
            Some(t) => t
                .chars()
                .filter(|c| *c != '\n' && *c != '\r')
                .map(|c| c as i32)
                .filter(|id| !existing.contains(id) && seen.insert(*id))
                .collect(),
            None => Vec::new(),
        };
        let mut skipped = 0;
        for (i, r) in new_rects.iter().enumerate() {
            let Some(&id) = free.get(i) else {
                skipped += 1;
                continue;
            };
            glyphs.push(new_glyph(id, r, base));
            added += 1;
        }
        if skipped > 0 {
            log.push(format!(
                "Увага: {skipped} прямокутників без символу (призначте символ або передайте файл символів)"
            ));
        }
    }
    log.push(format!("Нових гліфів додано: {added}"));

    // 4. Заголовки
    if info.attrs.is_empty() {
        info = Tag::from(&[
            ("face", p.face.clone()),
            ("size", p.size.to_string()),
            ("bold", "0".into()),
            ("italic", "0".into()),
            ("charset", "".into()),
            ("unicode", "1".into()),
            ("stretchH", "100".into()),
            ("smooth", "1".into()),
            ("aa", "1".into()),
            ("padding", "0,0,0,0".into()),
            ("spacing", "1,1".into()),
            ("outline", "0".into()),
        ]);
    }
    if common.attrs.is_empty() {
        common = Tag::from(&[
            ("lineHeight", line_h.to_string()),
            ("base", base.to_string()),
            ("scaleW", "0".into()),
            ("scaleH", "0".into()),
            ("pages", "1".into()),
            ("packed", "0".into()),
            ("alphaChnl", "1".into()),
            ("redChnl", "0".into()),
            ("greenChnl", "0".into()),
            ("blueChnl", "0".into()),
        ]);
    }
    common.set("scaleW", al.w as i32);
    common.set("scaleH", al.h as i32);
    let page_name = inp.page_file.unwrap_or(inp.dds_name).to_string();
    if page.attrs.is_empty() {
        page = Tag::from(&[("id", "0".into()), ("file", page_name)]);
    } else if inp.page_file.is_some() {
        page.set_str("file", page_name);
    }

    // 5. Запис
    glyphs.sort_by_key(|g| g.int("id"));
    let ids: HashSet<i32> = glyphs.iter().map(|g| g.int("id")).collect();
    kernings.retain(|k| ids.contains(&k.int("first")) && ids.contains(&k.int("second")));

    let mut s = String::from("<?xml version=\"1.0\"?>\n<font>\n");
    s += &info.render("info", "  ");
    s += &common.render("common", "  ");
    s += "  <pages>\n";
    s += &page.render("page", "    ");
    s += "  </pages>\n";
    s += &format!("  <chars count=\"{}\">\n", glyphs.len());
    for g in &glyphs {
        s += &g.render("char", "    ");
    }
    s += "  </chars>\n";
    if !kernings.is_empty() {
        s += &format!("  <kernings count=\"{}\">\n", kernings.len());
        for k in &kernings {
            s += &k.render("kerning", "    ");
        }
        s += "  </kernings>\n";
    }
    s += "</font>\n";

    Ok(Output { xml: s, log, glyphs: glyphs.len(), kernings: kernings.len() })
}

// ───────────── CLI ─────────────
pub const USAGE: &str = "Використання:
  motn-translator-toolkit fnt atlas.dds [--template old.fnt] [--chars chars.txt] [--grid 64x64]
         [-o out.fnt] [--thr 16] [--min-px 3] [--tol 2]
         [--face Name] [--size 32] [--line-height N] [--base N] [--page-file name]";

pub fn run_cli(args: &[String]) -> R<String> {
    let mut dds = String::new();
    let (mut out, mut template, mut chars, mut page_file): (Option<String>, Option<String>, Option<String>, Option<String>) =
        (None, None, None, None);
    let mut grid = None;
    let mut p = Params::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = |name: &str| -> R<String> {
            it.next().cloned().ok_or_else(|| format!("Для {name} потрібне значення").into())
        };
        match a.as_str() {
            "-o" => out = Some(val("-o")?),
            "--template" => template = Some(val("--template")?),
            "--chars" => chars = Some(val("--chars")?),
            "--grid" => {
                let v = val("--grid")?;
                let (cw, ch) = v.split_once(['x', 'X']).ok_or("--grid має вигляд 64x64")?;
                grid = Some((cw.parse()?, ch.parse()?));
            }
            "--thr" => p.thr = val("--thr")?.parse()?,
            "--min-px" => p.min_px = val("--min-px")?.parse()?,
            "--tol" => p.tol = val("--tol")?.parse()?,
            "--face" => p.face = val("--face")?,
            "--size" => p.size = val("--size")?.parse()?,
            "--line-height" => p.line_height = Some(val("--line-height")?.parse()?),
            "--base" => p.base = Some(val("--base")?.parse()?),
            "--page-file" => page_file = Some(val("--page-file")?),
            _ if dds.is_empty() => dds = a.clone(),
            _ => return Err(format!("Невідомий аргумент: {a}").into()),
        }
    }
    if dds.is_empty() {
        return Err(USAGE.into());
    }

    let dds_path = Path::new(&dds);
    let al = load_alpha(dds_path)?;
    let rects: Vec<(Rect, Option<i32>)> = detect(&al, grid, p.thr, p.min_px).into_iter().map(|r| (r, None)).collect();
    let tpl = template.as_ref().map(fs::read_to_string).transpose()?;
    let chars_txt = chars.as_ref().map(fs::read_to_string).transpose()?;
    let dds_name = dds_path.file_name().unwrap().to_string_lossy().into_owned();

    let res = build(&Input {
        al: &al,
        rects: &rects,
        template: tpl.as_deref(),
        chars: chars_txt.as_deref(),
        page_file: page_file.as_deref(),
        dds_name: &dds_name,
        p: &p,
    })?;
    let out = out.unwrap_or_else(|| dds_path.with_extension("fnt").to_string_lossy().into_owned());
    fs::write(&out, &res.xml)?;

    let mut lines = vec![format!("Атлас: {}x{}", al.w, al.h), format!("Знайдено прямокутників: {}", rects.len())];
    lines.extend(res.log);
    lines.push(format!("Готово: {out} ({} символів, {} кернінгів)", res.glyphs, res.kernings));
    Ok(lines.join("\n"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{env, path::PathBuf, process};

    /// Синтетичний 32-бітний DDS з альфою в старшому байті.
    pub fn make_dds(w: usize, h: usize, alpha: impl Fn(usize, usize) -> u8) -> Vec<u8> {
        let mut d = vec![0u8; 128];
        d[0..4].copy_from_slice(b"DDS ");
        d[4..8].copy_from_slice(&124u32.to_le_bytes());
        d[12..16].copy_from_slice(&(h as u32).to_le_bytes());
        d[16..20].copy_from_slice(&(w as u32).to_le_bytes());
        d[76..80].copy_from_slice(&32u32.to_le_bytes());
        d[80..84].copy_from_slice(&0x41u32.to_le_bytes());
        d[88..92].copy_from_slice(&32u32.to_le_bytes());
        d[92..96].copy_from_slice(&0x00FF_0000u32.to_le_bytes());
        d[96..100].copy_from_slice(&0x0000_FF00u32.to_le_bytes());
        d[100..104].copy_from_slice(&0x0000_00FFu32.to_le_bytes());
        d[104..108].copy_from_slice(&0xFF00_0000u32.to_le_bytes());
        for y in 0..h {
            for x in 0..w {
                d.extend_from_slice(&((alpha(x, y) as u32) << 24 | 0x00FF_FFFF).to_le_bytes());
            }
        }
        d
    }

    fn inside(x: usize, y: usize, r: (usize, usize, usize, usize)) -> bool {
        x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
    }

    /// Атлас 64x32: A(2,10 8x10), B(20,12 6x9), "i" = крапка (40,4 3x3) + стовпчик (40,10 3x10).
    pub fn sample_alpha() -> Alpha {
        let blobs = [(2, 10, 8, 10), (20, 12, 6, 9), (40, 4, 3, 3), (40, 10, 3, 10)];
        parse_alpha(&make_dds(64, 32, |x, y| if blobs.iter().any(|&b| inside(x, y, b)) { 255 } else { 0 })).unwrap()
    }

    fn tmp(name: &str) -> PathBuf {
        let d = env::temp_dir().join(format!("motn_fnt_{}_{name}", process::id()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    fn glyph_line<'a>(xml: &'a str, id: i32) -> Option<&'a str> {
        xml.lines().find(|l| l.contains(&format!("<char id=\"{id}\" ")))
    }

    #[test]
    fn parse_alpha_rgba_and_errors() {
        let al = sample_alpha();
        assert_eq!((al.w, al.h), (64, 32));
        assert_eq!(al.a[10 * 64 + 2], 255);
        assert_eq!(al.a[0], 0);
        assert!(parse_alpha(b"not a dds").is_err());
        let mut d = make_dds(4, 4, |_, _| 0);
        d.truncate(140);
        assert!(parse_alpha(&d).is_err()); // обрізаний
        let mut d = make_dds(4, 4, |_, _| 0);
        d[84..88].copy_from_slice(b"DXT1");
        d[80..84].copy_from_slice(&4u32.to_le_bytes());
        d.extend_from_slice(&[0; 64]);
        assert!(parse_alpha(&d).is_err()); // DXT1 не підтримується
    }

    #[test]
    fn detect_components_grid_and_order() {
        let al = sample_alpha();
        let v = detect(&al, None, 16, 3);
        // крапка й стовпчик "i" не перекриваються -> окремі прямокутники
        assert_eq!(v.len(), 4);
        // порядок читання: крапка (y=4) вища за допуск -> окремий рядок, далі A, B, стовпчик
        assert_eq!(v, vec![r(40, 4, 3, 3), r(2, 10, 8, 10), r(20, 12, 6, 9), r(40, 10, 3, 10)]);
        // сітка 32x32: A+B в першій клітинці (bbox), "i" у другій
        let g = detect(&al, Some((32, 32)), 16, 3);
        assert_eq!(g, vec![r(2, 10, 24, 11), r(40, 4, 3, 16)]);
        // min_px відсікає крапку 3x3 = 9 пікселів
        assert_eq!(detect(&al, None, 16, 10).len(), 3);
    }

    #[test]
    fn build_manual_ids_without_template() {
        let al = sample_alpha();
        let rects = [(r(2, 10, 8, 10), Some('А' as i32)), (r(20, 12, 6, 9), Some('Б' as i32)), (r(40, 4, 3, 16), None)];
        let out = build(&Input { al: &al, rects: &rects, template: None, chars: None, page_file: None, dds_name: "atlas.dds", p: &Params::default() }).unwrap();
        assert_eq!(out.glyphs, 2);
        assert!(out.log.iter().any(|l| l.contains("без символу")));
        assert!(out.xml.contains("<chars count=\"2\">"));
        assert!(out.xml.contains("file=\"atlas.dds\""));
        assert!(out.xml.contains("scaleW=\"64\"") && out.xml.contains("scaleH=\"32\""));
        let a = glyph_line(&out.xml, 0x410).unwrap();
        assert!(a.contains("x=\"2\" y=\"10\" width=\"8\" height=\"10\""), "{a}");
        assert!(a.contains("xadvance=\"9\""));
        assert!(glyph_line(&out.xml, 0x411).is_some());

        // третій прямокутник отримує символ із файлу символів (А/Б пропускаються як зайняті)
        let out = build(&Input { chars: Some("АБі"), ..Input { al: &al, rects: &rects, template: None, chars: None, page_file: None, dds_name: "atlas.dds", p: &Params::default() } }).unwrap();
        assert_eq!(out.glyphs, 3);
        assert!(glyph_line(&out.xml, 'і' as i32).unwrap().contains("x=\"40\" y=\"4\""));
    }

    #[test]
    fn build_with_template_matching_and_manual_override() {
        let al = sample_alpha();
        let tpl = "<?xml version=\"1.0\"?>\n<font>\n  <info face=\"My Face\" size=\"20\" />\n  <common lineHeight=\"24\" base=\"20\" scaleW=\"1\" scaleH=\"1\" pages=\"1\" />\n  <pages>\n    <page id=\"0\" file=\"old.tex\" />\n  </pages>\n  <chars count=\"4\">\n    <char id=\"65\" x=\"3\" y=\"10\" width=\"8\" height=\"10\" xoffset=\"1\" yoffset=\"2\" xadvance=\"9\" page=\"0\" chnl=\"15\" />\n    <char id=\"66\" x=\"50\" y=\"20\" width=\"4\" height=\"4\" xoffset=\"0\" yoffset=\"6\" xadvance=\"5\" page=\"0\" chnl=\"15\" />\n    <char id=\"32\" x=\"0\" y=\"0\" width=\"0\" height=\"0\" xoffset=\"0\" yoffset=\"0\" xadvance=\"4\" page=\"0\" chnl=\"15\" />\n    <char id=\"90\" x=\"0\" y=\"0\" width=\"0\" height=\"0\" xoffset=\"0\" yoffset=\"0\" xadvance=\"4\" page=\"0\" chnl=\"15\" />\n  </chars>\n  <kernings count=\"2\">\n    <kerning first=\"65\" second=\"66\" amount=\"-1\" />\n    <kerning first=\"65\" second=\"999\" amount=\"-1\" />\n  </kernings>\n</font>\n";
        // A (2,10) зсунуто на 1px відносно шаблону (3,10) -> автозбіг; B вручну перенесено з (50,20) на (20,12)
        let rects = [(r(2, 10, 8, 10), None), (r(20, 12, 6, 9), Some(66))];
        let out = build(&Input { al: &al, rects: &rects, template: Some(tpl), chars: None, page_file: None, dds_name: "atlas.dds", p: &Params::default() }).unwrap();
        assert_eq!(out.glyphs, 4);
        // A: автозбіг, гліф лишається на тому ж місці на екрані: xoffset 1 + (2-3) = 0
        let a = glyph_line(&out.xml, 65).unwrap();
        assert!(a.contains("x=\"2\"") && a.contains("xoffset=\"0\"") && a.contains("yoffset=\"2\""), "{a}");
        // B: далеко -> вирівнювання за низом: yoffset 6 + (4 - 9) = 1; xadvance 5 + (6 - 4) = 7
        let b = glyph_line(&out.xml, 66).unwrap();
        assert!(b.contains("x=\"20\" y=\"12\" width=\"6\" height=\"9\""), "{b}");
        assert!(b.contains("yoffset=\"1\"") && b.contains("xadvance=\"7\""), "{b}");
        // шаблонні заголовки збережені, scale оновлено, сторінка з шаблону
        assert!(out.xml.contains("face=\"My Face\"") && out.xml.contains("scaleW=\"64\"") && out.xml.contains("file=\"old.tex\""));
        // кернінг з неіснуючим id прибрано
        assert_eq!(out.kernings, 1);
        // --page-file перевизначає
        let o2 = build(&Input { page_file: Some("new.dds"), ..Input { al: &al, rects: &rects, template: Some(tpl), chars: None, page_file: None, dds_name: "atlas.dds", p: &Params::default() } }).unwrap();
        assert!(o2.xml.contains("file=\"new.dds\""));
    }

    #[test]
    fn duplicate_manual_id_is_reported() {
        let al = sample_alpha();
        let rects = [(r(2, 10, 8, 10), Some(65)), (r(20, 12, 6, 9), Some(65))];
        let out = build(&Input { al: &al, rects: &rects, template: None, chars: None, page_file: None, dds_name: "a.dds", p: &Params::default() }).unwrap();
        assert_eq!(out.glyphs, 1);
        assert!(out.log.iter().any(|l| l.contains("кільком")));
    }

    #[test]
    fn cli_end_to_end_on_synthetic_dds() {
        let d = tmp("cli");
        fs::write(d.join("atlas.dds"), make_dds(64, 32, |x, y| if inside(x, y, (2, 10, 8, 10)) { 255 } else { 0 })).unwrap();
        fs::write(d.join("chars.txt"), "Ж\r\n").unwrap();
        let args: Vec<String> = ["atlas.dds", "--chars", "chars.txt", "-o", "out.fnt"].iter().map(|s| d.join(s).to_string_lossy().into_owned()).collect();
        let args: Vec<String> = vec![args[0].clone(), "--chars".into(), args[2].clone(), "-o".into(), args[4].clone()];
        let msg = run_cli(&args).unwrap();
        assert!(msg.contains("Знайдено прямокутників: 1") && msg.contains("1 символів"), "{msg}");
        let xml = fs::read_to_string(d.join("out.fnt")).unwrap();
        assert!(glyph_line(&xml, 'Ж' as i32).is_some());
        assert!(run_cli(&[]).is_err());
        assert!(run_cli(&["a.dds".into(), "--grid".into(), "bad".into()]).is_err());
    }

    #[test]
    fn real_atlases_decode_and_detect() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("test/texdds");
        let d = tmp("real");
        let (mut n, mut with_glyphs) = (0, 0);
        for e in fs::read_dir(&src).unwrap().map(|e| e.unwrap().path()) {
            if e.extension().and_then(|x| x.to_str()) != Some("tex") {
                continue;
            }
            n += 1;
            let tex = d.join(e.file_name().unwrap());
            fs::copy(&e, &tex).unwrap();
            crate::ktex::tex_to_dds(&tex).unwrap();
            let al = load_alpha(&tex.with_extension("dds")).unwrap();
            assert!(al.w > 0 && al.h > 0 && al.a.len() == al.w * al.h);
            if !detect(&al, None, 16, 3).is_empty() {
                with_glyphs += 1;
            }
        }
        assert!(n > 0);
        assert!(with_glyphs > 0, "жодна реальна текстура не дала гліфів");
    }
}
