//! Вікно редактора гліфів: ручний вибір прямокутників на атласі DDS,
//! призначення символів і експорт у .fnt.

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use native_windows_gui as nwg;

use crate::{
    fnt::{self, Params},
    glyphs::{self, parse_char, GlyphSet, View, CH, CW},
    R,
};

const CANVAS: (i32, i32) = (10, 10);
const PX: i32 = 830; // початок правої панелі

enum Drag {
    Select { start: (i32, i32), cur: (i32, i32) },
    Pan { last: (i32, i32) },
}

#[derive(Default)]
struct St {
    set: Option<GlyphSet>,
    view: Option<View>,
    drag: Option<Drag>,
    base: Option<Vec<u8>>, // кеш рендеру без рамки виділення
    dds: Option<PathBuf>,
    template: Option<PathBuf>,
    chars: Option<PathBuf>,
}

pub struct Editor {
    pub window: nwg::Window,
    canvas: nwg::ImageFrame,
    bitmap: RefCell<Option<nwg::Bitmap>>,
    open_btn: nwg::Button,
    path_lbl: nwg::Label,
    thr_in: nwg::TextInput,
    minpx_in: nwg::TextInput,
    grid_in: nwg::TextInput,
    detect_btn: nwg::Button,
    zin_btn: nwg::Button,
    zout_btn: nwg::Button,
    fit_btn: nwg::Button,
    list: nwg::ListBox<String>,
    info_lbl: nwg::Label,
    char_in: nwg::TextInput,
    assign_btn: nwg::Button,
    clear_btn: nwg::Button,
    del_btn: nwg::Button,
    tpl_btn: nwg::Button,
    tpl_x: nwg::Button,
    tpl_lbl: nwg::Label,
    chars_btn: nwg::Button,
    chars_x: nwg::Button,
    chars_lbl: nwg::Label,
    save_btn: nwg::Button,
    log: nwg::TextBox,
    _labels: Vec<nwg::Label>,
    st: RefCell<St>,
    handler: RefCell<Option<nwg::EventHandler>>,
}

fn button(p: &nwg::Window, t: &str, x: i32, y: i32, w: i32, h: i32) -> R<nwg::Button> {
    let mut b = nwg::Button::default();
    nwg::Button::builder().text(t).position((x, y)).size((w, h)).parent(p).build(&mut b)?;
    Ok(b)
}

fn label(p: &nwg::Window, t: &str, x: i32, y: i32, w: i32, h: i32) -> R<nwg::Label> {
    let mut l = nwg::Label::default();
    nwg::Label::builder().text(t).position((x, y)).size((w, h)).parent(p).build(&mut l)?;
    Ok(l)
}

fn input(p: &nwg::Window, t: &str, x: i32, y: i32, w: i32) -> R<nwg::TextInput> {
    let mut i = nwg::TextInput::default();
    nwg::TextInput::builder().text(t).position((x, y)).size((w, 26)).parent(p).build(&mut i)?;
    Ok(i)
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

impl Editor {
    pub fn build() -> R<Rc<Editor>> {
        let mut window = nwg::Window::default();
        nwg::Window::builder()
            .size((1200, 780))
            .title("MotN Translator Toolkit — редактор гліфів")
            .flags(nwg::WindowFlags::MAIN_WINDOW)
            .center(true)
            .build(&mut window)?;

        let mut canvas = nwg::ImageFrame::default();
        nwg::ImageFrame::builder()
            .position(CANVAS)
            .size((CW as i32, CH as i32))
            .parent(&window)
            .build(&mut canvas)?;

        let w = &window;
        let mut labels: Vec<nwg::Label> = Vec::new();
        let open_btn = button(w, "Відкрити DDS…", PX, 10, 150, 28)?;
        let path_lbl = label(w, "файл не обрано", PX + 160, 14, 180, 22)?;

        labels.push(label(w, "Поріг:", PX, 52, 44, 22)?);
        let thr_in = input(w, "16", PX + 46, 48, 40)?;
        labels.push(label(w, "Мін. пікс.:", PX + 96, 52, 70, 22)?);
        let minpx_in = input(w, "3", PX + 168, 48, 40)?;
        labels.push(label(w, "Сітка:", PX + 218, 52, 44, 22)?);
        let grid_in = input(w, "", PX + 262, 48, 70)?;

        let detect_btn = button(w, "Знайти гліфи автоматично", PX, 82, 190, 28)?;
        let zin_btn = button(w, "+", PX + 200, 82, 34, 28)?;
        let zout_btn = button(w, "−", PX + 238, 82, 34, 28)?;
        let fit_btn = button(w, "Вмістити", PX + 276, 82, 64, 28)?;

        labels.push(label(w, "Гліфи (список, або клік на зображенні):", PX, 118, 340, 22)?);
        let mut list = nwg::ListBox::<String>::default();
        nwg::ListBox::builder().position((PX, 142)).size((340, 230)).parent(w).build(&mut list)?;
        let info_lbl = label(w, "", PX, 378, 340, 22)?;

        labels.push(label(w, "Символ:", PX, 412, 56, 22)?);
        let char_in = input(w, "", PX + 58, 408, 70)?;
        let assign_btn = button(w, "Призначити", PX + 134, 406, 100, 28)?;
        let clear_btn = button(w, "Скинути", PX + 240, 406, 100, 28)?;
        let del_btn = button(w, "Видалити вибраний гліф", PX, 440, 340, 28)?;

        let tpl_btn = button(w, "Шаблон .fnt…", PX, 482, 120, 28)?;
        let tpl_x = button(w, "×", PX + 126, 482, 26, 28)?;
        let tpl_lbl = label(w, "(без шаблону)", PX + 160, 487, 180, 22)?;
        let chars_btn = button(w, "Файл символів…", PX, 516, 120, 28)?;
        let chars_x = button(w, "×", PX + 126, 516, 26, 28)?;
        let chars_lbl = label(w, "(не задано)", PX + 160, 521, 180, 22)?;

        let save_btn = button(w, "Зберегти .fnt…", PX, 556, 340, 34)?;

        let mut log = nwg::TextBox::default();
        nwg::TextBox::builder()
            .position((PX, 600))
            .size((340, 130))
            .readonly(true)
            .flags(nwg::TextBoxFlags::VISIBLE | nwg::TextBoxFlags::VSCROLL | nwg::TextBoxFlags::AUTOVSCROLL)
            .parent(w)
            .build(&mut log)?;

        labels.push(label(
            w,
            "ЛКМ-клік — вибрати · ЛКМ-перетягування — виділити гліф вручну · ПКМ-перетягування — пересунути · колесо — масштаб",
            10,
            718,
            800,
            22,
        )?);

        let ed = Rc::new(Editor {
            window,
            canvas,
            bitmap: RefCell::new(None),
            open_btn,
            path_lbl,
            thr_in,
            minpx_in,
            grid_in,
            detect_btn,
            zin_btn,
            zout_btn,
            fit_btn,
            list,
            info_lbl,
            char_in,
            assign_btn,
            clear_btn,
            del_btn,
            tpl_btn,
            tpl_x,
            tpl_lbl,
            chars_btn,
            chars_x,
            chars_lbl,
            save_btn,
            log,
            _labels: labels,
            st: RefCell::new(St::default()),
            handler: RefCell::new(None),
        });

        let weak = Rc::downgrade(&ed);
        let h = nwg::full_bind_event_handler(&ed.window.handle, move |evt, data, handle| {
            if let Some(ed) = weak.upgrade() {
                ed.on_event(evt, data, handle);
            }
        });
        *ed.handler.borrow_mut() = Some(h);
        Ok(ed)
    }

    pub fn show(&self, dds: Option<PathBuf>) {
        self.window.set_visible(true);
        self.window.set_focus();
        if let Some(p) = dds {
            self.open_dds(&p);
        }
    }

    // ───── допоміжне ─────
    fn log(&self, msg: &str) {
        let old = self.log.text();
        self.log.set_text(&format!("{old}{}\r\n", msg.replace('\n', "\r\n")));
    }

    fn pick_file(&self, title: &str, filters: &str, save: bool) -> Option<PathBuf> {
        let mut dlg = nwg::FileDialog::default();
        let action = if save { nwg::FileDialogAction::Save } else { nwg::FileDialogAction::Open };
        nwg::FileDialog::builder().title(title).action(action).filters(filters).build(&mut dlg).ok()?;
        if dlg.run(Some(&self.window.handle)) {
            dlg.get_selected_item().ok().map(PathBuf::from)
        } else {
            None
        }
    }

    fn cursor_in_canvas(&self) -> (i32, i32) {
        let (x, y) = nwg::GlobalCursor::local_position(&self.window, None);
        (x - CANVAS.0, y - CANVAS.1)
    }

    fn inside(p: (i32, i32)) -> bool {
        p.0 >= 0 && p.1 >= 0 && p.0 < CW as i32 && p.1 < CH as i32
    }

    fn params(&self) -> (u8, usize, Option<(i32, i32)>) {
        let thr = self.thr_in.text().trim().parse().unwrap_or(16);
        let min_px = self.minpx_in.text().trim().parse().unwrap_or(3);
        let grid = self.grid_in.text().trim().split_once(['x', 'X']).and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)));
        (thr, min_px, grid)
    }

    // ───── стан → екран ─────
    fn redraw(&self, rubber: Option<((i32, i32), (i32, i32))>) {
        let bmp = {
            let mut guard = self.st.borrow_mut();
            let St { set, view, base, .. } = &mut *guard;
            let (Some(set), Some(view)) = (set.as_ref(), view.as_ref()) else { return };
            let base = base.get_or_insert_with(|| glyphs::render_base(set, view));
            let mut buf = base.clone();
            if let Some((a, b)) = rubber {
                glyphs::draw_rubber(&mut buf, view, view.to_atlas(a.0, a.1), view.to_atlas(b.0, b.1));
            }
            glyphs::to_bmp(&buf, CW, CH)
        };
        if let Ok(b) = nwg::Bitmap::from_bin(&bmp) {
            self.canvas.set_bitmap(Some(&b));
            *self.bitmap.borrow_mut() = Some(b);
        }
    }

    fn invalidate(&self) {
        self.st.borrow_mut().base = None;
    }

    fn refresh_list(&self) {
        let (rows, sel, info) = {
            let st = self.st.borrow();
            let Some(set) = st.set.as_ref() else { return };
            let rows: Vec<String> = (0..set.items.len()).map(|i| set.describe(i)).collect();
            let info = set.selected.map(|i| set.describe(i)).unwrap_or_else(|| "Гліф не вибрано".into());
            (rows, set.selected, info)
        };
        self.list.set_collection(rows);
        self.list.set_selection(sel);
        self.info_lbl.set_text(&info);
    }

    fn update_all(&self) {
        self.invalidate();
        self.refresh_list();
        self.redraw(None);
    }

    // ───── дії ─────
    pub fn open_dds(&self, path: &Path) {
        match fnt::load_alpha(path) {
            Ok(al) => {
                let (w, h) = (al.w, al.h);
                let (thr, min_px, grid) = self.params();
                let mut set = GlyphSet::new(al);
                set.detect(grid, thr, min_px);
                let n = set.items.len();
                {
                    let mut st = self.st.borrow_mut();
                    st.set = Some(set);
                    st.view = Some(View::fit(w, h));
                    st.dds = Some(path.to_path_buf());
                    st.drag = None;
                }
                self.path_lbl.set_text(&file_name(path));
                self.log(&format!("Атлас {w}x{h}: знайдено гліфів {n}"));
                self.update_all();
            }
            Err(e) => self.log(&format!("Помилка: {e}")),
        }
    }

    fn detect_again(&self) {
        let (thr, min_px, grid) = self.params();
        let n = {
            let mut st = self.st.borrow_mut();
            let Some(set) = st.set.as_mut() else { return };
            set.detect(grid, thr, min_px);
            set.items.len()
        };
        self.log(&format!("Автопошук: {n} гліфів (ручні правки скинуто)"));
        self.update_all();
    }

    fn zoom_center(&self, factor: f32) {
        {
            let mut st = self.st.borrow_mut();
            if let Some(v) = st.view.as_mut() {
                v.zoom_at(CW as i32 / 2, CH as i32 / 2, factor);
            }
            st.base = None;
        }
        self.redraw(None);
    }

    fn fit(&self) {
        {
            let mut st = self.st.borrow_mut();
            let Some(set) = st.set.as_ref() else { return };
            let v = View::fit(set.al.w, set.al.h);
            st.view = Some(v);
            st.base = None;
        }
        self.redraw(None);
    }

    fn assign(&self, clear: bool) {
        let id = if clear {
            None
        } else {
            match parse_char(&self.char_in.text()) {
                Some(id) => Some(id),
                None => {
                    self.log("Введіть один символ, або U+0410, або код (0x410 / 1040)");
                    return;
                }
            }
        };
        {
            let mut st = self.st.borrow_mut();
            let Some(set) = st.set.as_mut() else { return };
            let Some(i) = set.selected else {
                drop(st);
                self.log("Спершу виберіть гліф");
                return;
            };
            set.assign(i, id);
        }
        if !clear {
            // зручність: після призначення вибираємо наступний гліф без символу
            let next = {
                let st = self.st.borrow();
                let set = st.set.as_ref().unwrap();
                let from = set.selected.unwrap_or(0);
                (1..=set.items.len()).map(|d| (from + d) % set.items.len()).find(|&j| set.items[j].id.is_none())
            };
            if let Some(j) = next {
                self.select(Some(j), true);
                self.char_in.set_text("");
                self.char_in.set_focus();
                return;
            }
        }
        self.update_all();
    }

    fn select(&self, i: Option<usize>, center: bool) {
        {
            let mut st = self.st.borrow_mut();
            let St { set, view, .. } = &mut *st;
            let Some(set) = set.as_mut() else { return };
            set.select(i);
            if let (true, Some(v), Some(it)) = (center, view.as_mut(), set.selected.and_then(|i| set.items.get(i))) {
                if !v.is_visible(&it.r) {
                    v.center_on(&it.r);
                }
            }
        }
        self.update_all();
    }

    fn delete_selected(&self) {
        {
            let mut st = self.st.borrow_mut();
            let Some(set) = st.set.as_mut() else { return };
            let Some(i) = set.selected else { return };
            set.delete(i);
        }
        self.update_all();
    }

    fn save(&self) {
        let (dds, tpl_path, chars_path) = {
            let st = self.st.borrow();
            (st.dds.clone(), st.template.clone(), st.chars.clone())
        };
        let Some(dds) = dds else {
            self.log("Спершу відкрийте DDS");
            return;
        };
        let Some(mut out) = self.pick_file("Зберегти .fnt", "BMFont(*.fnt)|Усі(*.*)", true) else { return };
        if out.extension().is_none() {
            out.set_extension("fnt");
        }
        let res: R<fnt::Output> = (|| {
            let tpl = tpl_path.as_ref().map(fs::read_to_string).transpose()?;
            let chars = chars_path.as_ref().map(fs::read_to_string).transpose()?;
            let st = self.st.borrow();
            let set = st.set.as_ref().ok_or("Немає даних")?;
            let rects = set.explicit();
            let name = file_name(&dds);
            let r = fnt::build(&fnt::Input {
                al: &set.al,
                rects: &rects,
                template: tpl.as_deref(),
                chars: chars.as_deref(),
                page_file: None,
                dds_name: &name,
                p: &Params::default(),
            })?;
            fs::write(&out, &r.xml)?;
            Ok(r)
        })();
        match res {
            Ok(r) => {
                for l in &r.log {
                    self.log(l);
                }
                self.log(&format!("Готово: {} ({} символів, {} кернінгів)", out.display(), r.glyphs, r.kernings));
            }
            Err(e) => self.log(&format!("Помилка: {e}")),
        }
    }

    // ───── миша ─────
    fn mouse_down(&self, right: bool) {
        let p = self.cursor_in_canvas();
        if !Self::inside(p) {
            return;
        }
        let mut st = self.st.borrow_mut();
        if st.set.is_none() {
            return;
        }
        st.drag = Some(if right { Drag::Pan { last: p } } else { Drag::Select { start: p, cur: p } });
    }

    fn mouse_move(&self) {
        let p = self.cursor_in_canvas();
        enum A {
            None,
            Rubber((i32, i32), (i32, i32)),
            Pan,
        }
        let act = {
            let mut guard = self.st.borrow_mut();
            let St { drag, view, base, .. } = &mut *guard;
            match drag {
                Some(Drag::Select { start, cur }) => {
                    *cur = p;
                    if (start.0 - p.0).abs() >= 4 || (start.1 - p.1).abs() >= 4 {
                        A::Rubber(*start, p)
                    } else {
                        A::None
                    }
                }
                Some(Drag::Pan { last }) => {
                    if let Some(v) = view.as_mut() {
                        v.pan(p.0 - last.0, p.1 - last.1);
                        *base = None;
                    }
                    *last = p;
                    A::Pan
                }
                None => A::None,
            }
        };
        match act {
            A::Rubber(a, b) => self.redraw(Some((a, b))),
            A::Pan => self.redraw(None),
            A::None => {}
        }
    }

    fn mouse_up(&self, right: bool) {
        let drag = self.st.borrow_mut().drag.take();
        match drag {
            Some(Drag::Select { start, cur }) if !right => {
                let moved = (start.0 - cur.0).abs() >= 4 || (start.1 - cur.1).abs() >= 4;
                let thr = self.params().0;
                let mut msg = None;
                {
                    let mut st = self.st.borrow_mut();
                    let St { set, view, .. } = &mut *st;
                    let (Some(set), Some(view)) = (set.as_mut(), view.as_ref()) else { return };
                    let a = view.to_atlas(start.0, start.1);
                    if moved {
                        let b = view.to_atlas(cur.0, cur.1);
                        if set.add_region(a, b, thr).is_none() {
                            msg = Some("У виділеній області немає пікселів вище порога");
                        }
                    } else {
                        let hit = set.pick(a.0, a.1);
                        set.select(hit);
                    }
                }
                if let Some(m) = msg {
                    self.log(m);
                }
                self.update_all();
            }
            Some(Drag::Pan { .. }) => self.redraw(None),
            _ => {}
        }
    }

    fn wheel(&self, delta: i32) {
        let mut p = self.cursor_in_canvas();
        if !Self::inside(p) {
            p = (CW as i32 / 2, CH as i32 / 2);
        }
        let f = 1.25f32.powf(delta as f32 / 120.0);
        {
            let mut st = self.st.borrow_mut();
            if let Some(v) = st.view.as_mut() {
                v.zoom_at(p.0, p.1, f);
            }
            st.base = None;
        }
        self.redraw(None);
    }

    // ───── події ─────
    fn on_event(&self, evt: nwg::Event, data: nwg::EventData, handle: nwg::ControlHandle) {
        use nwg::Event as E;
        let on_canvas = handle == self.window.handle || handle == self.canvas.handle;
        match evt {
            E::OnWindowClose if handle == self.window.handle => {
                if let nwg::EventData::OnWindowClose(d) = data {
                    d.close(false); // не знищуємо вікно, лише ховаємо
                }
                self.window.set_visible(false);
            }
            E::OnMousePress(nwg::MousePressEvent::MousePressLeftDown) if on_canvas => self.mouse_down(false),
            E::OnMousePress(nwg::MousePressEvent::MousePressRightDown) if on_canvas => self.mouse_down(true),
            E::OnMousePress(nwg::MousePressEvent::MousePressLeftUp) if on_canvas => self.mouse_up(false),
            E::OnMousePress(nwg::MousePressEvent::MousePressRightUp) if on_canvas => self.mouse_up(true),
            E::OnMouseMove if on_canvas => self.mouse_move(),
            E::OnMouseWheel if on_canvas => {
                if let nwg::EventData::OnMouseWheel(d) = data {
                    self.wheel(d);
                }
            }
            E::OnListBoxSelect if handle == self.list.handle => {
                let i = self.list.selection();
                self.select(i, true);
            }
            E::OnButtonClick => {
                if handle == self.open_btn.handle {
                    if let Some(p) = self.pick_file("Оберіть DDS", "DDS(*.dds)|Усі(*.*)", false) {
                        self.open_dds(&p);
                    }
                } else if handle == self.detect_btn.handle {
                    self.detect_again();
                } else if handle == self.zin_btn.handle {
                    self.zoom_center(1.5);
                } else if handle == self.zout_btn.handle {
                    self.zoom_center(1.0 / 1.5);
                } else if handle == self.fit_btn.handle {
                    self.fit();
                } else if handle == self.assign_btn.handle {
                    self.assign(false);
                } else if handle == self.clear_btn.handle {
                    self.assign(true);
                } else if handle == self.del_btn.handle {
                    self.delete_selected();
                } else if handle == self.tpl_btn.handle {
                    if let Some(p) = self.pick_file("Оберіть шаблон .fnt", "BMFont(*.fnt)|Усі(*.*)", false) {
                        self.tpl_lbl.set_text(&file_name(&p));
                        self.st.borrow_mut().template = Some(p);
                    }
                } else if handle == self.tpl_x.handle {
                    self.tpl_lbl.set_text("(без шаблону)");
                    self.st.borrow_mut().template = None;
                } else if handle == self.chars_btn.handle {
                    if let Some(p) = self.pick_file("Оберіть файл символів", "Текст(*.txt)|Усі(*.*)", false) {
                        self.chars_lbl.set_text(&file_name(&p));
                        self.st.borrow_mut().chars = Some(p);
                    }
                } else if handle == self.chars_x.handle {
                    self.chars_lbl.set_text("(не задано)");
                    self.st.borrow_mut().chars = None;
                } else if handle == self.save_btn.handle {
                    self.save();
                }
            }
            _ => {}
        }
    }
}
