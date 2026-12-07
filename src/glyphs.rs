//! Логіка ручного вибору гліфів: набір прямокутників з призначеними символами,
//! вид (масштаб/зсув) та рендер атласу в RGB/BMP. Без залежностей від UI.

use crate::fnt::{bbox_in, detect, overlaps, reading_order_idx, Alpha, Rect};

pub const CW: usize = 800;
pub const CH: usize = 700;
const MIN_ZOOM: f32 = 0.05;
const MAX_ZOOM: f32 = 40.0;

// ───────────── Набір гліфів ─────────────
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub r: Rect,
    pub id: Option<i32>,
}

pub struct GlyphSet {
    pub al: Alpha,
    pub items: Vec<Item>,
    pub selected: Option<usize>,
}

/// Текст символу для показу: 'А' U+0410
pub fn show_char(id: i32) -> String {
    match char::from_u32(id as u32) {
        Some(c) if !c.is_control() && !c.is_whitespace() => format!("'{c}' U+{id:04X}"),
        _ => format!("U+{id:04X}"),
    }
}

/// Розбирає введений користувачем символ: один символ, `U+0410`, `0x410` або десяткове число.
pub fn parse_char(text: &str) -> Option<i32> {
    let mut it = text.chars();
    if let (Some(c), None) = (it.next(), it.next()) {
        return Some(c as i32); // у т.ч. пробіл
    }
    let t = text.trim();
    let n = if let Some(h) = t.strip_prefix("U+").or_else(|| t.strip_prefix("u+")).or_else(|| t.strip_prefix("0x")) {
        i32::from_str_radix(h, 16).ok()?
    } else {
        t.parse::<i32>().ok()?
    };
    (n > 0 && char::from_u32(n as u32).is_some()).then_some(n)
}

impl GlyphSet {
    pub fn new(al: Alpha) -> Self {
        GlyphSet { al, items: Vec::new(), selected: None }
    }

    fn resort(&mut self) {
        let sel = self.selected.and_then(|i| self.items.get(i)).map(|it| it.r);
        let rects: Vec<Rect> = self.items.iter().map(|it| it.r).collect();
        let order = reading_order_idx(&rects);
        self.items = order.into_iter().map(|i| self.items[i].clone()).collect();
        self.selected = sel.and_then(|r| self.items.iter().position(|it| it.r == r));
    }

    /// Автоматичний пошук (скидає всі ручні правки).
    pub fn detect(&mut self, grid: Option<(i32, i32)>, thr: u8, min_px: usize) {
        self.items = detect(&self.al, grid, thr, min_px).into_iter().map(|r| Item { r, id: None }).collect();
        self.selected = None;
    }

    /// Прямокутник під точкою (найменший за площею, якщо їх кілька).
    pub fn pick(&self, x: i32, y: i32) -> Option<usize> {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, it)| x >= it.r.x && x < it.r.x + it.r.w && y >= it.r.y && y < it.r.y + it.r.h)
            .min_by_key(|(_, it)| it.r.w as i64 * it.r.h as i64)
            .map(|(i, _)| i)
    }

    pub fn select(&mut self, i: Option<usize>) {
        self.selected = i.filter(|&i| i < self.items.len());
    }

    /// Додає гліф вручну: область між двома кутами (включно), притиснута до чорнил.
    /// Прямокутники, які вона перекриває, замінюються (символ успадковується від першого з них).
    pub fn add_region(&mut self, a: (i32, i32), b: (i32, i32), thr: u8) -> Option<usize> {
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0) + 1);
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1) + 1);
        let r = bbox_in(&self.al, x0, y0, x1, y1, thr)?;
        let inherited = self.items.iter().filter(|it| overlaps(&it.r, &r)).find_map(|it| it.id);
        self.items.retain(|it| !overlaps(&it.r, &r));
        self.items.push(Item { r, id: inherited });
        self.selected = Some(self.items.len() - 1);
        self.resort();
        self.selected
    }

    pub fn delete(&mut self, i: usize) {
        if i < self.items.len() {
            self.items.remove(i);
        }
        self.selected = None;
    }

    /// Призначає символ; якщо він уже призначений іншому прямокутнику — забирає в нього.
    pub fn assign(&mut self, i: usize, id: Option<i32>) {
        if i >= self.items.len() {
            return;
        }
        if let Some(id) = id {
            for (j, it) in self.items.iter_mut().enumerate() {
                if j != i && it.id == Some(id) {
                    it.id = None;
                }
            }
        }
        self.items[i].id = id;
    }

    pub fn explicit(&self) -> Vec<(Rect, Option<i32>)> {
        self.items.iter().map(|it| (it.r, it.id)).collect()
    }

    pub fn describe(&self, i: usize) -> String {
        let it = &self.items[i];
        let ch = it.id.map(show_char).unwrap_or_else(|| "—".into());
        format!("#{:<3} {},{}  {}×{}  →  {}", i + 1, it.r.x, it.r.y, it.r.w, it.r.h, ch)
    }
}

// ───────────── Вид ─────────────
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub zoom: f32,
    pub ox: f32,
    pub oy: f32,
}

impl View {
    pub fn fit(w: usize, h: usize) -> View {
        let z = (CW as f32 / w as f32).min(CH as f32 / h as f32).clamp(MIN_ZOOM, MAX_ZOOM);
        View { zoom: z, ox: 0.0, oy: 0.0 }
    }

    fn to_atlas_f(&self, px: f32, py: f32) -> (f32, f32) {
        (self.ox + px / self.zoom, self.oy + py / self.zoom)
    }

    /// Піксель полотна -> піксель атласу
    pub fn to_atlas(&self, px: i32, py: i32) -> (i32, i32) {
        let (x, y) = self.to_atlas_f(px as f32, py as f32);
        (x.floor() as i32, y.floor() as i32)
    }

    /// Масштаб навколо точки полотна (точка атласу під курсором лишається на місці).
    pub fn zoom_at(&mut self, px: i32, py: i32, factor: f32) {
        let (ax, ay) = self.to_atlas_f(px as f32, py as f32);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.ox = ax - px as f32 / self.zoom;
        self.oy = ay - py as f32 / self.zoom;
    }

    pub fn pan(&mut self, dx: i32, dy: i32) {
        self.ox -= dx as f32 / self.zoom;
        self.oy -= dy as f32 / self.zoom;
    }

    pub fn is_visible(&self, r: &Rect) -> bool {
        let (vw, vh) = (CW as f32 / self.zoom, CH as f32 / self.zoom);
        r.x as f32 >= self.ox && r.y as f32 >= self.oy && (r.x + r.w) as f32 <= self.ox + vw && (r.y + r.h) as f32 <= self.oy + vh
    }

    pub fn center_on(&mut self, r: &Rect) {
        self.ox = r.x as f32 + r.w as f32 / 2.0 - CW as f32 / 2.0 / self.zoom;
        self.oy = r.y as f32 + r.h as f32 / 2.0 - CH as f32 / 2.0 / self.zoom;
    }
}

// ───────────── Рендер ─────────────
const BG: [u8; 3] = [32, 36, 46];
const OUTSIDE: [u8; 3] = [14, 14, 18];
const INK: [u8; 3] = [236, 236, 240];
const C_PLAIN: [u8; 3] = [232, 196, 40];
const C_ASSIGNED: [u8; 3] = [70, 200, 100];
const C_SELECTED: [u8; 3] = [255, 70, 70];
const C_RUBBER: [u8; 3] = [60, 200, 255];

fn set_px(buf: &mut [u8], x: i32, y: i32, c: [u8; 3]) {
    if x >= 0 && y >= 0 && (x as usize) < CW && (y as usize) < CH {
        let o = (y as usize * CW + x as usize) * 3;
        buf[o..o + 3].copy_from_slice(&c);
    }
}

fn frame(buf: &mut [u8], x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 3], thick: i32) {
    for t in 0..thick {
        for x in x0 - t..=x1 + t {
            set_px(buf, x, y0 - t, c);
            set_px(buf, x, y1 + t, c);
        }
        for y in y0 - t..=y1 + t {
            set_px(buf, x0 - t, y, c);
            set_px(buf, x1 + t, y, c);
        }
    }
}

/// Прямокутник атласу -> межі рамки на полотні (поза прямокутником).
fn canvas_box(v: &View, r: &Rect) -> (i32, i32, i32, i32) {
    let x0 = ((r.x as f32 - v.ox) * v.zoom).floor() as i32 - 1;
    let y0 = ((r.y as f32 - v.oy) * v.zoom).floor() as i32 - 1;
    let x1 = (((r.x + r.w) as f32 - v.ox) * v.zoom).ceil() as i32;
    let y1 = (((r.y + r.h) as f32 - v.oy) * v.zoom).ceil() as i32;
    (x0, y0, x1, y1)
}

/// Атлас (альфа) + рамки гліфів. RGB, зверху вниз, CW*CH*3 байтів.
pub fn render_base(set: &GlyphSet, v: &View) -> Vec<u8> {
    let al = &set.al;
    let mut buf = vec![0u8; CW * CH * 3];

    let range = |c: usize, o: f32| -> (i64, i64) {
        let a0 = (o + c as f32 / v.zoom).floor() as i64;
        let a1 = ((o + (c + 1) as f32 / v.zoom).ceil() as i64).max(a0 + 1);
        (a0, a1.min(a0 + 16))
    };
    let xr: Vec<(i64, i64)> = (0..CW).map(|c| range(c, v.ox)).collect();

    for cy in 0..CH {
        let (y0, y1) = range(cy, v.oy);
        for (cx, &(x0, x1)) in xr.iter().enumerate() {
            let o = (cy * CW + cx) * 3;
            if x0 >= al.w as i64 || y0 >= al.h as i64 || x1 <= 0 || y1 <= 0 {
                buf[o..o + 3].copy_from_slice(&OUTSIDE);
                continue;
            }
            let mut m = 0u8;
            for y in y0.max(0)..y1.min(al.h as i64) {
                let row = y as usize * al.w;
                for x in x0.max(0)..x1.min(al.w as i64) {
                    m = m.max(al.a[row + x as usize]);
                }
            }
            let t = m as u32;
            for k in 0..3 {
                buf[o + k] = ((BG[k] as u32 * (255 - t) + INK[k] as u32 * t) / 255) as u8;
            }
        }
    }

    for (i, it) in set.items.iter().enumerate() {
        if Some(i) == set.selected {
            continue;
        }
        let (x0, y0, x1, y1) = canvas_box(v, &it.r);
        frame(&mut buf, x0, y0, x1, y1, if it.id.is_some() { C_ASSIGNED } else { C_PLAIN }, 1);
    }
    if let Some(it) = set.selected.and_then(|i| set.items.get(i)) {
        let (x0, y0, x1, y1) = canvas_box(v, &it.r);
        frame(&mut buf, x0, y0, x1, y1, C_SELECTED, 2);
    }
    buf
}

/// Рамка виділення мишею (кути в координатах атласу, включно).
pub fn draw_rubber(buf: &mut [u8], v: &View, a: (i32, i32), b: (i32, i32)) {
    let r = Rect { x: a.0.min(b.0), y: a.1.min(b.1), w: (a.0 - b.0).abs() + 1, h: (a.1 - b.1).abs() + 1 };
    let (x0, y0, x1, y1) = canvas_box(v, &r);
    frame(buf, x0, y0, x1, y1, C_RUBBER, 1);
}

/// 24-бітний BMP (знизу вгору) з RGB-буфера.
pub fn to_bmp(rgb: &[u8], w: usize, h: usize) -> Vec<u8> {
    let row = (w * 3).div_ceil(4) * 4;
    let img = row * h;
    let mut out = Vec::with_capacity(54 + img);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + img) as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0; 4]); // BI_RGB
    out.extend_from_slice(&(img as u32).to_le_bytes());
    out.extend_from_slice(&[0; 16]);
    for y in (0..h).rev() {
        let start = out.len();
        for x in 0..w {
            let o = (y * w + x) * 3;
            out.extend_from_slice(&[rgb[o + 2], rgb[o + 1], rgb[o]]);
        }
        out.resize(start + row, 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fnt::tests::sample_alpha;

    fn set() -> GlyphSet {
        let mut s = GlyphSet::new(sample_alpha());
        s.detect(None, 16, 3);
        s
    }

    fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn parse_char_variants() {
        assert_eq!(parse_char("А"), Some(0x410));
        assert_eq!(parse_char(" "), Some(32)); // пробіл — теж символ
        assert_eq!(parse_char("U+0410"), Some(0x410));
        assert_eq!(parse_char("u+410"), Some(0x410));
        assert_eq!(parse_char("0x410"), Some(0x410));
        assert_eq!(parse_char(" 1040 "), Some(1040));
        assert_eq!(parse_char(""), None);
        assert_eq!(parse_char("abc"), None);
        assert_eq!(parse_char("U+D800"), None); // сурогат — не символ
        assert_eq!(parse_char("0"), Some(48)); // один символ завжди береться буквально
        assert_eq!(parse_char("7"), Some(55));
        assert_eq!(parse_char("00"), None); // код 0 недопустимий
        assert_eq!(show_char(0x410), "'А' U+0410");
        assert_eq!(show_char(32), "U+0020");
    }

    #[test]
    fn pick_prefers_smallest_and_misses_empty_space() {
        let s = set();
        let i = s.pick(11 - 9, 15).unwrap(); // піксель літери A
        assert_eq!(s.items[i].r, r(2, 10, 8, 10));
        assert_eq!(s.pick(60, 30), None);
        // вкладені прямокутники: береться менший
        let mut s = set();
        s.items.push(Item { r: r(0, 0, 64, 32), id: None });
        let i = s.pick(3, 11).unwrap();
        assert_eq!(s.items[i].r, r(2, 10, 8, 10));
        assert_eq!(s.items[s.pick(60, 30).unwrap()].r, r(0, 0, 64, 32));
    }

    #[test]
    fn manual_region_merges_dot_with_stem_and_inherits_id() {
        let mut s = set();
        assert_eq!(s.items.len(), 4);
        let stem = s.pick(41, 15).unwrap();
        s.assign(stem, Some('і' as i32));
        // користувач обводить і крапку, і стовпчик
        let idx = s.add_region((38, 2), (46, 24), 16).unwrap();
        assert_eq!(s.items.len(), 3);
        assert_eq!(s.items[idx].r, r(40, 4, 3, 16));
        assert_eq!(s.items[idx].id, Some('і' as i32)); // символ успадковано
        assert_eq!(s.selected, Some(idx));
        // порожня область нічого не додає
        assert_eq!(s.add_region((50, 20), (60, 30), 16), None);
        assert_eq!(s.items.len(), 3);
        // кути можна задати в довільному порядку й за межами атласу
        let idx = s.add_region((100, 100), (-5, -5), 16);
        assert!(idx.is_some());
        assert_eq!(s.items.len(), 1); // область накрила все -> усе замінено одним прямокутником
    }

    #[test]
    fn assign_is_unique_and_delete_works() {
        let mut s = set();
        s.assign(0, Some(65));
        s.assign(1, Some(65)); // забирає символ у першого
        assert_eq!(s.items[0].id, None);
        assert_eq!(s.items[1].id, Some(65));
        s.assign(99, Some(1)); // поза межами — ігнорується
        s.assign(1, None);
        assert_eq!(s.items[1].id, None);
        s.select(Some(2));
        s.delete(2);
        assert_eq!(s.items.len(), 3);
        assert_eq!(s.selected, None);
        s.select(Some(50));
        assert_eq!(s.selected, None);
        assert_eq!(s.explicit().len(), 3);
    }

    #[test]
    fn selection_survives_resort() {
        let mut s = set();
        let i = s.pick(3, 11).unwrap();
        s.select(Some(i));
        let sel = s.items[i].r;
        s.add_region((20, 12), (25, 20), 16); // додає/замінює B і пересортовує
        assert!(s.selected.is_some());
        assert_ne!(s.items[s.selected.unwrap()].r, sel); // тепер вибрано новододаний
        // describe не панікує
        assert!(s.describe(0).contains('#'));
    }

    #[test]
    fn view_zoom_pan_and_mapping() {
        let mut v = View::fit(64, 32);
        assert!((v.zoom - 12.5).abs() < 1e-3); // 800/64
        assert_eq!(v.to_atlas(0, 0), (0, 0));
        assert_eq!(v.to_atlas(25, 13), (2, 1));
        // зум навколо курсора: точка атласу під курсором не змінюється
        let before = v.to_atlas(300, 200);
        v.zoom_at(300, 200, 2.0);
        assert!((v.zoom - 25.0).abs() < 1e-3);
        assert_eq!(v.to_atlas(300, 200), before);
        // межі зуму
        for _ in 0..50 {
            v.zoom_at(0, 0, 3.0);
        }
        assert!(v.zoom <= 40.0 + 1e-3);
        for _ in 0..80 {
            v.zoom_at(0, 0, 0.3);
        }
        assert!(v.zoom >= 0.05 - 1e-6);
        // зсув: тягнемо вправо -> вид іде вліво
        let mut v = View::fit(64, 32);
        v.zoom_at(0, 0, 4.0);
        let ox = v.ox;
        v.pan(50, 0);
        assert!(v.ox < ox);
        // center_on/is_visible
        let rr = r(40, 10, 3, 10);
        v.center_on(&rr);
        assert!(v.is_visible(&rr));
    }

    #[test]
    fn render_draws_ink_and_frames() {
        let mut s = set();
        let v = View::fit(64, 32); // zoom 12.5
        let px = |buf: &[u8], x: usize, y: usize| -> [u8; 3] {
            let o = (y * CW + x) * 3;
            [buf[o], buf[o + 1], buf[o + 2]]
        };
        let buf = render_base(&s, &v);
        assert_eq!(buf.len(), CW * CH * 3);
        // всередині літери A (атлас 5,15 -> полотно ~ 69,181): чорнила (світло), поза атласом (y > 32*12.5=400): темно
        assert_eq!(px(&buf, 69, 181), [236, 236, 240]);
        assert_eq!(px(&buf, 700, 650), [14, 14, 18]);
        // рамка без символу — жовта: ліва межа A при x=2 -> 25-1=24
        assert_eq!(px(&buf, 24, 181), [232, 196, 40]);
        // призначений символ — зелена рамка; вибраний — червона
        s.assign(s.pick(3, 11).unwrap(), Some(65));
        let g = render_base(&s, &v);
        assert_eq!(px(&g, 24, 181), [70, 200, 100]);
        s.select(s.pick(3, 11));
        let sel = render_base(&s, &v);
        assert_eq!(px(&sel, 24, 181), [255, 70, 70]);
        // рамка виділення мишею
        let mut b = sel.clone();
        draw_rubber(&mut b, &v, (30, 5), (35, 8));
        assert_ne!(b, sel);
    }

    #[test]
    fn render_handles_extreme_views() {
        let s = set();
        for (z, ox, oy) in [(0.05f32, -100.0f32, -100.0f32), (40.0, 60.0, 30.0), (1.0, 1000.0, 1000.0), (0.3, 0.0, 0.0)] {
            let v = View { zoom: z, ox, oy };
            let b = render_base(&s, &v);
            assert_eq!(b.len(), CW * CH * 3);
        }
    }

    #[test]
    fn bmp_layout_is_bottom_up_bgr() {
        // 3x2: верхній рядок червоний, нижній синій; рядок 9 байтів -> 12 з вирівнюванням
        let rgb = [255, 0, 0, 255, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0, 255, 0, 0, 255];
        let b = to_bmp(&rgb, 3, 2);
        assert_eq!(&b[..2], b"BM");
        assert_eq!(b.len(), 54 + 12 * 2);
        assert_eq!(u32::from_le_bytes(b[2..6].try_into().unwrap()) as usize, b.len());
        assert_eq!(i32::from_le_bytes(b[18..22].try_into().unwrap()), 3);
        assert_eq!(i32::from_le_bytes(b[22..26].try_into().unwrap()), 2);
        assert_eq!(&b[54..57], &[255, 0, 0]); // нижній рядок першим, BGR: синій
        assert_eq!(&b[54 + 12..54 + 15], &[0, 0, 255]); // верхній: червоний у BGR
        // повний кадр полотна: ширина 800*3 кратна 4 -> без вирівнювання
        let full = to_bmp(&vec![0u8; CW * CH * 3], CW, CH);
        assert_eq!(full.len(), 54 + CW * 3 * CH);
    }
}
