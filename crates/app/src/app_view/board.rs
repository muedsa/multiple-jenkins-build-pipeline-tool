//! 发布队列卡片、日志面板与底部完成汇总条。

use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::*;
use jenkins_pipeline_core::notify::humanize_duration;
use jenkins_pipeline_core::queue::{LogEntry, StageRun, StageStatus, Task};

use super::{AppView, task_is_running};
use crate::icons;
use crate::theme::*;
use crate::widgets::*;

/// Jenkins Pipeline 阶段状态的图标与配色。
fn pipeline_stage_meta(status: &str) -> (Icon, Rgba) {
    match status {
        "SUCCESS" => (icons::check(), ok()),
        "IN_PROGRESS" => (icons::spinner(), run()),
        "FAILED" => (icons::close(), bad()),
        "ABORTED" => (icons::ban(), warn()),
        "NOT_EXECUTED" => (icons::circle(), text_dim()),
        "PAUSED_PENDING_INPUT" => (icons::pause(), warn()),
        _ => (icons::ellipsis(), text_dim()),
    }
}

fn render_pipeline_strip(stage: &StageRun) -> AnyElement {
    let mut spans: Vec<AnyElement> = Vec::new();
    for item in &stage.pipeline_stages {
        let (icon, tone) = pipeline_stage_meta(&item.status);
        let current = stage.current_stage.as_deref() == Some(item.name.as_str());
        let mut span = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.))
            .whitespace_nowrap()
            .when(current, |el| {
                el.text_color(text()).font_weight(FontWeight::SEMIBOLD)
            })
            .child(icon.text_color(tone).size(px(11.)))
            .child(item.name.clone());
        if item.duration_secs > 0 {
            span = span.child(
                div()
                    .text_color(text_dim())
                    .child(humanize_duration(item.duration_secs)),
            );
        }
        spans.push(span.into_any_element());
    }
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(px(8.))
        .pl(px(8.))
        .py(px(2.))
        .border_l_1()
        .border_color(border_strong())
        .text_size(px(11.))
        .text_color(text_dim())
        .children(spans)
        .into_any_element()
}

fn render_stage_row(stage: &StageRun) -> AnyElement {
    let is_link = stage.url.starts_with("http");
    let status = stage.status;
    let mut meta = h_flex()
        .ml_auto()
        .min_w_0()
        .gap(px(7.))
        .overflow_hidden()
        .text_color(text_dim())
        .text_size(px(11.5));
    if let Some(number) = stage.build_number {
        meta = meta.child(div().font_family(MONO_FONT).child(format!("#{number}")));
    }
    if stage.duration_secs > 0 {
        meta = meta.child(humanize_duration(stage.duration_secs));
    }
    if status == StageStatus::Running {
        if let Some(started) = &stage.started_at {
            meta = meta.child(format!("开始于 {started}"));
        }
    }

    let mut row = h_flex()
        .gap(px(8.))
        .px(px(7.))
        .py(px(4.))
        .rounded(px(6.))
        .bg(rgba(0xffffff08))
        .text_size(px(12.5))
        .child(
            h_flex()
                .flex_shrink_0()
                .px(px(7.))
                .py(px(1.))
                .rounded(px(4.))
                .bg(tint(0x4c8dff, 0x2e))
                .text_color(rgb(0x9dc0ff))
                .font_family(MONO_FONT)
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(stage.env.clone()),
        )
        .child(status_badge(status, true))
        .child(meta);
    if is_link {
        let url = stage.url.clone();
        row = row.child(
            div()
                .id(format!("stage-link-{}-{}", stage.env, stage.url))
                .flex_shrink_0()
                .text_size(px(11.5))
                .text_color(accent())
                .cursor_pointer()
                .hover(|style| style.text_color(rgb(0x8fb8ff)).underline())
                .child(
                    h_flex()
                        .gap(px(3.))
                        .child("日志")
                        .child(icons::external_link().size(px(11.))),
                )
                .on_click(move |_: &ClickEvent, _window, cx| {
                    cx.open_url(&url);
                }),
        );
    }

    let mut block = v_flex().gap(px(3.)).w_full().child(row);
    if !stage.pipeline_stages.is_empty() {
        block = block.child(render_pipeline_strip(stage));
    }
    if let Some(passed) = &stage.passed_on_stage {
        block = block.child(
            div()
                .self_start()
                .text_size(px(11.))
                .text_color(warn())
                .bg(tint(0xe8a33d, 0x24))
                .rounded(px(4.))
                .px(px(6.))
                .py(px(1.))
                .child(format!("按阶段「{passed}」提前放行")),
        );
    }
    block.into_any_element()
}

impl AppView {
    fn render_task_card(
        &mut self,
        task: Task,
        card_width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let running = task_is_running(&task);
        let busy = self.task_busy;
        let left_color = match task.status {
            StageStatus::Success => ok(),
            StageStatus::Failed => bad(),
            StageStatus::Running | StageStatus::Queued => run(),
            StageStatus::Cancelled => warn(),
            _ => border_strong(),
        };
        let task_id_cancel = task.id.clone();
        let task_id_resend = task.id.clone();

        let action = if running {
            icon_button(
                format!("task-cancel-{}", task.id),
                icons::ban(),
                busy,
                true,
                false,
            )
            .when(!busy, |el| {
                el.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.cancel_task(&task_id_cancel, cx);
                }))
            })
        } else {
            let no_notification = task.notification.is_none();
            let disabled = busy || no_notification;
            icon_button(
                format!("task-resend-{}", task.id),
                icons::resend(),
                disabled,
                false,
                false,
            )
            .when(!disabled, |el| {
                el.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.resend_task(&task_id_resend, cx);
                }))
            })
        };

        let header = h_flex()
            .justify_between()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(text())
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(task.service.clone()),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap(px(2.))
                    .child(status_badge(task.status, false))
                    .child(action),
            );

        let mut card = v_flex()
            .w_full()
            .p(px(11.))
            .pl(px(14.))
            .gap(px(7.))
            .child(header);

        for stage in &task.stages {
            card = card.child(render_stage_row(stage));
        }

        let footer_text = if let Some(finished) = &task.finished_at {
            format!(
                "{finished} 结束 · 耗时 {}",
                humanize_duration(task.elapsed_secs)
            )
        } else {
            format!("入队于 {}", task.queued_at)
        };
        card = card.child(
            div()
                .text_size(px(12.5))
                .text_color(text_dim())
                .child(footer_text),
        );
        if let Some(error) = &task.error {
            card = card.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(0xff9d95))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(error.clone()),
            );
        }
        div()
            .relative()
            .w(px(card_width))
            .flex_shrink_0()
            .bg(panel2_bg())
            .border_1()
            .border_color(border())
            .rounded(px(8.))
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(3.))
                    .bg(left_color),
            )
            .child(card)
            .into_any_element()
    }

    pub(super) fn render_board_panel(
        &mut self,
        width: Pixels,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let queue = self.queue.clone();
        let busy = self.task_busy;
        let status_text = {
            let running = queue.running_count + queue.pending_count > 0;
            let base = if running {
                format!(
                    "{} 执行中 / {} 等待",
                    queue.running_count, queue.pending_count
                )
            } else if !queue.tasks.is_empty() {
                "全部结束".to_string()
            } else {
                "空".to_string()
            };
            if queue.tasks.is_empty() {
                base
            } else {
                format!(
                    "{base} · {} 成功 / {} 失败",
                    queue.success_count, queue.failed_count
                )
            }
        };
        let has_terminal = queue.tasks.iter().any(|t| is_terminal(t.status));

        let title_row = h_flex()
            .flex_shrink_0()
            .justify_between()
            .gap(px(10.))
            .mb(px(10.))
            .child(panel_heading("发布队列"))
            .child(
                h_flex()
                    .gap(px(10.))
                    .child(muted(status_text))
                    .when(has_terminal, |el| {
                        el.child(
                            button("clear-finished", "清理已结束", BtnKind::Ghost, busy, false)
                                .when(!busy, |el| {
                                    el.on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                        this.clear_finished(cx);
                                    }))
                                }),
                        )
                    }),
            );

        let body: AnyElement = if queue.tasks.is_empty() {
            div()
                .text_color(text_dim())
                .text_size(px(13.5))
                .px(px(2.))
                .py(px(14.))
                .child(if self.selected.is_empty() {
                    "还没有任务。先在左侧勾选服务，再点「加入队列」。"
                } else {
                    "点「加入队列」把选中的服务排进队列。"
                })
                .into_any_element()
        } else {
            let cols: usize = if narrow {
                1
            } else {
                let inner = (f32::from(width) - 478.0).max(300.0);
                (((inner + 10.0) / (268.0 + 10.0)).floor() as usize).max(1)
            };
            let inner = if narrow {
                800.0
            } else {
                (f32::from(width) - 478.0).max(300.0)
            };
            let card_width = ((inner - (cols - 1) as f32 * 10.0) / cols as f32).max(220.0);
            let tasks = queue.tasks.clone();
            let mut rows: Vec<AnyElement> = Vec::new();
            for chunk in tasks.chunks(cols) {
                let mut row = div().flex().flex_row().items_start().gap(px(10.)).w_full();
                for task in chunk {
                    row = row.child(self.render_task_card(task.clone(), card_width, cx));
                }
                rows.push(row.into_any_element());
            }
            div()
                .id("board-scroll")
                .w_full()
                .min_h_0()
                .overflow_y_scroll()
                .child(v_flex().w_full().gap(px(10.)).children(rows))
                .into_any_element()
        };

        panel()
            .w_full()
            .flex_shrink_0()
            .overflow_hidden()
            .when(narrow, |el| el.h(px(420.)))
            .when(!narrow, |el| el.max_h(relative(0.52)))
            .child(title_row)
            .child(body)
            .into_any_element()
    }

    pub(super) fn render_logs_panel(&mut self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let auto_scroll = self.auto_scroll;
        let entries: Vec<AnyElement> = if self.logs.is_empty() {
            vec![
                div()
                    .text_color(text_dim())
                    .text_size(px(12.))
                    .child("暂无日志。")
                    .into_any_element(),
            ]
        } else {
            self.logs.iter().map(render_log_line).collect()
        };

        let header = h_flex()
            .flex_shrink_0()
            .justify_between()
            .mb(px(10.))
            .child(panel_heading("日志"))
            .child(
                checkbox_small("auto-scroll", "自动滚动", auto_scroll).on_click(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        this.auto_scroll = !this.auto_scroll;
                        if this.auto_scroll {
                            this.log_scroll.scroll_to_bottom();
                        }
                        cx.notify();
                    },
                )),
            );

        panel()
            .w_full()
            .when(narrow, |el| el.h(px(260.)))
            .when(!narrow, |el| el.flex_1().min_h_0())
            .child(header)
            .child(
                div()
                    .id("log-box")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.log_scroll)
                    .bg(log_bg())
                    .border_1()
                    .border_color(border())
                    .rounded(px(8.))
                    .px(px(11.))
                    .py(px(9.))
                    .font_family(MONO_FONT)
                    .text_size(px(12.))
                    .children(entries),
            )
            .into_any_element()
    }

    pub(super) fn render_result_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let finished = !self.is_running() && !self.queue.tasks.is_empty();
        if !finished {
            return None;
        }
        let signature = self.summary_signature();
        if self.summary_dismissed.as_deref() == Some(signature.as_str()) {
            return None;
        }
        let failed = self.queue.failed_count;
        let tasks_len = self.queue.tasks.len();
        let success = self.queue.success_count;
        let busy = self.task_busy;
        let dismiss_sig = signature.clone();
        let (title, accent_color) = if failed > 0 {
            (format!("队列已完成，{failed} 个任务失败"), bad())
        } else {
            ("队列已全部完成".to_string(), ok())
        };

        let bar = h_flex()
            .id("result-bar")
            .gap(px(18.))
            .px(px(18.))
            .py(px(12.))
            .rounded(px(12.))
            .bg(panel2_bg())
            .border_1()
            .border_color(border_strong())
            .child(
                div()
                    .w(px(4.))
                    .self_stretch()
                    .rounded(px(2.))
                    .bg(accent_color),
            )
            .child(
                v_flex()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(text())
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(13.5))
                            .text_color(text_dim())
                            .child(format!(
                                "共 {tasks_len} 个任务：{success} 成功 / {failed} 失败"
                            )),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap(px(6.))
                    .child(
                        button("result-clear", "清理已结束", BtnKind::Ghost, busy, false).when(
                            !busy,
                            |el| {
                                el.on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                    this.clear_finished(cx);
                                }))
                            },
                        ),
                    )
                    .child(
                        icon_button("result-close", icons::close(), false, false, false).on_click(
                            cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                this.summary_dismissed = Some(dismiss_sig.clone());
                                cx.notify();
                            }),
                        ),
                    ),
            );

        // 汇总条放在根布局的常规流底部：不覆盖在滚动日志之上，避免命中测试被滚动区抢走。
        Some(
            div()
                .flex()
                .flex_shrink_0()
                .justify_center()
                .w_full()
                .pb(px(12.))
                .child(bar)
                .into_any_element(),
        )
    }
}

fn render_log_line(entry: &LogEntry) -> AnyElement {
    let msg_color = match entry.level.as_str() {
        "success" => ok(),
        "error" => rgb(0xff8b81),
        "warn" => warn(),
        _ => rgb(0xb9c1d0),
    };
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(9.))
        .child(
            div()
                .flex_shrink_0()
                .text_color(rgb(0x5b6474))
                .child(entry.time.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(msg_color)
                .child(entry.message.clone()),
        )
        .into_any_element()
}
