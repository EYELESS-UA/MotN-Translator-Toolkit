use std::{cell::RefCell, path::PathBuf, rc::Rc};

use native_windows_gui as nwg;

use crate::{editor::Editor, process_file, R};

const WS_EX_ACCEPTFILES: u32 = 0x0000_0010;

fn action_label(p: &std::path::Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "txt" => "Імпорт  TXT → STR",
        "dds" => "Конвертувати  DDS → TEX",
        "tex" => "Конвертувати  TEX → DDS",
        "str" => "Експорт  STR → TXT",
        _ => "Виконати",
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn FreeConsole() -> i32;
}

/// `editor`: `Some(файл)` — одразу відкрити редактор гліфів (з DDS або без).
pub fn run(editor: Option<Option<PathBuf>>) -> R<()> {
    // GUI-режим: відкріплюємо консоль, щоб за вікном не висіло чорне вікно cmd
    unsafe { FreeConsole() };
    nwg::init()?;
    let mut font = nwg::Font::default();
    nwg::Font::builder().family("Segoe UI").size(18).build(&mut font)?;
    nwg::Font::set_global_default(Some(font));

    let mut window = nwg::Window::default();
    nwg::Window::builder()
        .size((560, 360))
        .title("MotN Translator Toolkit")
        .ex_flags(WS_EX_ACCEPTFILES)
        .build(&mut window)?;

    let mut hint = nwg::Label::default();
    nwg::Label::builder()
        .text("Перетягніть .str, .str.txt, .dds або .tex у вікно")
        .position((10, 10))
        .size((530, 24))
        .parent(&window)
        .build(&mut hint)?;

    let mut pick = nwg::Button::default();
    nwg::Button::builder().text("Обрати файл…").position((10, 44)).size((140, 30)).parent(&window).build(&mut pick)?;

    let mut go = nwg::Button::default();
    nwg::Button::builder().text("Виконати").position((160, 44)).size((200, 30)).enabled(false).parent(&window).build(&mut go)?;

    let mut glyph_btn = nwg::Button::default();
    nwg::Button::builder().text("Редактор гліфів…").position((370, 44)).size((170, 30)).parent(&window).build(&mut glyph_btn)?;

    let mut path_lbl = nwg::Label::default();
    nwg::Label::builder().text("файл не обрано").position((10, 84)).size((530, 24)).parent(&window).build(&mut path_lbl)?;

    let mut log = nwg::TextBox::default();
    nwg::TextBox::builder()
        .position((10, 116))
        .size((530, 195))
        .readonly(true)
        .flags(nwg::TextBoxFlags::VISIBLE | nwg::TextBoxFlags::VSCROLL | nwg::TextBoxFlags::AUTOVSCROLL)
        .parent(&window)
        .build(&mut log)?;

    let ed = Editor::build()?;
    let window = Rc::new(window);
    let (pick, go, path_lbl, log) = (Rc::new(pick), Rc::new(go), Rc::new(path_lbl), Rc::new(log));
    let glyph_btn = Rc::new(glyph_btn);
    let file: Rc<RefCell<Option<PathBuf>>> = Rc::default();

    let set_file = {
        let (go, path_lbl, file) = (go.clone(), path_lbl.clone(), file.clone());
        move |p: PathBuf| {
            path_lbl.set_text(&p.display().to_string());
            go.set_text(action_label(&p));
            go.set_enabled(true);
            *file.borrow_mut() = Some(p);
        }
    };

    let (w2, pick2, go2, log2, file2) = (window.clone(), pick.clone(), go.clone(), log.clone(), file.clone());
    let (glyph2, ed2) = (glyph_btn.clone(), ed.clone());
    let handler = nwg::full_bind_event_handler(&window.handle, move |evt, data, handle| {
        use nwg::Event as E;
        match evt {
            E::OnWindowClose if handle == w2.handle => nwg::stop_thread_dispatch(),
            E::OnFileDrop => {
                if let nwg::EventData::OnFileDrop(d) = data {
                    if let Some(p) = d.files().into_iter().next() {
                        set_file(PathBuf::from(p));
                    }
                }
            }
            E::OnButtonClick if handle == pick2.handle => {
                let mut dlg = nwg::FileDialog::default();
                if nwg::FileDialog::builder()
                    .title("Оберіть файл")
                    .action(nwg::FileDialogAction::Open)
                    .filters("Підтримувані(*.str;*.txt;*.dds;*.tex)|Усі(*.*)")
                    .build(&mut dlg)
                    .is_ok()
                    && dlg.run(Some(&w2.handle))
                {
                    if let Ok(p) = dlg.get_selected_item() {
                        set_file(PathBuf::from(p));
                    }
                }
            }
            E::OnButtonClick if handle == glyph2.handle => {
                let dds = file2
                    .borrow()
                    .clone()
                    .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("dds")));
                ed2.show(dds);
            }
            E::OnButtonClick if handle == go2.handle => {
                let Some(p) = file2.borrow().clone() else { return };
                let r = process_file(&p);
                let line = match r {
                    Ok(m) => m,
                    Err(e) => format!("Помилка: {e}"),
                };
                let old = log2.text();
                log2.set_text(&format!("{old}{}\r\n", line.replace('\n', "\r\n")));
            }
            _ => {}
        }
    });

    window.set_visible(true);
    if let Some(dds) = editor {
        ed.show(dds);
    }
    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
    Ok(())
}
