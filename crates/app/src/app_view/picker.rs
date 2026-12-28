//! 发布页左侧：顶栏、提示条、服务选择器与开始按钮。

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{AppView, Page};
use crate::icons;
use crate::theme::*;
use crate::widgets::*;

impl AppView {
    pub(super) fn render_topbar(
        &mut self,
        readiness: &[String],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let stage_chain = self.stage_chain();
        let subtitle = if self.config.stages.is_empty() {
            "还没配置流水线环境".to_string()
        } else {
            stage_chain
        };
        let publish_active = self.page == Page::Publish;
        let settings_active = self.page == Page::Settings;
        let has_warning = !readiness.is_empty();

        let brand = h_flex()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .size(px(36.))
                    .rounded(px(9.))
                    .bg(accent())
                    .text_color(rgb(0xffffff))
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(13.))
                    .child("JB"),
            )
            .child(
                v_flex()
                    .child(
                        div()
                            .text_size(px(15.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(text())
                            .child("Jenkins 发布管道"),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(text_dim())
                            .child(subtitle),
                    ),
            );

        let tab_base = |active: bool| {
            h_flex()
                .gap(px(6.))
                .px(px(16.))
                .py(px(7.))
                .rounded(px(8.))
                .border_1()
                .text_size(px(13.5))
                .cursor_pointer()
                .when(active, |el| {
                    el.bg(panel2_bg())
                        .border_color(border_strong())
                        .text_color(text())
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(!active, |el| {
                    el.border_color(rgba(0x00000000))
                        .text_color(text_dim())
                        .hover(|style| style.bg(panel_bg()).text_color(text()))
                })
        };

        let publish_tab = tab_base(publish_active)
            .id("tab-publish")
            .child("发布")
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.page = Page::Publish;
                cx.notify();
            }));

        let mut settings_tab = tab_base(settings_active)
            .id("tab-settings")
            .child("设置")
            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.page = Page::Settings;
                cx.notify();
            }));
        if has_warning {
            settings_tab = settings_tab.child(div().size(px(7.)).rounded(px(999.)).bg(warn()));
        }

        h_flex()
            .w_full()
            .flex_shrink_0()
            .justify_between()
            .gap(px(16.))
            .px(px(18.))
            .py(px(12.))
            .bg(bg_soft())
            .border_b_1()
            .border_color(border())
            .child(brand)
            .child(h_flex().gap(px(6.)).child(publish_tab).child(settings_tab))
            .into_any_element()
    }

    pub(super) fn render_alert(
        &mut self,
        is_error: bool,
        message: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (bg_color, border_color, text_color) = if is_error {
            (tint(0xf0564a, 0x1f), tint(0xf0564a, 0x66), rgb(0xffb3ad))
        } else {
            (tint(0x4c8dff, 0x1a), tint(0x4c8dff, 0x59), rgb(0xb7d0ff))
        };
        let close_id = if is_error {
            "alert-error-close"
        } else {
            "alert-notice-close"
        };
        h_flex()
            .justify_between()
            .gap(px(12.))
            .mx(px(18.))
            .mt(px(10.))
            .px(px(14.))
            .py(px(9.))
            .rounded(px(10.))
            .border_1()
            .border_color(border_color)
            .bg(bg_color)
            .flex_shrink_0()
            .child(
                div()
                    .flex_1()
                    .text_size(px(13.5))
                    .text_color(text_color)
                    .child(message),
            )
            .child(
                icon_button(close_id, icons::close(), false, false, false).on_click(cx.listener(
                    move |this, _: &ClickEvent, _window, cx| {
                        if is_error {
                            this.error = None;
                        } else {
                            this.notice = None;
                        }
                        cx.notify();
                    },
                )),
            )
            .into_any_element()
    }

    pub(super) fn render_readiness_banner(
        &mut self,
        missing: &[String],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        h_flex()
            .gap(px(12.))
            .mx(px(18.))
            .mt(px(10.))
            .px(px(14.))
            .py(px(9.))
            .rounded(px(10.))
            .border_1()
            .border_color(tint(0xe8a33d, 0x59))
            .bg(tint(0xe8a33d, 0x1a))
            .flex_shrink_0()
            .child(
                div()
                    .flex_1()
                    .text_size(px(13.5))
                    .text_color(rgb(0xf3cd92))
                    .child(format!("还缺少配置：{}。", missing.join("、"))),
            )
            .child(link_button("go-settings", "去设置").on_click(cx.listener(
                |this, _: &ClickEvent, _window, cx| {
                    this.page = Page::Settings;
                    cx.notify();
                },
            )))
            .into_any_element()
    }

    pub(super) fn render_publish(
        &mut self,
        width: Pixels,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let narrow = width < px(900.0);
        let picker = self.render_service_picker(narrow, cx);
        let start = self.render_start_panel(cx);
        let board = self.render_board_panel(width, narrow, cx);
        let logs = self.render_logs_panel(narrow, cx);

        if narrow {
            div()
                .id("publish-narrow")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .gap(px(14.))
                .px(px(18.))
                .pt(px(14.))
                .pb(px(18.))
                .overflow_y_scroll()
                .child(picker)
                .child(start)
                .child(board)
                .child(logs)
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_row()
                .flex_1()
                .min_h_0()
                .w_full()
                .gap(px(14.))
                .px(px(18.))
                .pt(px(14.))
                .pb(px(18.))
                .overflow_hidden()
                .child(
                    v_flex()
                        .w(px(400.))
                        .h_full()
                        .flex_shrink_0()
                        .min_h_0()
                        .gap(px(14.))
                        .child(picker)
                        .child(start),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .min_h_0()
                        .gap(px(14.))
                        .child(board)
                        .child(logs),
                )
                .into_any_element()
        }
    }

    fn render_service_picker(&mut self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let keyword_value = self.keyword.read(cx).value().to_string();
        let kw = keyword_value.trim().to_lowercase();
        let favorites_only = self.favorites_only;
        let services = self.config.services.clone();
        let visible_indices: Vec<usize> = services
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                if favorites_only && !s.favorite {
                    return false;
                }
                if !kw.is_empty() && !s.name.to_lowercase().contains(&kw) {
                    return false;
                }
                true
            })
            .map(|(i, _)| i)
            .collect();
        let favorite_count = services.iter().filter(|s| s.favorite).count();
        let selected_count = self.selected.len();
        let total = services.len();

        let mut items: Vec<AnyElement> = Vec::new();
        if visible_indices.is_empty() {
            items.push(
                div()
                    .text_color(text_dim())
                    .text_size(px(13.5))
                    .px(px(2.))
                    .py(px(14.))
                    .child(if services.is_empty() {
                        "还没有服务，先点「从 Jenkins 搜索」或「手动输入」把要发布的 Job 名加进来。"
                            .to_string()
                    } else {
                        "没有匹配的服务。".to_string()
                    })
                    .into_any_element(),
            );
        }
        for idx in &visible_indices {
            let service = &services[*idx];
            let name = service.name.clone();
            let is_selected = self.selected.iter().any(|n| n == &name);
            let params_len = service.params.len();
            let favorite = service.favorite;
            let name_toggle = name.clone();
            let name_fav = name.clone();
            let name_del = name.clone();
            let service_for_edit = service.clone();

            let check = checkbox_row(("svc-check", *idx), name.clone(), is_selected, false)
                .min_w_0()
                .flex_1()
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.toggle_service(&name_toggle, cx);
                }));

            let side =
                h_flex()
                    .gap(px(1.))
                    .flex_shrink_0()
                    .child(
                        icon_button(
                            ("svc-fav", *idx),
                            icons::star(favorite),
                            false,
                            false,
                            favorite,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.toggle_favorite(&name_fav, window, cx);
                            },
                        )),
                    )
                    .child(
                        icon_button(("svc-edit", *idx), icons::pencil(), false, false, false)
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.open_service_modal(Some(&service_for_edit), window, cx);
                            })),
                    )
                    .child(
                        icon_button(("svc-del", *idx), icons::close(), false, true, false)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                this.request_delete_service(&name_del, cx);
                            })),
                    );

            let mut item = h_flex()
                .w_full()
                .justify_between()
                .gap(px(8.))
                .px(px(8.))
                .py(px(6.))
                .rounded(px(8.))
                .border_1()
                .when(is_selected, |el| {
                    el.bg(tint(0x4c8dff, 0x1a))
                        .border_color(tint(0x4c8dff, 0x59))
                })
                .when(!is_selected, |el| {
                    el.border_color(rgba(0x00000000))
                        .hover(|style| style.bg(panel2_bg()))
                })
                .child(check);
            if params_len > 0 {
                item = item.child(tag(format!("参数 {params_len}")));
            }
            items.push(item.child(side).into_any_element());
        }

        let list = v_flex()
            .id("service-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .gap(px(3.))
            .overflow_y_scroll()
            .children(items);

        let tools = v_flex()
            .flex_shrink_0()
            .gap(px(8.))
            .mb(px(8.))
            .child(text_field(&self.keyword, false))
            .child(
                checkbox_row(
                    "favorites-only",
                    format!("只看常用 ({favorite_count})"),
                    favorites_only,
                    false,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.favorites_only = !this.favorites_only;
                    cx.notify();
                })),
            );

        let visible_names: Vec<String> = visible_indices
            .iter()
            .map(|i| services[*i].name.clone())
            .collect();
        let select_all_disabled = visible_names.is_empty();
        let clear_disabled = self.selected.is_empty();

        let actions = h_flex()
            .flex_shrink_0()
            .flex_wrap()
            .gap(px(6.))
            .mb(px(10.))
            .child(
                button(
                    "select-visible",
                    "全选当前",
                    BtnKind::Ghost,
                    select_all_disabled,
                    false,
                )
                .when(!select_all_disabled, |el| {
                    el.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        for name in &visible_names {
                            if !this.selected.iter().any(|n| n == name) {
                                this.selected.push(name.clone());
                            }
                        }
                        cx.notify();
                    }))
                }),
            )
            .child(
                button(
                    "clear-selection",
                    "清空",
                    BtnKind::Ghost,
                    clear_disabled,
                    false,
                )
                .when(!clear_disabled, |el| {
                    el.on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.selected.clear();
                        cx.notify();
                    }))
                }),
            )
            .child(
                button_with_icon(
                    "browse-remote",
                    icons::cloud(),
                    "从 Jenkins 搜索",
                    BtnKind::Ghost,
                    false,
                    false,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.open_remote_picker(window, cx);
                })),
            )
            .child(
                if self.adding {
                    button("toggle-manual-add", "取消", BtnKind::Ghost, false, false)
                } else {
                    button_with_icon(
                        "toggle-manual-add",
                        icons::plus(),
                        "手动输入",
                        BtnKind::Ghost,
                        false,
                        false,
                    )
                }
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.adding = !this.adding;
                    cx.notify();
                })),
            );

        let mut picker = panel()
            .w_full()
            .when(narrow, |el| el.h(px(380.)))
            .when(!narrow, |el| el.flex_1().min_h_0())
            .child(
                h_flex()
                    .justify_between()
                    .mb(px(10.))
                    .flex_shrink_0()
                    .child(panel_heading("选择服务"))
                    .child(muted(format!("已选 {selected_count} / {total}"))),
            )
            .child(tools)
            .child(actions);

        if self.adding {
            let draft_text = self.draft_names.read(cx).value().to_string();
            let add_disabled = draft_text.trim().is_empty();
            picker = picker.child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(8.))
                    .mb(px(10.))
                    .flex_shrink_0()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(6.))
                            .child(text_area(&self.draft_names, false, px(78.)))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(text_dim())
                                    .child(
                                        "手输容易把 Job 名写错；用「从 Jenkins 搜索」能直接选到真实存在的 Job。",
                                    ),
                            ),
                    )
                    .child(
                        button("manual-add-confirm", "添加", BtnKind::Primary, add_disabled, false)
                            .when(!add_disabled, |el| {
                                el.on_click(cx.listener(
                                    |this, _: &ClickEvent, window, cx| {
                                        this.submit_manual_add(window, cx);
                                    },
                                ))
                            }),
                    ),
            );
        }
        picker.child(list).into_any_element()
    }

    fn render_start_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.selected.len();
        let disabled = self.starting || count == 0;
        let label = if self.starting {
            "加入中…".to_string()
        } else {
            format!("加入队列（{count}）")
        };
        let has_stages = !self.config.stages.is_empty();
        let chain_text = if has_stages {
            format!("（{}）", self.stage_chain())
        } else {
            String::new()
        };
        panel()
            .w_full()
            .flex_shrink_0()
            .child(
                div().flex().mb(px(8.)).child(
                    button("enqueue-btn", label, BtnKind::Primary, disabled, true)
                        .w_full()
                        .when(!disabled, |el| {
                            el.on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                this.submit_enqueue(cx);
                            }))
                        }),
                ),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(text_dim())
                    .child(format!(
                        "每个服务是一个独立任务，入队后全部并行执行{chain_text}，上一级成功才进入下一级；可单独取消某个任务，不影响其他任务。每个任务跑完会单独弹一次通知。"
                    )),
            )
            .into_any_element()
    }
}
