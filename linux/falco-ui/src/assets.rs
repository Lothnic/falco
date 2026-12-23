//! Icons built into the program: the component library's own, and two more.
use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

gpui_kit_assets::icon_assets!(Extra, [Pencil, Trash]);

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match Extra.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => gpui_kit_assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit_assets::Assets.list(path)
    }
}
