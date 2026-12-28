//! 弹窗：编辑 / 添加服务、从 Jenkins 搜索添加服务、删除确认。

use gpui_kit::prelude::*;
use gpui_kit::*;
use jenkins_pipeline_core::jenkins::RemoteJob;

use super::AppView;
use crate::icons;
use crate::theme::*;
use crate::widgets::*;

/// 一次最多显示多少个远程 Job，避免列表过长拖慢界面。
const MAX_VISIBLE: usize = 200;

fn modal_card() -> Stateful<Div> {
    v_flex()
        .id("modal-card")
        .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _window, cx| {
            cx.stop_propagation();
        })
        .bg(panel_bg())
        .border_1()
        .border_color(border_strong())
        .rounded(px(12.))
        .p(px(18.))
        .gap(px(12.))
        .max_h(relative(0.9))
        .overflow_y_scroll()
}

fn modal_overlay(card: AnyElement, cx: &mut Context<AppView>) -> AnyElement {
    let mask_click = cx.listener(|this, _: &MouseDownEvent, _window, cx| {
        this.close_all_modals(cx);
    });
    div()
        .id("modal-mask")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x06080ca8))
        .p(px(20.))
        .on_mouse_down(MouseButton::Left, mask_click)
        .child(card)
        .into_any_element()
}

impl AppView {
    pub(super) fn render_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.service_modal.is_some() {
            return Some(self.render_service_modal(window, cx));
        }
        if self.remote.is_some() {
            return Some(self.render_remote_picker(window, cx));
        }
        if self.confirm.is_some() {
            return Some(self.render_confirm_modal(window, cx));
        }
        None
    }

    fn render_service_modal(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (editing, name_value, favorite, name_input, rows) = {
            let modal = self.service_modal.as_ref().expect("存在服务弹窗");
            (
                modal.original_name.is_some(),
                modal.name.read(cx).value().to_string(),
                modal.favorite,
                modal.name.clone(),
                modal
                    .params
                    .iter()
                    .map(|r| (r.key.clone(), r.value.clone()))
                    .collect::<Vec<_>>(),
            )
        };

        let header = h_flex()
            .justify_between()
            .child(panel_heading(if editing {
                "编辑服务"
            } else {
                "添加服务"
            }))
            .child(
                icon_button("service-modal-close", icons::close(), false, false, false).on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.service_modal = None;
                        cx.notify();
                    }),
                ),
            );

        let mut card = modal_card()
            .w(px(520.))
            .child(header)
            .child(
                v_flex()
                    .gap(px(5.))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(text_dim())
                            .child("服务名 / Jenkins Job 名"),
                    )
                    .child(text_field(&name_input, false)),
            )
            .child(
                checkbox_row("service-favorite", "标为常用", favorite, false).on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| {
                        if let Some(modal) = this.service_modal.as_mut() {
                            modal.favorite = !modal.favorite;
                        }
                        cx.notify();
                    }),
                ),
            );

        let mut params = v_flex()
            .gap(px(8.))
            .w_full()
            .border_t_1()
            .border_color(border())
            .pt(px(12.))
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(text_dim())
                            .child("构建参数（可选）"),
                    )
                    .child(
                        button_with_icon(
                            "add-param-btn",
                            icons::plus(),
                            "添加参数",
                            BtnKind::Ghost,
                            false,
                            false,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.add_param_row(window, cx);
                            },
                        )),
                    ),
            );
        if rows.is_empty() {
            params =
                params.child(div().text_size(px(12.5)).text_color(text_dim()).child(
                    "这个 Job 不需要参数时就留空。需要参数时会用 buildWithParameters 触发。",
                ));
        }
        for (idx, (key_input, value_input)) in rows.iter().enumerate() {
            params = params.child(
                h_flex()
                    .w_full()
                    .gap(px(7.))
                    .child(div().flex_1().min_w_0().child(text_field(key_input, false)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(text_field(value_input, false)),
                    )
                    .child(
                        icon_button(
                            format!("param-del-{idx}"),
                            icons::close(),
                            false,
                            true,
                            false,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _window, cx| {
                                this.remove_param_row(idx, cx);
                            },
                        )),
                    ),
            );
        }
        card = card.child(params);

        let can_submit = !name_value.trim().is_empty();
        let footer = h_flex()
            .justify_end()
            .gap(px(8.))
            .mt(px(4.))
            .child(
                button("service-cancel", "取消", BtnKind::Default, false, false).on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.service_modal = None;
                        cx.notify();
                    }),
                ),
            )
            .child(
                button(
                    "service-submit",
                    if editing { "保存" } else { "添加" },
                    BtnKind::Primary,
                    !can_submit,
                    false,
                )
                .when(can_submit, |el| {
                    el.on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.submit_service_modal(window, cx);
                    }))
                }),
            );
        card = card.child(footer);

        modal_overlay(card.into_any_element(), cx)
    }

    fn render_remote_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (stage_label, loading, jobs, error, existing, picked, busy, keyword_input) = {
            let remote = self.remote.as_ref().expect("存在远程选择弹窗");
            (
                remote.stage_label.clone(),
                remote.loading,
                remote.jobs.clone(),
                remote.error.clone(),
                remote.existing.clone(),
                remote.picked.clone(),
                remote.busy,
                remote.keyword.clone(),
            )
        };
        let keyword_trim = keyword_input.read(cx).value().trim().to_string();
        let kw = keyword_trim.to_lowercase();

        let subtitle = if loading {
            "正在读取 Jenkins 上的 Job 列表…".to_string()
        } else if jobs.is_some() {
            format!(
                "共 {} 个可构建 Job",
                jobs.as_ref().map(|j| j.len()).unwrap_or(0)
            )
        } else {
            "读取失败".to_string()
        };
        let subtitle = if picked.is_empty() {
            subtitle
        } else {
            format!("{subtitle} · 已选 {} 个", picked.len())
        };

        let header = h_flex()
            .justify_between()
            .items_start()
            .child(
                v_flex()
                    .gap(px(4.))
                    .child(panel_heading(format!("从 {stage_label} 添加服务")))
                    .child(muted(subtitle)),
            )
            .child(
                icon_button("remote-modal-close", icons::close(), busy, false, false).when(
                    !busy,
                    |el| {
                        el.on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                            this.remote = None;
                            cx.notify();
                        }))
                    },
                ),
            );

        let search_disabled = loading || error.is_some();
        let mut card = modal_card()
            .w(px(680.))
            .child(header)
            .child(text_field(&keyword_input, search_disabled));

        if let Some(err) = &error {
            card = card.child(
                div()
                    .px(px(14.))
                    .py(px(9.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(tint(0xf0564a, 0x66))
                    .bg(tint(0xf0564a, 0x1f))
                    .text_size(px(13.5))
                    .text_color(rgb(0xffb3ad))
                    .child(err.clone()),
            );
        }

        let can_confirm = !picked.is_empty() && !busy;
        let confirm_label = if picked.is_empty() {
            "添加".to_string()
        } else {
            format!("添加 {} 个", picked.len())
        };
        let footer = h_flex()
            .justify_end()
            .gap(px(8.))
            .mt(px(4.))
            .child(
                button("remote-cancel", "取消", BtnKind::Default, busy, false).when(!busy, |el| {
                    el.on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.remote = None;
                        cx.notify();
                    }))
                }),
            )
            .child(
                button(
                    "remote-confirm",
                    confirm_label,
                    BtnKind::Primary,
                    !can_confirm,
                    false,
                )
                .when(can_confirm, |el| {
                    el.on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.remote_confirm(window, cx);
                    }))
                }),
            );

        if loading {
            card = card
                .child(
                    div()
                        .text_size(px(13.5))
                        .text_color(text_dim())
                        .px(px(2.))
                        .py(px(14.))
                        .child("正在加载…"),
                )
                .child(footer);
            return modal_overlay(card.into_any_element(), cx);
        }
        if error.is_some() {
            // 读取失败时只显示错误与底部按钮，不再误报「没有可添加的 Job」。
            card = card.child(footer);
            return modal_overlay(card.into_any_element(), cx);
        }

        let all_jobs: Vec<RemoteJob> = jobs.unwrap_or_default();
        let matched: Vec<RemoteJob> = if kw.is_empty() {
            all_jobs.clone()
        } else {
            all_jobs
                .iter()
                .filter(|j| {
                    j.name.to_lowercase().contains(&kw)
                        || j.display_name.to_lowercase().contains(&kw)
                })
                .cloned()
                .collect()
        };
        let mut fresh: Vec<RemoteJob> = Vec::new();
        let mut already: Vec<RemoteJob> = Vec::new();
        for job in &matched {
            if existing.iter().any(|n| n == &job.name) {
                already.push(job.clone());
            } else {
                fresh.push(job.clone());
            }
        }
        let matched_count = fresh.len() + already.len();
        let mut ordered = fresh;
        ordered.extend(already);
        let hidden_count = ordered.len().saturating_sub(MAX_VISIBLE);
        let visible: Vec<RemoteJob> = ordered.into_iter().take(MAX_VISIBLE).collect();

        let mut list = v_flex()
            .id("remote-list")
            .w_full()
            .gap(px(2.))
            .max_h(px(460.))
            .overflow_y_scroll()
            .border_1()
            .border_color(border())
            .rounded(px(8.))
            .p(px(5.))
            .bg(bg_soft());

        if visible.is_empty() {
            list = list.child(
                div()
                    .px(px(2.))
                    .py(px(14.))
                    .text_size(px(13.5))
                    .text_color(text_dim())
                    .child(if !keyword_trim.is_empty() {
                        format!("没有匹配「{keyword_trim}」的 Job。")
                    } else {
                        "这台 Jenkins 上没有可添加的 Job。".to_string()
                    }),
            );
        }

        for (idx, job) in visible.iter().enumerate() {
            let is_existing = existing.iter().any(|n| n == &job.name);
            let is_picked = picked.iter().any(|n| n == &job.name);
            let show_path = job.name != job.display_name;
            let name_for_click = job.name.clone();

            let check = div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .size(px(15.))
                .rounded(px(4.))
                .border_1()
                .border_color(if is_picked {
                    accent()
                } else if is_existing {
                    border()
                } else {
                    border_strong()
                })
                .bg(if is_picked {
                    accent()
                } else {
                    rgba(0x00000000)
                })
                .text_color(if is_picked { rgb(0xffffff) } else { text_dim() })
                .when(is_picked || is_existing, |el| {
                    el.child(icons::check().size(px(11.)).text_color(if is_picked {
                        rgb(0xffffff)
                    } else {
                        text_dim()
                    }))
                });

            let mut name_el = div()
                .flex()
                .flex_row()
                .items_baseline()
                .flex_1()
                .min_w_0()
                .gap(px(8.))
                .text_size(px(13.5))
                .text_color(if is_existing { text_dim() } else { text() })
                .child(job.display_name.clone());
            if show_path {
                name_el = name_el.child(
                    div()
                        .flex_shrink_1()
                        .min_w_0()
                        .font_family(MONO_FONT)
                        .text_size(px(11.5))
                        .text_color(text_dim())
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(job.name.clone()),
                );
            }

            let mut item = h_flex()
                .id(format!("remote-item-{idx}"))
                .w_full()
                .gap(px(9.))
                .px(px(9.))
                .py(px(7.))
                .rounded(px(7.))
                .border_1()
                .when(is_picked, |el| {
                    el.bg(tint(0x4c8dff, 0x1f))
                        .border_color(tint(0x4c8dff, 0x66))
                })
                .when(!is_picked && !is_existing, |el| {
                    el.border_color(rgba(0x00000000))
                        .cursor_pointer()
                        .hover(|style| style.bg(panel2_bg()))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            this.remote_toggle(&name_for_click, cx);
                        }))
                })
                .when(is_existing, |el| el.opacity(0.55))
                .child(check)
                .child(name_el);
            if is_existing {
                item = item.child(tag("已添加"));
            }
            list = list.child(item);
        }

        card = card.child(list);
        if keyword_trim.is_empty() && hidden_count > 0 {
            card = card.child(muted(format!(
                "还有 {hidden_count} 个未显示，输入关键字可继续筛选。"
            )));
        }
        if !keyword_trim.is_empty() && matched_count > visible.len() {
            card = card.child(muted(format!(
                "匹配 {matched_count} 个，仅显示前 {} 个。",
                visible.len()
            )));
        }

        card = card.child(footer);
        let _ = window;
        modal_overlay(card.into_any_element(), cx)
    }

    fn render_confirm_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let _ = window;
        let Some(confirm) = self.confirm.as_ref() else {
            return div().into_any_element();
        };
        let message = confirm.message.clone();
        let label = confirm.confirm_label.clone();
        let card = modal_card()
            .w(px(420.))
            .child(panel_heading("请确认"))
            .child(div().text_size(px(13.5)).text_color(text()).child(message))
            .child(
                h_flex()
                    .justify_end()
                    .gap(px(8.))
                    .mt(px(4.))
                    .child(
                        button("confirm-cancel", "取消", BtnKind::Default, false, false).on_click(
                            cx.listener(|this, _: &ClickEvent, _window, cx| {
                                this.close_confirm(cx);
                            }),
                        ),
                    )
                    .child(
                        button("confirm-ok", label, BtnKind::Primary, false, false).on_click(
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.confirm_action(window, cx);
                            }),
                        ),
                    ),
            );
        modal_overlay(card.into_any_element(), cx)
    }
}
