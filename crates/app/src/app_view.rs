//! GPUI 根视图：所有界面状态都集中在这里，再按页面拆到子模块里渲染。

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_channel::Receiver;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::*;
use jenkins_pipeline_core::config::{AppConfig, BuildParam, Service, StageConfig, TemplateConfig};
use jenkins_pipeline_core::jenkins::RemoteJob;
use jenkins_pipeline_core::notify::NotificationContent;
use jenkins_pipeline_core::queue::{LogEntry, QueueEvent, QueueSnapshot, StageStatus, Task};

use crate::backend::{AppEvent, Backend, ProbeResult, StageToken};
use crate::platform;
use crate::theme::*;
use crate::widgets::*;

mod board;
mod modals;
mod picker;
mod settings_ui;

static NEXT_FORM_ID: AtomicU64 = AtomicU64::new(1);

fn next_form_id() -> u64 {
    NEXT_FORM_ID.fetch_add(1, Ordering::SeqCst)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Publish,
    Settings,
}

/// 一个流水线环境的编辑表单状态。
pub(super) struct StageFormState {
    pub(super) id: u64,
    /// 上一次保存下来的环境（用于判断是否改名、是否要重建表单）。
    pub(super) saved: StageConfig,
    pub(super) open: bool,
    pub(super) stored_token: bool,
    pub(super) name: Entity<InputState>,
    pub(super) base_url: Entity<InputState>,
    pub(super) username: Entity<InputState>,
    /// 仅用于本次输入的 API Token（密码型），保存成功后清空。
    pub(super) token: Entity<InputState>,
    pub(super) poll: Entity<InputState>,
    pub(super) timeout: Entity<InputState>,
    pub(super) pass_on_stage: Entity<InputState>,
    pub(super) insecure_tls: bool,
    pub(super) abort_on_failure: bool,
    pub(super) hint: Option<String>,
    pub(super) probe: Option<ProbeResult>,
    /// 正在等待结果的「测试连接」请求 id。
    pub(super) probe_id: Option<u64>,
}

/// 通知文案编辑表单状态。
pub(super) struct TemplateFormState {
    pub(super) title: Entity<InputState>,
    pub(super) body: Entity<TextareaState>,
    pub(super) use_failure: bool,
    pub(super) failure_title: Entity<InputState>,
    pub(super) failure_body: Entity<TextareaState>,
    pub(super) cancelled_title: Entity<InputState>,
    pub(super) cancelled_body: Entity<TextareaState>,
    pub(super) hint: Option<String>,
}

pub(super) struct ParamRowState {
    pub(super) key: Entity<InputState>,
    pub(super) value: Entity<InputState>,
}

/// 新增 / 编辑服务的弹窗状态。
pub(super) struct ServiceModalState {
    pub(super) original_name: Option<String>,
    pub(super) name: Entity<InputState>,
    pub(super) favorite: bool,
    pub(super) params: Vec<ParamRowState>,
}

/// 从 Jenkins 搜索添加服务的弹窗状态。
pub(super) struct RemotePickerState {
    pub(super) request_id: u64,
    pub(super) stage_label: String,
    pub(super) existing: Vec<String>,
    pub(super) jobs: Option<Vec<RemoteJob>>,
    pub(super) loading: bool,
    pub(super) error: Option<String>,
    pub(super) keyword: Entity<InputState>,
    pub(super) picked: Vec<String>,
    pub(super) busy: bool,
}

pub(super) enum ConfirmAction {
    DeleteService(String),
    DeleteStage(String),
}

pub(super) struct ConfirmState {
    pub(super) message: String,
    pub(super) confirm_label: String,
    pub(super) action: ConfirmAction,
}

pub struct AppView {
    pub(super) backend: Arc<Backend>,
    pub(super) config: AppConfig,
    pub(super) tokens: Vec<StageToken>,
    pub(super) page: Page,
    pub(super) selected: Vec<String>,
    pub(super) queue: QueueSnapshot,
    pub(super) logs: Vec<LogEntry>,
    pub(super) error: Option<String>,
    pub(super) notice: Option<String>,
    pub(super) starting: bool,
    pub(super) task_busy: bool,
    pub(super) auto_scroll: bool,
    pub(super) summary_dismissed: Option<String>,
    pub(super) last_seq: u64,
    pub(super) log_scroll: ScrollHandle,

    // 服务选择区
    pub(super) keyword: Entity<InputState>,
    pub(super) favorites_only: bool,
    pub(super) adding: bool,
    pub(super) draft_names: Entity<TextareaState>,

    // 设置页
    pub(super) stage_forms: Vec<StageFormState>,
    pub(super) template: TemplateFormState,

    // 弹窗
    pub(super) service_modal: Option<ServiceModalState>,
    pub(super) remote: Option<RemotePickerState>,
    pub(super) confirm: Option<ConfirmState>,

    pub(super) next_request_id: u64,
    pub(super) _subs: Vec<Subscription>,
}

fn input_entity(
    window: &mut Window,
    cx: &mut Context<AppView>,
    placeholder: &str,
    value: &str,
    masked: bool,
) -> Entity<InputState> {
    let placeholder = placeholder.to_string();
    let value = value.to_string();
    cx.new(move |cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
            .masked(masked)
    })
}

fn textarea_entity(
    window: &mut Window,
    cx: &mut Context<AppView>,
    placeholder: &str,
    value: &str,
) -> Entity<TextareaState> {
    let placeholder = placeholder.to_string();
    let value = value.to_string();
    cx.new(move |cx| {
        TextareaState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
    })
}

fn has_token(tokens: &[StageToken], name: &str) -> bool {
    tokens
        .iter()
        .find(|t| t.name == name)
        .map(|t| t.has_token)
        .unwrap_or(false)
}

impl StageFormState {
    fn new(
        window: &mut Window,
        cx: &mut Context<AppView>,
        stage: &StageConfig,
        stored_token: bool,
    ) -> Self {
        let name = input_entity(window, cx, "dev / sit / uat / prod", &stage.name, false);
        let base_url = input_entity(
            window,
            cx,
            "http://jenkins-dev.internal:8080",
            &stage.base_url,
            false,
        );
        let username = input_entity(window, cx, "Jenkins 登录账号", &stage.username, false);
        let token_placeholder = if stored_token {
            "已保存，留空则不修改"
        } else {
            "粘贴 Jenkins API Token"
        };
        let token = input_entity(window, cx, token_placeholder, "", true);
        let poll = input_entity(window, cx, "", &stage.poll_interval_secs.to_string(), false);
        let timeout = input_entity(window, cx, "", &stage.timeout_minutes.to_string(), false);
        let pass_on_stage = input_entity(
            window,
            cx,
            "留空 = 按整条构建的结果判定；例如 Deploy",
            &stage.pass_on_stage,
            false,
        );
        Self {
            id: next_form_id(),
            saved: stage.clone(),
            open: false,
            stored_token,
            name,
            base_url,
            username,
            token,
            poll,
            timeout,
            pass_on_stage,
            insecure_tls: stage.insecure_tls,
            abort_on_failure: stage.abort_on_failure,
            hint: None,
            probe: None,
            probe_id: None,
        }
    }

    fn stage_inputs(&self) -> [&Entity<InputState>; 7] {
        [
            &self.name,
            &self.base_url,
            &self.username,
            &self.token,
            &self.poll,
            &self.timeout,
            &self.pass_on_stage,
        ]
    }
}

impl AppView {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        backend: Arc<Backend>,
        events: Receiver<AppEvent>,
    ) -> Self {
        let mut error: Option<String> = None;
        let config = match backend.get_config() {
            Ok(c) => c,
            Err(e) => {
                error = Some(e);
                AppConfig::default()
            }
        };
        let tokens = match backend.token_status() {
            Ok(t) => t,
            Err(e) => {
                error.get_or_insert(e);
                Vec::new()
            }
        };
        let queue = backend.queue_status();
        let selected = {
            let showing: Vec<&String> = config.services.iter().map(|s| &s.name).collect();
            let remembered: Vec<String> = config
                .last_selection
                .iter()
                .filter(|n| showing.iter().any(|e| *e == *n))
                .cloned()
                .collect();
            if !remembered.is_empty() {
                remembered
            } else {
                config
                    .services
                    .iter()
                    .filter(|s| s.favorite)
                    .map(|s| s.name.clone())
                    .collect()
            }
        };

        let mut subs: Vec<Subscription> = Vec::new();

        // ---- 服务选择区的输入 ----
        let keyword = input_entity(window, cx, "搜索服务名…", "", false);
        subs.push(cx.subscribe(&keyword, |_this, _e, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
        let draft_names = textarea_entity(
            window,
            cx,
            "每行一个服务名，也可用逗号分隔\norder-service\nuser-service",
            "",
        );
        subs.push(
            cx.subscribe(&draft_names, |_this, _e, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        );

        // ---- 通知模板输入 ----
        let tpl = &config.template;
        let title = input_entity(window, cx, "", &tpl.title, false);
        let body = textarea_entity(window, cx, "", &tpl.body);
        let failure_title = input_entity(window, cx, "", &tpl.failure_title, false);
        let failure_body = textarea_entity(window, cx, "", &tpl.failure_body);
        let cancelled_title = input_entity(window, cx, "", &tpl.cancelled_title, false);
        let cancelled_body = textarea_entity(window, cx, "", &tpl.cancelled_body);
        for input in [&title, &failure_title, &cancelled_title] {
            subs.push(cx.subscribe(input, |this, _e, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.template.hint = None;
                    cx.notify();
                }
            }));
        }
        for input in [&body, &failure_body, &cancelled_body] {
            subs.push(cx.subscribe(input, |this, _e, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.template.hint = None;
                    cx.notify();
                }
            }));
        }
        let template = TemplateFormState {
            title,
            body,
            use_failure: tpl.use_failure_template,
            failure_title,
            failure_body,
            cancelled_title,
            cancelled_body,
            hint: None,
        };

        // ---- 各环境表单 ----
        let mut stage_forms = Vec::with_capacity(config.stages.len());
        for stage in &config.stages {
            let stored = has_token(&tokens, &stage.name);
            let form = StageFormState::new(window, cx, stage, stored);
            let id = form.id;
            for input in form.stage_inputs() {
                subs.push(
                    cx.subscribe(input, move |this, _e, event: &InputEvent, cx| {
                        if matches!(event, InputEvent::Change) {
                            if let Some(form) = this.stage_forms.iter_mut().find(|f| f.id == id) {
                                form.hint = None;
                            }
                            cx.notify();
                        }
                    }),
                );
            }
            stage_forms.push(form);
        }

        // ---- 后台事件循环 ----
        cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                match event {
                    AppEvent::Queue(ev) => {
                        if this
                            .update(cx, |view, cx| view.on_queue_event(ev, cx))
                            .is_err()
                        {
                            break;
                        }
                    }
                    AppEvent::Notify(content) => {
                        cx.update(|cx| present_notification(cx, &content));
                    }
                    AppEvent::Probe { request_id, result } => {
                        let _ = this
                            .update(cx, |view, cx| view.on_probe_result(request_id, result, cx));
                    }
                    AppEvent::RemoteJobs { request_id, result } => {
                        let _ =
                            this.update(cx, |view, cx| view.on_remote_jobs(request_id, result, cx));
                    }
                    AppEvent::ShowMainWindow => {
                        cx.update(|cx| {
                            platform::show_main_window();
                            cx.refresh_windows();
                        });
                    }
                    AppEvent::Quit => {
                        platform::set_quitting();
                        platform::shutdown_tray();
                        cx.update(|cx| cx.quit());
                        break;
                    }
                }
            }
        })
        .detach();

        Self {
            backend,
            config,
            tokens,
            page: Page::Publish,
            selected,
            queue,
            logs: Vec::new(),
            error,
            notice: None,
            starting: false,
            task_busy: false,
            auto_scroll: true,
            summary_dismissed: None,
            last_seq: 0,
            log_scroll: ScrollHandle::new(),
            keyword,
            favorites_only: false,
            adding: false,
            draft_names,
            stage_forms,
            template,
            service_modal: None,
            remote: None,
            confirm: None,
            next_request_id: 1,
            _subs: subs,
        }
    }

    // ---- 基础辅助 ----

    pub(super) fn set_error(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.error = Some(message.into());
        cx.notify();
    }

    pub(super) fn stage_chain(&self) -> String {
        self.config
            .stages
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
            .join(" → ")
    }

    pub(super) fn readiness(&self) -> Vec<String> {
        let mut missing = Vec::new();
        if self.config.stages.is_empty() {
            missing.push("至少一个流水线环境".to_string());
            return missing;
        }
        for stage in &self.config.stages {
            let label: &str = if stage.name.is_empty() {
                "（未命名环境）"
            } else {
                &stage.name
            };
            if stage.base_url.trim().is_empty() {
                missing.push(format!("{label} 的 Jenkins 地址"));
            }
            if stage.username.trim().is_empty() {
                missing.push(format!("{label} 的用户名"));
            }
            if !has_token(&self.tokens, &stage.name) {
                missing.push(format!("{label} 的 API Token"));
            }
        }
        missing
    }

    pub(super) fn summary_signature(&self) -> String {
        format!(
            "{}:{}:{}",
            self.queue.tasks.len(),
            self.queue.success_count,
            self.queue.failed_count
        )
    }

    pub(super) fn is_running(&self) -> bool {
        self.queue.running_count + self.queue.pending_count > 0
    }

    // ---- 配置同步 ----

    /// 用后端返回的新配置刷新根状态，并重建 / 重排环境表单。
    pub(super) fn apply_config(
        &mut self,
        config: AppConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config = config;
        self.reload_tokens(window, cx);
        self.sync_stage_forms(window, cx);
        cx.notify();
    }

    pub(super) fn reload_tokens(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.backend.token_status() {
            Ok(tokens) => {
                for form in &mut self.stage_forms {
                    let stored = has_token(&tokens, &form.saved.name);
                    form.stored_token = stored;
                    let placeholder = if stored {
                        "已保存，留空则不修改"
                    } else {
                        "粘贴 Jenkins API Token"
                    };
                    form.token.update(cx, |state, cx| {
                        state.set_placeholder(placeholder, window, cx);
                    });
                }
                self.tokens = tokens;
            }
            Err(e) => {
                self.error = Some(e);
            }
        }
        cx.notify();
    }

    /// 让环境表单列表与配置保持同序：已有表单保留（展开状态与草稿不丢），
    /// 新增环境新建表单，被删掉的环境移除表单。
    fn sync_stage_forms(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let stages = self.config.stages.clone();
        let tokens = self.tokens.clone();
        let mut old: Vec<Option<StageFormState>> = std::mem::take(&mut self.stage_forms)
            .into_iter()
            .map(Some)
            .collect();
        let mut forms = Vec::with_capacity(stages.len());
        for stage in &stages {
            let stored = has_token(&tokens, &stage.name);
            let found = old.iter().position(|f| {
                f.as_ref()
                    .map(|f| f.saved.name == stage.name)
                    .unwrap_or(false)
            });
            if let Some(pos) = found {
                let mut form = old[pos].take().expect("表单存在");
                form.saved = stage.clone();
                form.stored_token = stored;
                forms.push(form);
            } else {
                let form = StageFormState::new(window, cx, stage, stored);
                let id = form.id;
                for input in form.stage_inputs() {
                    let sub = cx.subscribe(input, move |this, _e, event: &InputEvent, cx| {
                        if matches!(event, InputEvent::Change) {
                            if let Some(form) = this.stage_forms.iter_mut().find(|f| f.id == id) {
                                form.hint = None;
                            }
                            cx.notify();
                        }
                    });
                    self._subs.push(sub);
                }
                forms.push(form);
            }
        }
        self.stage_forms = forms;
    }

    // ---- 后台事件 ----

    fn on_queue_event(&mut self, event: QueueEvent, cx: &mut Context<Self>) {
        if event.seq <= self.last_seq {
            return;
        }
        self.last_seq = event.seq;
        self.queue = event.queue;
        if !event.logs.is_empty() {
            self.logs.extend(event.logs);
            if self.auto_scroll {
                self.log_scroll.scroll_to_bottom();
            }
        }
        cx.notify();
    }

    fn on_probe_result(&mut self, request_id: u64, result: ProbeResult, cx: &mut Context<Self>) {
        if let Some(form) = self
            .stage_forms
            .iter_mut()
            .find(|f| f.probe_id == Some(request_id))
        {
            form.probe = Some(result);
            form.probe_id = None;
            cx.notify();
        }
    }

    fn on_remote_jobs(
        &mut self,
        request_id: u64,
        result: Result<Vec<RemoteJob>, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(remote) = self.remote.as_mut() else {
            return;
        };
        if remote.request_id != request_id {
            return;
        }
        remote.loading = false;
        match result {
            Ok(jobs) => {
                remote.jobs = Some(jobs);
                remote.error = None;
            }
            Err(e) => remote.error = Some(e),
        }
        cx.notify();
    }

    // ---- 发布页操作 ----

    pub(super) fn toggle_service(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(pos) = self.selected.iter().position(|n| n == name) {
            self.selected.remove(pos);
        } else {
            self.selected.push(name.to_string());
        }
        cx.notify();
    }

    pub(super) fn toggle_favorite(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.backend.toggle_favorite(name) {
            Ok(updated) => self.apply_config(updated, window, cx),
            Err(e) => self.set_error(e, cx),
        }
    }

    pub(super) fn request_delete_service(&mut self, name: &str, cx: &mut Context<Self>) {
        self.confirm = Some(ConfirmState {
            message: format!("确定删除服务「{name}」吗？"),
            confirm_label: "删除".to_string(),
            action: ConfirmAction::DeleteService(name.to_string()),
        });
        cx.notify();
    }

    pub(super) fn submit_manual_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.draft_names.read(cx).value().to_string();
        let names: Vec<String> = draft
            .split(|c: char| {
                c == '\n'
                    || c == '\r'
                    || c == ','
                    || c == '，'
                    || c == ';'
                    || c == '；'
                    || c.is_whitespace()
            })
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .collect();
        if names.is_empty() {
            return;
        }
        let draft_entity = self.draft_names.clone();
        match self.backend.add_services(&names) {
            Ok(updated) => {
                draft_entity.update(cx, |state, cx| state.set_value("", window, cx));
                self.adding = false;
                self.apply_config(updated, window, cx);
            }
            Err(e) => self.set_error(e, cx),
        }
    }

    pub(super) fn submit_enqueue(&mut self, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.set_error("请先勾选要发布的服务", cx);
            return;
        }
        self.error = None;
        self.notice = None;
        self.starting = true;
        let result = self.backend.enqueue_tasks(self.selected.clone());
        self.starting = false;
        match result {
            Ok(ids) => {
                self.notice = Some(format!("已加入队列 {} 个任务，正在并行执行", ids.len()));
            }
            Err(e) => {
                self.error = Some(e);
            }
        }
        cx.notify();
    }

    pub(super) fn cancel_task(&mut self, task_id: &str, cx: &mut Context<Self>) {
        let _ = self.backend.cancel_task(task_id);
        self.notice = Some("已请求取消该任务，其他任务不受影响".to_string());
        cx.notify();
    }

    pub(super) fn resend_task(&mut self, task_id: &str, cx: &mut Context<Self>) {
        match self.backend.resend_notification(task_id) {
            Ok(()) => {
                self.notice = Some("已重新发送该任务的通知".to_string());
            }
            Err(e) => {
                self.error = Some(e);
            }
        }
        cx.notify();
    }

    pub(super) fn clear_finished(&mut self, cx: &mut Context<Self>) {
        let removed = self.backend.clear_finished_tasks();
        self.notice = Some(if removed > 0 {
            format!("已清掉 {removed} 个已结束的任务")
        } else {
            "没有可清理的任务".to_string()
        });
        self.queue = self.backend.queue_status();
        cx.notify();
    }

    // ---- 服务编辑弹窗 ----

    pub(super) fn open_service_modal(
        &mut self,
        service: Option<&Service>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let original_name = service.map(|s| s.name.clone());
        let name_value = service.map(|s| s.name.clone()).unwrap_or_default();
        let name = input_entity(window, cx, "order-service", &name_value, false);
        let sub = cx.subscribe(&name, |_this, _e, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self._subs.push(sub);
        let favorite = service.map(|s| s.favorite).unwrap_or(false);
        let mut params = Vec::new();
        if let Some(s) = service {
            for p in &s.params {
                params.push(self.make_param_row(window, cx, &p.key, &p.value));
            }
        }
        self.service_modal = Some(ServiceModalState {
            original_name,
            name,
            favorite,
            params,
        });
        cx.notify();
    }

    fn make_param_row(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        key: &str,
        value: &str,
    ) -> ParamRowState {
        ParamRowState {
            key: input_entity(window, cx, "参数名，如 BRANCH", key, false),
            value: input_entity(window, cx, "参数值，如 main", value, false),
        }
    }

    pub(super) fn add_param_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.make_param_row(window, cx, "", "");
        if let Some(modal) = self.service_modal.as_mut() {
            modal.params.push(row);
        }
        cx.notify();
    }

    pub(super) fn remove_param_row(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(modal) = self.service_modal.as_mut() {
            if index < modal.params.len() {
                modal.params.remove(index);
            }
        }
        cx.notify();
    }

    pub(super) fn submit_service_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(modal) = self.service_modal.as_ref() else {
            return;
        };
        let name = modal.name.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        let favorite = modal.favorite;
        let original_name = modal.original_name.clone();
        let mut params: Vec<BuildParam> = Vec::new();
        for row in &modal.params {
            let key = row.key.read(cx).value().to_string();
            let value = row.value.read(cx).value().to_string();
            // 丢掉完全空白的参数行，避免提交垃圾数据。
            if !key.trim().is_empty() {
                params.push(BuildParam { key, value });
            }
        }
        let service = Service {
            name: name.clone(),
            favorite,
            params,
        };
        match self.backend.save_service(service, original_name.clone()) {
            Ok(updated) => {
                if let Some(old) = &original_name {
                    if old != &name {
                        for n in &mut self.selected {
                            if n == old {
                                *n = name.clone();
                            }
                        }
                    }
                }
                self.service_modal = None;
                self.apply_config(updated, window, cx);
            }
            Err(e) => self.set_error(e, cx),
        }
    }

    // ---- 远程 Job 弹窗 ----

    pub(super) fn open_remote_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let stage = self.config.stages.first().map(|s| s.name.clone());
        let stage_label = stage.clone().unwrap_or_else(|| "第一个环境".to_string());
        let existing: Vec<String> = self
            .config
            .services
            .iter()
            .map(|s| s.name.clone())
            .collect();
        let request_id = self.next_request_id;
        self.next_request_id += 1;
        let keyword = input_entity(
            window,
            cx,
            "搜索 Job 名，支持文件夹层级，如 team-a/svc",
            "",
            false,
        );
        let sub = cx.subscribe(&keyword, |_this, _e, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self._subs.push(sub);
        let mut state = RemotePickerState {
            request_id,
            stage_label,
            existing,
            jobs: None,
            loading: true,
            error: None,
            keyword,
            picked: Vec::new(),
            busy: false,
        };
        if let Err(e) = self.backend.spawn_list_jobs(stage, request_id) {
            state.loading = false;
            state.error = Some(e);
        }
        self.remote = Some(state);
        cx.notify();
    }

    pub(super) fn remote_toggle(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(remote) = self.remote.as_mut() else {
            return;
        };
        if remote.existing.iter().any(|n| n == name) {
            return;
        }
        if let Some(pos) = remote.picked.iter().position(|n| n == name) {
            remote.picked.remove(pos);
        } else {
            remote.picked.push(name.to_string());
        }
        cx.notify();
    }

    pub(super) fn remote_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(remote) = self.remote.as_ref() else {
            return;
        };
        if remote.picked.is_empty() || remote.busy {
            return;
        }
        let picked = remote.picked.clone();
        if let Some(remote) = self.remote.as_mut() {
            remote.busy = true;
        }
        let result = self.backend.add_services(&picked);
        match result {
            Ok(updated) => {
                // 刚添加的服务直接勾上，省一步操作。
                for name in &picked {
                    if !self.selected.iter().any(|n| n == name) {
                        self.selected.push(name.clone());
                    }
                }
                self.remote = None;
                self.apply_config(updated, window, cx);
            }
            Err(e) => {
                if let Some(remote) = self.remote.as_mut() {
                    remote.busy = false;
                    remote.error = Some(e);
                }
                cx.notify();
            }
        }
    }

    // ---- 设置页：流水线环境 ----

    fn add_stage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let existing: Vec<String> = self.config.stages.iter().map(|s| s.name.clone()).collect();
        let mut name = String::new();
        for i in 1..1000 {
            let candidate = format!("stage-{i}");
            if !existing.iter().any(|n| n == &candidate) {
                name = candidate;
                break;
            }
        }
        if name.is_empty() {
            name = format!("stage-{}", chrono::Local::now().timestamp_millis());
        }
        let stage = StageConfig::new(&name);
        match self.backend.save_stage(stage, None) {
            Ok(updated) => self.apply_config(updated, window, cx),
            Err(e) => self.set_error(e, cx),
        }
    }

    /// 按表单当前内容组装一份环境配置（数字非法或为 0 时交给存储层回落默认值）。
    pub(super) fn stage_draft(&self, form: &StageFormState, cx: &App) -> StageConfig {
        let parse_num = |value: String, default: u64| -> u64 {
            match value.trim().parse::<u64>() {
                Ok(v) if v > 0 => v,
                _ => default,
            }
        };
        StageConfig {
            name: form.name.read(cx).value().trim().to_string(),
            base_url: form.base_url.read(cx).value().to_string(),
            username: form.username.read(cx).value().to_string(),
            insecure_tls: form.insecure_tls,
            poll_interval_secs: parse_num(form.poll.read(cx).value().to_string(), 5),
            timeout_minutes: parse_num(form.timeout.read(cx).value().to_string(), 90),
            abort_on_failure: form.abort_on_failure,
            pass_on_stage: form.pass_on_stage.read(cx).value().to_string(),
        }
    }

    fn save_stage(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.stage_forms.get(index) else {
            return;
        };
        let draft = self.stage_draft(form, cx);
        if draft.name.is_empty() {
            self.set_error("环境名不能为空", cx);
            return;
        }
        let original_name = form.saved.name.clone();
        let token_input = form.token.read(cx).value().trim().to_string();
        let token_entity = form.token.clone();
        let display_name = draft.name.clone();
        if !token_input.is_empty() {
            if let Err(e) = self.backend.save_token(&display_name, &token_input) {
                self.set_error(e, cx);
                return;
            }
            // 先存 token，再存环境本身；输入框清空，避免重复提交同一个敏感值。
            token_entity.update(cx, |state, cx| state.set_value("", window, cx));
        }
        match self.backend.save_stage(draft, Some(original_name)) {
            Ok(updated) => {
                if let Some(form) = self.stage_forms.get_mut(index) {
                    if let Some(saved) = updated.stages.iter().find(|s| s.name == display_name) {
                        form.saved = saved.clone();
                    }
                    form.hint = Some("已保存".to_string());
                }
                self.apply_config(updated, window, cx);
            }
            Err(e) => self.set_error(e, cx),
        }
    }

    fn clear_stage_token(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.stage_forms.get(index) else {
            return;
        };
        // 旧版用表单里的草稿环境名清除凭据。
        let name = form.name.read(cx).value().trim().to_string();
        match self.backend.clear_token(&name) {
            Ok(()) => {
                self.reload_tokens(window, cx);
                if let Some(form) = self.stage_forms.get_mut(index) {
                    form.hint = Some("Token 已清除".to_string());
                }
                cx.notify();
            }
            Err(e) => self.set_error(e, cx),
        }
    }

    fn test_stage_connection(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(form) = self.stage_forms.get(index) else {
            return;
        };
        let mut stage = self.stage_draft(form, cx);
        stage.base_url = stage.base_url.trim().to_string();
        stage.username = stage.username.trim().to_string();
        let request_id = self.next_request_id;
        self.next_request_id += 1;
        if let Some(form) = self.stage_forms.get_mut(index) {
            form.probe = None;
            form.probe_id = Some(request_id);
        }
        self.backend.spawn_probe(stage, request_id);
        cx.notify();
    }

    fn move_stage(
        &mut self,
        index: usize,
        direction: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let len = self.config.stages.len();
        let target = index as isize + direction;
        if target < 0 || target as usize >= len {
            return;
        }
        let target = target as usize;
        let mut names: Vec<String> = self.config.stages.iter().map(|s| s.name.clone()).collect();
        names.swap(index, target);
        match self.backend.reorder_stages(&names) {
            Ok(updated) => self.apply_config(updated, window, cx),
            Err(e) => self.set_error(e, cx),
        }
    }

    fn request_delete_stage(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(form) = self.stage_forms.get(index) else {
            return;
        };
        let name = form.saved.name.clone();
        self.confirm = Some(ConfirmState {
            message: format!("确定删除环境「{name}」吗？该环境的配置会一并移除。"),
            confirm_label: "删除".to_string(),
            action: ConfirmAction::DeleteStage(name),
        });
        cx.notify();
    }

    // ---- 设置页：通知文案 ----

    pub(super) fn template_draft(&self, cx: &App) -> TemplateConfig {
        TemplateConfig {
            title: self.template.title.read(cx).value().to_string(),
            body: self.template.body.read(cx).value().to_string(),
            use_failure_template: self.template.use_failure,
            failure_title: self.template.failure_title.read(cx).value().to_string(),
            failure_body: self.template.failure_body.read(cx).value().to_string(),
            cancelled_title: self.template.cancelled_title.read(cx).value().to_string(),
            cancelled_body: self.template.cancelled_body.read(cx).value().to_string(),
        }
    }

    fn insert_template_variable(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = format!("{{{{{key}}}}}");
        let current = self.template.body.read(cx).value().to_string();
        let next = format!("{current}{placeholder}");
        self.template
            .body
            .update(cx, |state, cx| state.set_value(next, window, cx));
        self.template.hint = None;
        cx.notify();
    }

    fn save_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.template_draft(cx);
        match self.backend.save_template(draft) {
            Ok(updated) => {
                self.template.hint = Some("已保存".to_string());
                self.apply_config(updated, window, cx);
            }
            Err(e) => self.set_error(e, cx),
        }
    }

    // ---- 确认弹窗 ----

    pub(super) fn close_confirm(&mut self, cx: &mut Context<Self>) {
        self.confirm = None;
        cx.notify();
    }

    fn confirm_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(confirm) = self.confirm.take() else {
            return;
        };
        let result = match &confirm.action {
            ConfirmAction::DeleteService(name) => match self.backend.delete_service(name) {
                Ok(updated) => {
                    self.selected.retain(|n| n != name);
                    Ok(updated)
                }
                Err(e) => Err(e),
            },
            ConfirmAction::DeleteStage(name) => self.backend.delete_stage(name),
        };
        match result {
            Ok(updated) => self.apply_config(updated, window, cx),
            Err(e) => self.set_error(e, cx),
        }
    }

    pub(super) fn close_all_modals(&mut self, cx: &mut Context<Self>) {
        self.service_modal = None;
        self.remote = None;
        self.confirm = None;
        cx.notify();
    }
}

/// 在界面线程上弹一条系统通知；发送失败保持静默，不影响发布流程。
fn present_notification(cx: &mut App, content: &NotificationContent) {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let tag: SharedString = format!(
        "jenkins-task-{}-{n}",
        chrono::Local::now().timestamp_millis()
    )
    .into();
    cx.show_system_notification(SystemNotification {
        tag,
        title: content.title.clone().into(),
        body: content.body.clone().into(),
        actions: Vec::new(),
    });
}

pub(super) fn task_is_running(task: &Task) -> bool {
    matches!(
        task.status,
        StageStatus::Pending | StageStatus::Queued | StageStatus::Running
    )
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let readiness = self.readiness();
        let width = window.viewport_size().width;
        let page = self.page;

        let mut root = v_flex()
            .size_full()
            .relative()
            .bg(bg())
            .text_color(text())
            .font_family(UI_FONT)
            .text_size(px(15.))
            .overflow_hidden();

        root = root.child(self.render_topbar(&readiness, cx));

        if let Some(error) = self.error.clone() {
            root = root.child(self.render_alert(true, error, cx));
        }
        if let Some(notice) = self.notice.clone() {
            root = root.child(self.render_alert(false, notice, cx));
        }
        if !readiness.is_empty() && page == Page::Publish {
            root = root.child(self.render_readiness_banner(&readiness, cx));
        }

        match page {
            Page::Publish => root = root.child(self.render_publish(width, window, cx)),
            Page::Settings => root = root.child(self.render_settings(window, cx)),
        }

        if let Some(bar) = self.render_result_bar(cx) {
            root = root.child(bar);
        }
        if let Some(overlay) = self.render_modal(window, cx) {
            root = root.child(overlay);
        }

        root
    }
}
