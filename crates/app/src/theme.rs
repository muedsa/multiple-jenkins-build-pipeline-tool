//! 深色配色与字体设置，数值与旧版 `App.css` 保持一致。

use gpui_kit::*;

/// 把 `0xRRGGBB` 与透明度字节拼成 GPUI 的 `rgba`。
pub fn tint(hex: u32, alpha: u8) -> Rgba {
    rgba((hex << 8) | alpha as u32)
}

pub fn bg() -> Rgba {
    rgb(0x12141a)
}

pub fn bg_soft() -> Rgba {
    rgb(0x171a22)
}

pub fn panel_bg() -> Rgba {
    rgb(0x1b1f29)
}

pub fn panel2_bg() -> Rgba {
    rgb(0x212734)
}

pub fn border() -> Rgba {
    rgb(0x2b3242)
}

pub fn border_strong() -> Rgba {
    rgb(0x3a4356)
}

pub fn text() -> Rgba {
    rgb(0xe6e9f0)
}

pub fn text_dim() -> Rgba {
    rgb(0x9aa3b5)
}

pub fn accent() -> Rgba {
    rgb(0x4c8dff)
}

pub fn ok() -> Rgba {
    rgb(0x35c46b)
}

pub fn bad() -> Rgba {
    rgb(0xf0564a)
}

pub fn warn() -> Rgba {
    rgb(0xe8a33d)
}

pub fn run() -> Rgba {
    rgb(0x45b7e8)
}

pub fn log_bg() -> Rgba {
    rgb(0x0e1015)
}

pub const UI_FONT: &str = "Segoe UI";
pub const MONO_FONT: &str = "Cascadia Mono";

/// 把 gpui-component 的内置主题切到深色，并替换成旧版配色，
/// 让 `Input` / `Textarea` 的文字、选区、光标颜色与界面一致。
pub fn apply(cx: &mut App) {
    gpui_kit::component::theme::Theme::change(
        gpui_kit::component::theme::ThemeMode::Dark,
        None,
        cx,
    );
    gpui_kit::component::theme::Theme::update(cx, |theme| {
        theme.font_family = UI_FONT.into();
        theme.mono_font_family = MONO_FONT.into();
        theme.background = bg().into();
        theme.foreground = text().into();
        theme.muted_foreground = text_dim().into();
        theme.muted = panel2_bg().into();
        theme.border = border().into();
        theme.input = border().into();
        theme.ring = accent().into();
        theme.primary = accent().into();
        theme.caret = text().into();
        theme.selection = tint(0x4c8dff, 0x55).into();
        theme.scrollbar = rgba(0x00000000).into();
        theme.scrollbar_thumb = rgb(0x333c4d).into();
        theme.scrollbar_thumb_hover = rgb(0x445066).into();
    });
}
