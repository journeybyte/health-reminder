//! GPUI 资源源：把界面用到的 SVG 图标在编译期嵌进二进制（include_bytes!），运行时不读磁盘。
//!
//! 用法：`application().with_assets(assets::Assets)`，之后 `svg().path("icons/droplet.svg")` 即可。

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

/// 内嵌资源集合（路径 → 字节）
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        // 这里的 svg 都是单色描边图标，颜色由调用处 `.text_color(...)` 决定
        let bytes: Option<&'static [u8]> = match path {
            "icons/eye.svg" => Some(include_bytes!("../assets/icons/eye.svg")),
            "icons/droplet.svg" => Some(include_bytes!("../assets/icons/droplet.svg")),
            "icons/stand.svg" => Some(include_bytes!("../assets/icons/stand.svg")),
            _ => None,
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}
