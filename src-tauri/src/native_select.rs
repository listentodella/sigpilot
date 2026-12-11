use crate::CommandResult;
use gtk::prelude::*;
use serde::Deserialize;
use std::cell::RefCell;

thread_local! {
    static SELECT_STYLE: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

#[derive(Deserialize)]
pub struct SelectPalette {
    background: [u8; 4],
    border: [u8; 4],
    text: [u8; 4],
    selected: [u8; 4],
}

fn gtk_color([red, green, blue, alpha]: [u8; 4]) -> String {
    format!("rgba({red}, {green}, {blue}, {})", f64::from(alpha) / 255.0)
}

#[tauri::command]
pub fn set_linux_select_theme(palette: SelectPalette) -> CommandResult<()> {
    if !gtk::is_initialized_main_thread() {
        return Err("The select theme requires the GTK thread".into());
    }
    let background = gtk_color(palette.background);
    let border = gtk_color(palette.border);
    let text = gtk_color(palette.text);
    let selected = gtk_color(palette.selected);
    let css = format!(
        "webkitwebview window scrolledwindow.frame {{
            background-color: {background};
            background-image: none;
            border-color: {border};
        }}
        webkitwebview window treeview.view {{
            background-color: {background};
            background-image: none;
            color: {text};
        }}
        webkitwebview window treeview.view:selected {{
            background-color: {selected};
            color: {text};
        }}
        webkitwebview window treeview.view:disabled {{
            color: alpha({text}, 0.55);
        }}"
    );
    SELECT_STYLE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some(provider) = slot.as_ref() {
            return provider
                .load_from_data(css.as_bytes())
                .map_err(|error| error.to_string());
        }
        let screen = gtk::gdk::Screen::default().ok_or("No GTK screen is available")?;
        let provider = gtk::CssProvider::new();
        provider
            .load_from_data(css.as_bytes())
            .map_err(|error| error.to_string())?;
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        *slot = Some(provider);
        Ok(())
    })
}
