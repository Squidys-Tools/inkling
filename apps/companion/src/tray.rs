use std::error::Error;
use std::fmt;
use std::io::Cursor;
use tray_icon::menu::{Menu, MenuId, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub const OPEN_MENU_ID: &str = "open-inkling";
pub const QUIT_MENU_ID: &str = "quit";

const ICON_PNG: &[u8] =
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../build/icon.png"));

#[derive(Debug)]
pub struct TrayError(String);

impl fmt::Display for TrayError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for TrayError {}

fn tray_error(error: impl fmt::Display) -> TrayError {
    TrayError(error.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    OpenInkling,
    Quit,
}

pub fn action_for_menu_id(id: &MenuId) -> Option<TrayAction> {
    if id == OPEN_MENU_ID {
        Some(TrayAction::OpenInkling)
    } else if id == QUIT_MENU_ID {
        Some(TrayAction::Quit)
    } else {
        None
    }
}

pub fn build_tray() -> Result<TrayIcon, TrayError> {
    let menu = Menu::new();
    menu.append(&MenuItem::with_id(OPEN_MENU_ID, "Open inkling", true, None))
        .map_err(tray_error)?;
    menu.append(&MenuItem::with_id(QUIT_MENU_ID, "Quit", true, None))
        .map_err(tray_error)?;
    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("inkling capture companion")
        .with_icon(load_icon()?)
        .build()
        .map_err(tray_error)
}

struct DecodedIcon {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

fn load_icon() -> Result<Icon, TrayError> {
    let icon = decode_icon()?;
    Icon::from_rgba(icon.rgba, icon.width, icon.height).map_err(tray_error)
}

fn decode_icon() -> Result<DecodedIcon, TrayError> {
    let decoder = png::Decoder::new(Cursor::new(ICON_PNG));
    let mut reader = decoder.read_info().map_err(tray_error)?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| TrayError("the inkling icon has no decodable frame".to_string()))?;
    let mut bytes = vec![0; size];
    let info = reader.next_frame(&mut bytes).map_err(tray_error)?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(TrayError(
            "the inkling icon must be an eight-bit RGBA PNG".to_string(),
        ));
    }
    bytes.truncate(info.buffer_size());
    Ok(DecodedIcon {
        rgba: bytes,
        width: info.width,
        height: info.height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_map_to_the_two_companion_actions() {
        assert_eq!(
            action_for_menu_id(&MenuId::new(OPEN_MENU_ID)),
            Some(TrayAction::OpenInkling)
        );
        assert_eq!(
            action_for_menu_id(&MenuId::new(QUIT_MENU_ID)),
            Some(TrayAction::Quit)
        );
        assert_eq!(action_for_menu_id(&MenuId::new("other")), None);
    }

    #[test]
    fn the_embedded_inkling_icon_is_rgba() {
        let icon = decode_icon().unwrap();
        assert!(icon.rgba.len() >= 16 * 16 * 4);
        assert_eq!(icon.width * icon.height * 4, icon.rgba.len() as u32);
    }
}
