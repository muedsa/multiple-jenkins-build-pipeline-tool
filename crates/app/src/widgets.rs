//! 通用控件与样式助手，尽量还原旧版深色主题的观感。

use gpui_kit::component::Icon;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::*;
use jenkins_pipeline_core::queue::StageStatus;

use crate::icons;
use crate::theme::*;

/// 横向排列并垂直居中。
pub fn h_flex() -> Div {
    div().flex().flex_row().items_center()
}

/// 纵向排列。
pub fn v_flex() -> Div {
    div().flex().flex_col()
}

/// 圆角深色面板。
pub fn panel() -> Div {
    v_flex()
        .bg(panel_bg())
        .border_1()
        .border_color(border())
        .rounded(px(10.))
        .p(px(14.))
        .min_h_0()
}

pub fn panel_heading(title: impl Into<SharedString>) -> Div {
    let title: SharedString = title.into();
    div()
        .text_size(px(14.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(text())
        .child(title)
}

pub fn muted(text: impl Into<SharedString>) -> Div {
    let text: SharedString = text.into();
    div().text_color(text_dim()).text_size(px(12.5)).child(text)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Default,
    Primary,
    Ghost,
}

/// 按钮外壳：只负责尺寸、配色、禁用态与 hover，不挂文字 / 图标。
fn button_shell(
    id: impl Into<ElementId>,
    kind: BtnKind,
    disabled: bool,
    large: bool,
) -> Stateful<Div> {
    let base = h_flex()
        .id(id)
        .justify_center()
        .gap(px(6.))
        .rounded(px(8.))
        .border_1()
        .whitespace_nowrap()
        .text_size(if large { px(15.) } else { px(13.5) })
        .when(large, |el| el.px(px(20.)).py(px(11.)))
        .when(!large, |el| el.px(px(13.)).py(px(7.)));
    let styled = match kind {
        BtnKind::Default => base
            .bg(panel2_bg())
            .border_color(border_strong())
            .text_color(text()),
        BtnKind::Primary => base
            .bg(accent())
            .border_color(accent())
            .text_color(rgb(0xffffff))
            .font_weight(FontWeight::SEMIBOLD),
        BtnKind::Ghost => base
            .bg(rgba(0x00000000))
            .border_color(border_strong())
            .text_color(text()),
    };
    if disabled {
        styled.opacity(0.45).cursor_not_allowed()
    } else {
        let hover_bg = match kind {
            BtnKind::Default | BtnKind::Ghost => rgb(0x2b3342),
            BtnKind::Primary => rgb(0x3d7ce8),
        };
        let hover_border = match kind {
            BtnKind::Default | BtnKind::Ghost => rgb(0x4a566d),
            BtnKind::Primary => rgb(0x3d7ce8),
        };
        styled
            .cursor_pointer()
            .text_color(match kind {
                BtnKind::Primary => rgb(0xffffff),
                _ => text(),
            })
            .hover(move |style| style.bg(hover_bg).border_color(hover_border))
    }
}

/// 普通文字按钮。禁用时不挂 hover 效果，由调用方在可用时自行挂 `on_click`。
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: BtnKind,
    disabled: bool,
    large: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    button_shell(id, kind, disabled, large).child(label)
}

/// 带前置图标的文字按钮（例如「添加环境」「从 Jenkins 搜索」）。
pub fn button_with_icon(
    id: impl Into<ElementId>,
    icon: Icon,
    label: impl Into<SharedString>,
    kind: BtnKind,
    disabled: bool,
    large: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    button_shell(id, kind, disabled, large)
        .child(icon.size(px(if large { 15. } else { 14. })))
        .child(label)
}

/// 仅图标的透明小按钮（星标、编辑、关闭、上移、下移、取消、重发等）。
/// 图标颜色继承按钮的 `text_color`，会随 hover / 选中状态一起变化。
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: Icon,
    disabled: bool,
    danger: bool,
    active: bool,
) -> Stateful<Div> {
    let base = h_flex()
        .id(id)
        .justify_center()
        .px(px(8.))
        .py(px(5.))
        .rounded(px(6.))
        .text_color(if active { warn() } else { text_dim() })
        .child(icon.size(px(15.)));
    let styled = if disabled {
        base.opacity(0.35).cursor_not_allowed()
    } else {
        base.cursor_pointer().hover(move |style| {
            style
                .bg(rgb(0x2b3342))
                .text_color(if danger { bad() } else { text() })
        })
    };
    styled
}

/// 文档里那种可点击的蓝色下划线文字按钮。
pub fn link_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    let label: SharedString = label.into();
    h_flex()
        .id(id)
        .px(px(2.))
        .text_color(accent())
        .underline()
        .cursor_pointer()
        .hover(|style| style.text_color(rgb(0x8fb8ff)))
        .child(label)
}

pub fn status_label(status: StageStatus) -> &'static str {
    match status {
        StageStatus::Pending => "等待",
        StageStatus::Queued => "排队中",
        StageStatus::Running => "执行中",
        StageStatus::Success => "成功",
        StageStatus::Failed => "失败",
        StageStatus::Skipped => "已跳过",
        StageStatus::Cancelled => "已取消",
    }
}

pub fn is_terminal(status: StageStatus) -> bool {
    matches!(
        status,
        StageStatus::Success | StageStatus::Failed | StageStatus::Skipped | StageStatus::Cancelled
    )
}

/// 状态徽章。
pub fn status_badge(status: StageStatus, small: bool) -> Div {
    let (fg, bg, bd) = match status {
        StageStatus::Pending => (text_dim(), rgba(0xffffff0d), border()),
        StageStatus::Queued => (warn(), tint(0xe8a33d, 0x1f), tint(0xe8a33d, 0x59)),
        StageStatus::Running => (run(), tint(0x45b7e8, 0x1f), tint(0x45b7e8, 0x66)),
        StageStatus::Success => (ok(), tint(0x35c46b, 0x1f), tint(0x35c46b, 0x66)),
        StageStatus::Failed => (bad(), tint(0xf0564a, 0x1f), tint(0xf0564a, 0x66)),
        StageStatus::Skipped => (rgb(0x98a1b2), rgba(0xffffff0a), border()),
        StageStatus::Cancelled => (warn(), tint(0xe8a33d, 0x1a), tint(0xe8a33d, 0x4d)),
    };
    let (px_val, py_val, fs) = if small {
        (px(7.), px(1.), px(11.))
    } else {
        (px(9.), px(3.), px(12.))
    };
    let mut badge = h_flex()
        .flex_shrink_0()
        .gap(px(5.))
        .rounded(px(999.))
        .border_1()
        .border_color(bd)
        .bg(bg)
        .text_color(fg)
        .px(px_val)
        .py(py_val)
        .text_size(fs);
    if status == StageStatus::Running {
        badge = badge.child(
            icons::spinner()
                .size(px(if small { 11. } else { 12. }))
                .text_color(fg),
        );
    }
    badge.child(status_label(status))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PillTone {
    Ok,
    Warn,
}

pub fn pill(label: impl Into<SharedString>, tone: PillTone) -> Div {
    let label: SharedString = label.into();
    let (fg, bg, bd) = match tone {
        PillTone::Ok => (ok(), tint(0x35c46b, 0x1a), tint(0x35c46b, 0x59)),
        PillTone::Warn => (warn(), tint(0xe8a33d, 0x1a), tint(0xe8a33d, 0x59)),
    };
    h_flex()
        .flex_shrink_0()
        .rounded(px(999.))
        .border_1()
        .border_color(bd)
        .bg(bg)
        .text_color(fg)
        .px(px(9.))
        .py(px(3.))
        .text_size(px(12.))
        .child(label)
}

/// 小号描边标签（如「参数 2」「已添加」）。
pub fn tag(label: impl Into<SharedString>) -> Div {
    let label: SharedString = label.into();
    h_flex()
        .flex_shrink_0()
        .rounded(px(999.))
        .border_1()
        .border_color(border())
        .text_color(text_dim())
        .px(px(7.))
        .py(px(1.))
        .text_size(px(11.))
        .child(label)
}

/// 单行输入框：自定义外框 + gpui-component 的输入状态（保留中文 IME）。
pub fn text_field(state: &Entity<InputState>, disabled: bool) -> Div {
    div()
        .w_full()
        .bg(bg_soft())
        .border_1()
        .border_color(border())
        .rounded(px(8.))
        .h(px(36.))
        .px(px(2.))
        .flex()
        .items_center()
        .hover(|style| style.border_color(border_strong()))
        .child(
            Input::new(state)
                .appearance(false)
                .bordered(false)
                .disabled(disabled)
                .w_full(),
        )
}

/// 多行输入框（等宽字体）。
pub fn text_area(state: &Entity<TextareaState>, disabled: bool, height: Pixels) -> Div {
    div()
        .w_full()
        .bg(bg_soft())
        .border_1()
        .border_color(border())
        .rounded(px(8.))
        .p(px(6.))
        .h(height)
        .font_family(MONO_FONT)
        .text_size(px(13.))
        .hover(|style| style.border_color(border_strong()))
        .child(
            Textarea::new(state)
                .appearance(false)
                .bordered(false)
                .disabled(disabled)
                .w_full()
                .h(relative(1.0)),
        )
}

/// 勾选框行（整行可点）。
pub fn checkbox_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    disabled: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let mark = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(px(15.))
        .rounded(px(3.))
        .border_1()
        .border_color(if checked { accent() } else { border_strong() })
        .bg(if checked { accent() } else { rgba(0x00000000) })
        .when(checked, |el| {
            el.child(icons::check().size(px(11.)).text_color(rgb(0xffffff)))
        });
    let base = h_flex()
        .id(id)
        .gap(px(8.))
        .text_size(px(13.5))
        .text_color(text_dim())
        .child(mark)
        .child(label);
    if disabled {
        base.opacity(0.5).cursor_not_allowed()
    } else {
        base.cursor_pointer()
    }
}

/// 小号勾选框（日志面板的「自动滚动」）。
pub fn checkbox_small(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let mark = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(px(13.))
        .rounded(px(3.))
        .border_1()
        .border_color(if checked { accent() } else { border_strong() })
        .bg(if checked { accent() } else { rgba(0x00000000) })
        .when(checked, |el| {
            el.child(icons::check().size(px(10.)).text_color(rgb(0xffffff)))
        });
    h_flex()
        .id(id)
        .gap(px(6.))
        .text_size(px(12.5))
        .text_color(text_dim())
        .cursor_pointer()
        .child(mark)
        .child(label)
}
