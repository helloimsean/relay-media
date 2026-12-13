use eframe::egui::{Context, ViewportCommand as V};
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem},
};
pub fn startup(on: bool) -> io::Result<()> {
    let (key, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
    if on {
        key.set_value(
            "RelayMedia",
            &format!("\"{}\"", std::env::current_exe()?.display()),
        )
    } else {
        match key.delete_value("RelayMedia") {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    }
}
pub fn tray(ctx: Context, quit: Arc<AtomicBool>) -> Result<TrayIcon, Box<dyn std::error::Error>> {
    let menu = Menu::new();
    let show = MenuItem::new("Open Relay Media", true, None);
    let exit = MenuItem::new("Quit", true, None);
    menu.append_items(&[&show, &exit])?;
    let exit_id = exit.id().clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        ctx.send_viewport_cmd(V::Visible(true));
        ctx.send_viewport_cmd(V::Minimized(false));
        if event.id == exit_id {
            quit.store(true, Ordering::Release);
            ctx.send_viewport_cmd(V::Close)
        } else {
            ctx.send_viewport_cmd(V::Focus)
        }
        ctx.request_repaint();
    })));
    Ok(TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(true)
        .with_tooltip("Relay Media")
        .with_icon(Icon::from_rgba(crate::icon().rgba, 64, 64)?)
        .build()?)
}

pub fn notify(text: &str) -> Result<(), String> {
    const ID: &str = "Relay.Media";
    let (key, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .create_subkey(r"Software\Classes\AppUserModelId\Relay.Media")
        .map_err(|e| e.to_string())?;
    key.set_value("DisplayName", &"Relay Media")
        .map_err(|e| e.to_string())?;
    show_toast(ID, text).map_err(|e| e.to_string())
}

fn show_toast(id: &str, text: &str) -> windows::core::Result<()> {
    use windows::{
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
        core::HSTRING,
    };
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(r#"<toast><visual><binding template="ToastGeneric"><text>Relay Media</text><text/></binding></visual></toast>"#))?;
    xml.GetElementsByTagName(&HSTRING::from("text"))?
        .Item(1)?
        .SetInnerText(&HSTRING::from(text))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(id))?.Show(&toast)
}
