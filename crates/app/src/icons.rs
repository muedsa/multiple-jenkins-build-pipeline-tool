//! 应用图标。
//!
//! 复用 `gpui-kit` 自带的默认 Lucide 图标包，只额外内嵌界面真正需要、
//! 而默认包里没有的三个 SVG（铅笔、云、空心圆），不会把整套图标目录编进 exe。
//! 图标颜色与尺寸由使用处的父容器或调用方决定，便于继承 hover / disabled 状态。

use std::borrow::Cow;

use gpui_kit::assets::IconNamed;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::*;

const PENCIL_PATH: &str = "icons/pencil.svg";
const CLOUD_PATH: &str = "icons/cloud.svg";
const CIRCLE_PATH: &str = "icons/circle.svg";
const PENCIL_SVG: &[u8] = include_bytes!("../assets/icons/pencil.svg");
const CLOUD_SVG: &[u8] = include_bytes!("../assets/icons/cloud.svg");
const CIRCLE_SVG: &[u8] = include_bytes!("../assets/icons/circle.svg");
const EXTRA_ICONS: [&str; 3] = [PENCIL_PATH, CLOUD_PATH, CIRCLE_PATH];

/// 默认图标资源包 + 本项目额外需要的三个 SVG。
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            PENCIL_PATH => Ok(Some(Cow::Borrowed(PENCIL_SVG))),
            CLOUD_PATH => Ok(Some(Cow::Borrowed(CLOUD_SVG))),
            CIRCLE_PATH => Ok(Some(Cow::Borrowed(CIRCLE_SVG))),
            _ => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        for extra in EXTRA_ICONS {
            if extra.starts_with(path) && !paths.iter().any(|p| p.as_ref() == extra) {
                paths.push(extra.into());
            }
        }
        Ok(paths)
    }
}

enum ExtraIcon {
    Pencil,
    Cloud,
    Circle,
}

impl IconNamed for ExtraIcon {
    fn path(self) -> SharedString {
        match self {
            ExtraIcon::Pencil => PENCIL_PATH,
            ExtraIcon::Cloud => CLOUD_PATH,
            ExtraIcon::Circle => CIRCLE_PATH,
        }
        .into()
    }
}

/// 常用服务星标：已标常用时用实心星，否则用空心星。
pub fn star(filled: bool) -> Icon {
    Icon::new(if filled {
        IconName::StarFill
    } else {
        IconName::Star
    })
}

pub fn pencil() -> Icon {
    Icon::new(ExtraIcon::Pencil)
}

pub fn cloud() -> Icon {
    Icon::new(ExtraIcon::Cloud)
}

pub fn close() -> Icon {
    Icon::new(IconName::Close)
}

pub fn plus() -> Icon {
    Icon::new(IconName::Plus)
}

pub fn check() -> Icon {
    Icon::new(IconName::Check)
}

pub fn arrow_up() -> Icon {
    Icon::new(IconName::ArrowUp)
}

pub fn arrow_down() -> Icon {
    Icon::new(IconName::ArrowDown)
}

pub fn ban() -> Icon {
    Icon::new(IconName::Ban)
}

/// 重发通知：环形箭头。
pub fn resend() -> Icon {
    Icon::new(IconName::RotateCw)
}

pub fn external_link() -> Icon {
    Icon::new(IconName::ExternalLink)
}

/// 未执行的 Pipeline 阶段：空心圆。
pub fn circle() -> Icon {
    Icon::new(ExtraIcon::Circle)
}

/// 执行 / 加载中。
pub fn spinner() -> Icon {
    Icon::new(IconName::LoaderCircle)
}

/// 等待人工确认的 Pipeline 阶段。
pub fn pause() -> Icon {
    Icon::new(IconName::Pause)
}

/// 未知状态的占位。
pub fn ellipsis() -> Icon {
    Icon::new(IconName::Ellipsis)
}
