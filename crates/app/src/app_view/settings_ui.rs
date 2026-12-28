//! 设置页：流水线环境表单、通知文案模板与使用说明。

use gpui_kit::prelude::*;
use gpui_kit::*;
use jenkins_pipeline_core::config::StageConfig;

use super::AppView;
use crate::backend::Backend;
use crate::icons;
use crate::theme::*;
use crate::widgets::*;

fn field(label: &str, control: impl IntoElement) -> Div {
    let label = label.to_string();
    v_flex()
        .gap(px(5.))
        .flex_1()
        .min_w_0()
        .child(
            div()
                .text_size(px(12.5))
                .text_color(text_dim())
                .child(label),
        )
        .child(control)
}

fn form_row(left: impl IntoElement, right: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(11.))
        .w_full()
        .mb(px(11.))
        .child(left)
        .child(right)
}

impl AppView {
    pub(super) fn render_settings(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let stage_panel = self.render_stage_panel(cx);
        let template_panel = self.render_template_panel(cx);
        let help_panel = render_help_panel();

        div()
            .id("settings-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center()
            .px(px(18.))
            .pt(px(14.))
            .pb(px(20.))
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(940.))
                    .gap(px(14.))
                    .child(stage_panel)
                    .child(template_panel)
                    .child(help_panel),
            )
            .into_any_element()
    }

    fn render_stage_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let stages: Vec<(String, StageConfig)> = self
            .config
            .stages
            .iter()
            .map(|s| (s.name.clone(), s.clone()))
            .collect();
        let chain = if stages.is_empty() {
            "还没有环境，点下方「添加环境」开始。".to_string()
        } else {
            stages
                .iter()
                .map(|(n, _)| n.as_str())
                .collect::<Vec<_>>()
                .join("  →  ")
        };
        let mut cards: Vec<AnyElement> = Vec::new();
        for index in 0..self.stage_forms.len() {
            cards.push(self.render_stage_card(index, cx));
        }

        panel()
            .w_full()
            .flex_shrink_0()
            .child(
                h_flex()
                    .justify_between()
                    .mb(px(10.))
                    .child(panel_heading("流水线环境"))
                    .child(muted("按从上到下的顺序依次发布")),
            )
            .child(
                div()
                    .mb(px(12.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(bg_soft())
                    .border_1()
                    .border_color(border())
                    .font_family(MONO_FONT)
                    .text_size(px(12.5))
                    .text_color(rgb(0x9dc0ff))
                    .child(chain),
            )
            .child(v_flex().w_full().gap(px(8.)).mb(px(12.)).children(cards))
            .child(
                h_flex().child(
                    button_with_icon(
                        "add-stage",
                        icons::plus(),
                        "添加环境",
                        BtnKind::Ghost,
                        false,
                        false,
                    )
                    .on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            this.add_stage(window, cx);
                        },
                    )),
                ),
            )
            .into_any_element()
    }

    fn render_stage_card(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let (id, open, stored_token, insecure_tls, abort_on_failure, hint, probe, probing) = {
            let f = &self.stage_forms[index];
            (
                f.id,
                f.open,
                f.stored_token,
                f.insecure_tls,
                f.abort_on_failure,
                f.hint.clone(),
                f.probe.clone(),
                f.probe_id.is_some(),
            )
        };
        let (name_val, base_url_val, pass_val) = {
            let f = &self.stage_forms[index];
            (
                f.name.read(cx).value().to_string(),
                f.base_url.read(cx).value().to_string(),
                f.pass_on_stage.read(cx).value().to_string(),
            )
        };
        let name_input = self.stage_forms[index].name.clone();
        let base_url_input = self.stage_forms[index].base_url.clone();
        let username_input = self.stage_forms[index].username.clone();
        let token_input = self.stage_forms[index].token.clone();
        let poll_input = self.stage_forms[index].poll.clone();
        let timeout_input = self.stage_forms[index].timeout.clone();
        let pass_input = self.stage_forms[index].pass_on_stage.clone();
        let total = self.stage_forms.len();

        let display_name = if name_val.is_empty() {
            "（未命名）".to_string()
        } else {
            name_val.clone()
        };
        let display_url = if base_url_val.is_empty() {
            "未配置地址".to_string()
        } else {
            base_url_val.clone()
        };

        // 标题栏：点击展开 / 收起
        let toggle = h_flex()
            .id(format!("stage-toggle-{id}"))
            .flex_1()
            .min_w_0()
            .gap(px(10.))
            .py(px(2.))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                if let Some(form) = this.stage_forms.iter_mut().find(|f| f.id == id) {
                    form.open = !form.open;
                }
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .size(px(20.))
                    .rounded(px(999.))
                    .bg(tint(0x4c8dff, 0x2e))
                    .text_color(rgb(0x9dc0ff))
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{}", index + 1)),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(text())
                    .child(display_name),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(MONO_FONT)
                    .text_size(px(11.5))
                    .text_color(text_dim())
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(display_url),
            );

        let mut badges = h_flex().flex_shrink_0().gap(px(5.));
        let pass_trim = pass_val.trim().to_string();
        if !pass_trim.is_empty() {
            badges = badges.child(pill(format!("阶段放行：{pass_trim}"), PillTone::Warn));
        }
        if abort_on_failure {
            badges = badges.child(pill("失败即中止", PillTone::Warn));
        }
        badges = badges.child(if stored_token {
            pill("已存 Token", PillTone::Ok)
        } else {
            pill("未存 Token", PillTone::Warn)
        });

        let up_disabled = probing || index == 0;
        let down_disabled = probing || index + 1 >= total;
        let actions = h_flex()
            .flex_shrink_0()
            .gap(px(1.))
            .child(
                icon_button(
                    format!("stage-up-{id}"),
                    icons::arrow_up(),
                    up_disabled,
                    false,
                    false,
                )
                .when(!up_disabled, |el| {
                    el.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.move_stage(index, -1, window, cx);
                    }))
                }),
            )
            .child(
                icon_button(
                    format!("stage-down-{id}"),
                    icons::arrow_down(),
                    down_disabled,
                    false,
                    false,
                )
                .when(!down_disabled, |el| {
                    el.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.move_stage(index, 1, window, cx);
                    }))
                }),
            )
            .child(
                icon_button(
                    format!("stage-delete-{id}"),
                    icons::close(),
                    probing,
                    true,
                    false,
                )
                .when(!probing, |el| {
                    el.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.request_delete_stage(index, cx);
                    }))
                }),
            );

        let header = h_flex()
            .w_full()
            .gap(px(8.))
            .px(px(10.))
            .py(px(7.))
            .child(toggle)
            .child(badges)
            .child(actions);

        let mut card = v_flex()
            .w_full()
            .flex_shrink_0()
            .bg(panel2_bg())
            .border_1()
            .border_color(if open { border_strong() } else { border() })
            .rounded(px(9.))
            .overflow_hidden()
            .child(header);

        if !open {
            return card.into_any_element();
        }

        let tls_id = id;
        let abort_id = id;
        let row1 = form_row(
            field("环境名（同时作为凭据名）", text_field(&name_input, false)),
            field("Jenkins 地址", text_field(&base_url_input, false)),
        );
        let row2 = form_row(
            field("用户名", text_field(&username_input, false)),
            field("API Token", text_field(&token_input, false)),
        );
        let row3 = form_row(
            field("轮询间隔（秒）", text_field(&poll_input, false)),
            field("单次构建超时（分钟）", text_field(&timeout_input, false)),
        );
        let pass_field = v_flex()
            .w_full()
            .gap(px(5.))
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(text_dim())
                    .child("命中此阶段即算本级成功（忽略后续 stage）"),
            )
            .child(text_field(&pass_input, false))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(text_dim())
                    .child(
                        "填 Jenkins Pipeline 里某个 stage 的名字（不区分大小写）。它一成功，本级就算通过，直接开始下一个环境的构建，不等后面的 stage 跑完。Jenkins 上正在跑的构建不会被中断。阶段信息来自 Pipeline Stage View 插件，取不到时自动退回按整条构建结果判定。",
                    ),
            )
            .mb(px(11.));

        let tls_check = checkbox_row(
            format!("stage-tls-{tls_id}"),
            "忽略 TLS 证书校验（仅在内网使用自签名证书时打开）",
            insecure_tls,
            probing,
        )
        .when(!probing, |el| {
            el.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                if let Some(form) = this.stage_forms.iter_mut().find(|f| f.id == tls_id) {
                    form.insecure_tls = !form.insecure_tls;
                }
                cx.notify();
            }))
        });
        let abort_check = checkbox_row(
            format!("stage-abort-{abort_id}"),
            "本级失败后中止整条流水线（不勾选时，后面环境会继续发布）",
            abort_on_failure,
            probing,
        )
        .when(!probing, |el| {
            el.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                if let Some(form) = this.stage_forms.iter_mut().find(|f| f.id == abort_id) {
                    form.abort_on_failure = !form.abort_on_failure;
                }
                cx.notify();
            }))
        });

        let save_disabled = probing;
        let test_disabled = probing;
        let mut row_actions = h_flex()
            .flex_wrap()
            .gap(px(8.))
            .mt(px(4.))
            .child(
                button("stage-save", "保存", BtnKind::Primary, save_disabled, false).when(
                    !save_disabled,
                    |el| {
                        el.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.save_stage(index, window, cx);
                        }))
                    },
                ),
            )
            .child(
                button(
                    "stage-test",
                    "测试连接",
                    BtnKind::Default,
                    test_disabled,
                    false,
                )
                .when(!test_disabled, |el| {
                    el.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.test_stage_connection(index, cx);
                    }))
                }),
            );
        if stored_token {
            row_actions = row_actions.child(
                button(
                    "stage-clear-token",
                    "清除 Token",
                    BtnKind::Ghost,
                    probing,
                    false,
                )
                .when(!probing, |el| {
                    el.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.clear_stage_token(index, window, cx);
                    }))
                }),
            );
        }
        if let Some(text) = &hint {
            row_actions = row_actions.child(muted(text.clone()));
        }

        let mut body = v_flex()
            .w_full()
            .px(px(12.))
            .pt(px(12.))
            .pb(px(14.))
            .border_t_1()
            .border_color(border())
            .gap(px(9.))
            .child(row1)
            .child(row2)
            .child(row3)
            .child(pass_field)
            .child(tls_check)
            .child(abort_check)
            .child(row_actions);

        if let Some(result) = &probe {
            let (bg_color, border_color, text_color) = if result.ok {
                (tint(0x35c46b, 0x1a), tint(0x35c46b, 0x59), rgb(0x86e0a9))
            } else {
                (tint(0xf0564a, 0x1a), tint(0xf0564a, 0x59), rgb(0xffada5))
            };
            body = body.child(
                div()
                    .mt(px(2.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(border_color)
                    .bg(bg_color)
                    .text_size(px(13.))
                    .text_color(text_color)
                    .child(result.message.clone()),
            );
        }

        card = card.child(body);
        card.into_any_element()
    }

    fn render_template_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let draft = self.template_draft(cx);
        let preview = Backend::preview_template(&draft);
        let variables = Backend::template_variables();
        let use_failure = self.template.use_failure;
        let hint = self.template.hint.clone();

        let title_input = self.template.title.clone();
        let body_input = self.template.body.clone();
        let failure_title_input = self.template.failure_title.clone();
        let failure_body_input = self.template.failure_body.clone();
        let cancelled_title_input = self.template.cancelled_title.clone();
        let cancelled_body_input = self.template.cancelled_body.clone();

        let chips: Vec<AnyElement> = variables
            .iter()
            .map(|v| {
                let key = v.key.clone();
                let label = format!("{{{{{}}}}}", v.key);
                h_flex()
                    .id(format!("var-chip-{}", v.key))
                    .px(px(9.))
                    .py(px(3.))
                    .rounded(px(999.))
                    .border_1()
                    .border_color(border_strong())
                    .bg(panel2_bg())
                    .text_color(rgb(0xa9b8d8))
                    .font_family(MONO_FONT)
                    .text_size(px(11.5))
                    .cursor_pointer()
                    .hover(|style| style.border_color(accent()).text_color(text()))
                    .child(label)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.insert_template_variable(&key, window, cx);
                    }))
                    .into_any_element()
            })
            .collect();

        let success_row = form_row(
            field("成功标题", text_field(&title_input, false)),
            v_flex()
                .gap(px(5.))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(text_dim())
                        .child("成功内容"),
                )
                .child(text_area(&body_input, false, px(58.))),
        );

        let mut body = v_flex()
            .w_full()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(6.))
                    .mb(px(12.))
                    .children(chips),
            )
            .child(success_row)
            .child(
                checkbox_row(
                    "use-failure-template",
                    "存在失败时使用另一套文案",
                    use_failure,
                    false,
                )
                .mb(px(11.))
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.template.use_failure = !this.template.use_failure;
                    cx.notify();
                })),
            );

        if use_failure {
            body = body.child(form_row(
                field("失败标题", text_field(&failure_title_input, false)),
                v_flex()
                    .gap(px(5.))
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(text_dim())
                            .child("失败内容"),
                    )
                    .child(text_area(&failure_body_input, false, px(58.))),
            ));
        }

        // 取消通知的文案一直生效，因此单独给出编辑入口。
        body = body
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(text_dim())
                    .mb(px(6.))
                    .child("任务被手动取消时的文案"),
            )
            .child(form_row(
                field("取消标题", text_field(&cancelled_title_input, false)),
                v_flex()
                    .gap(px(5.))
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(text_dim())
                            .child("取消内容"),
                    )
                    .child(text_area(&cancelled_body_input, false, px(58.))),
            ));

        let mut row_actions = h_flex().flex_wrap().gap(px(8.)).mt(px(4.)).child(
            button("save-template", "保存文案", BtnKind::Primary, false, false).on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.save_template(window, cx);
                }),
            ),
        );
        if let Some(text) = &hint {
            row_actions = row_actions.child(muted(text.clone()));
        }
        body = body.child(row_actions);

        let preview = render_preview(&preview);
        body = body.child(preview);

        panel()
            .w_full()
            .flex_shrink_0()
            .child(
                h_flex()
                    .justify_between()
                    .mb(px(10.))
                    .child(panel_heading("完成通知文案"))
                    .child(muted("支持 {{变量}} 占位符")),
            )
            .child(body)
            .into_any_element()
    }
}

fn render_preview(preview: &jenkins_pipeline_core::notify::PreviewContent) -> Div {
    let toast = |title: String, body: String, tone: Rgba| {
        h_flex()
            .items_start()
            .gap(px(10.))
            .px(px(13.))
            .py(px(10.))
            .rounded(px(9.))
            .border_1()
            .border_color(border())
            .bg(panel2_bg())
            .child(div().w(px(3.)).self_stretch().bg(tone))
            .child(
                v_flex()
                    .gap(px(3.))
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(text())
                            .child(title),
                    )
                    .child(div().text_size(px(13.)).text_color(text_dim()).child(body)),
            )
    };
    v_flex()
        .mt(px(14.))
        .w_full()
        .gap(px(8.))
        .child(
            div()
                .text_size(px(12.5))
                .text_color(text_dim())
                .child("预览（示例数据）"),
        )
        .child(toast(
            preview.success_title.clone(),
            preview.success_body.clone(),
            ok(),
        ))
        .child(toast(
            preview.failure_title.clone(),
            preview.failure_body.clone(),
            bad(),
        ))
}

fn render_help_panel() -> AnyElement {
    let items = [
        "在「流水线环境」里按发布顺序添加环境（如 dev → sit → uat → prod）。每个环境填好 Jenkins 地址、用户名，并粘贴 API Token 后保存。Token 会存进 Windows 凭据管理器，不会写进配置文件。",
        "用 ↑ ↓ 调整顺序 —— 顺序就是执行顺序。点标题栏展开编辑。",
        "每个环境可以单独勾选「本级失败后中止整条流水线」。不勾选时，某一级失败只会把该级标为失败，后面的环境照样继续发布。",
        "点「测试连接」确认每个环境都能通，并核对 Jenkins 版本。",
        "回到「发布」页添加服务名。约定各环境上是同名 Job，工具会用各自的地址分别触发。",
        "勾选要发布的服务（常用的可以点 ★ 标记）后点「加入队列」。所有服务并行执行，每个服务自己沿环境链逐级推进；每个任务跑完会单独弹一次系统通知。",
    ];
    let rows: Vec<AnyElement> = items
        .iter()
        .enumerate()
        .map(|(i, text)| {
            div()
                .flex()
                .flex_row()
                .items_start()
                .gap(px(8.))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(13.5))
                        .text_color(text_dim())
                        .child(format!("{}.", i + 1)),
                )
                .child(
                    div()
                        .flex_1()
                        .text_size(px(13.5))
                        .text_color(text_dim())
                        .child((*text).to_string()),
                )
                .into_any_element()
        })
        .collect();

    panel()
        .w_full()
        .flex_shrink_0()
        .child(h_flex().mb(px(10.)).child(panel_heading("使用说明")))
        .child(v_flex().w_full().gap(px(7.)).children(rows))
        .into_any_element()
}
