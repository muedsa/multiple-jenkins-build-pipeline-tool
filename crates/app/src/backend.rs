//! 应用层后端桥接。
//!
//! 核心 crate 不依赖任何 GUI 框架；这里把它包装成界面方便调用的同步 / 异步操作，
//! 并通过 [`AppEvent`] 通道把队列事件、系统通知与网络请求结果送回界面线程。

use std::path::Path;
use std::sync::Arc;

use async_channel::{Receiver, Sender};
use jenkins_pipeline_core::config::{AppConfig, ConfigStore, Service, StageConfig, TemplateConfig};
use jenkins_pipeline_core::jenkins::{JenkinsClient, RemoteJob};
use jenkins_pipeline_core::notify::{self, NotificationContent, PreviewContent, TemplateVariable};
use jenkins_pipeline_core::queue::{self, QueueEvent, QueueRegistry, QueueSnapshot, Sink};
use jenkins_pipeline_core::secret;

/// 与旧版 Tauri 命令返回值一一对应的环境凭据状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageToken {
    pub name: String,
    pub has_token: bool,
}

/// 「测试连接」的结果。
#[derive(Debug, Clone)]
pub struct ProbeResult {
    pub ok: bool,
    pub message: String,
    /// Jenkins 版本，便于确认是否为 2.528.x（消息里已带版本，字段保留供后续界面使用）。
    #[allow(dead_code)]
    pub version: Option<String>,
    #[allow(dead_code)]
    pub mode: Option<String>,
}

/// 发回界面线程的消息。
#[derive(Debug, Clone)]
pub enum AppEvent {
    /// 队列状态变化（带最新完整快照与增量日志）。
    Queue(QueueEvent),
    /// 需要在界面线程上弹一条系统通知。
    Notify(NotificationContent),
    Probe {
        request_id: u64,
        result: ProbeResult,
    },
    RemoteJobs {
        request_id: u64,
        result: Result<Vec<RemoteJob>, String>,
    },
    /// 单实例/托盘要求把主窗口唤回前台。
    ShowMainWindow,
    /// 托盘菜单「退出程序」。
    Quit,
}

/// 队列事件出口：把核心层的事件与通知转发到界面消息通道。
struct UiSink {
    tx: Sender<AppEvent>,
}

impl Sink for UiSink {
    fn emit_queue(&self, payload: &QueueEvent) {
        let _ = self.tx.try_send(AppEvent::Queue(payload.clone()));
    }

    fn notify(&self, content: &NotificationContent) {
        let _ = self.tx.try_send(AppEvent::Notify(content.clone()));
    }
}

pub struct Backend {
    config: ConfigStore,
    queue: Arc<QueueRegistry>,
    runtime: tokio::runtime::Runtime,
    tx: Sender<AppEvent>,
}

impl Backend {
    /// 从 `dir/config.json` 读取配置；文件缺失或损坏时退回默认配置。
    pub fn new(dir: &Path, tx: Sender<AppEvent>) -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("jenkins-worker")
            .enable_all()
            .build()
            .map_err(|e| format!("创建异步运行时失败：{e}"))?;
        Ok(Self {
            config: ConfigStore::load(dir),
            queue: Arc::new(QueueRegistry::default()),
            runtime,
            tx,
        })
    }

    // ---- 配置 ----

    pub fn get_config(&self) -> Result<AppConfig, String> {
        self.config.get()
    }

    /// 新增或更新一个流水线环境。`original_name` 非空时表示改名，token 会一起迁移。
    pub fn save_stage(
        &self,
        mut stage: StageConfig,
        original_name: Option<String>,
    ) -> Result<AppConfig, String> {
        let new_name = stage.name.trim().to_string();
        if new_name.is_empty() {
            return Err("环境名不能为空".to_string());
        }
        let old_name = original_name.unwrap_or_else(|| new_name.clone());
        // 改名时先搬迁凭据：存在旧名字下的 token 挪到新名字。
        if old_name != new_name && secret::has_token(&old_name) {
            secret::rename_token(&old_name, &new_name)?;
        }
        stage.name = new_name;
        self.config.update(|config| {
            match config.stages.iter_mut().find(|s| s.name == old_name) {
                Some(existing) => *existing = stage,
                // 找不到就当作新增（例如界面直接提交了一条新环境）。
                None => config.stages.push(stage),
            }
        })
    }

    pub fn delete_stage(&self, name: &str) -> Result<AppConfig, String> {
        self.config.update(|config| {
            config.stages.retain(|s| s.name != name);
        })
    }

    pub fn reorder_stages(&self, names: &[String]) -> Result<AppConfig, String> {
        self.config.update(|config| {
            let mut ordered = Vec::with_capacity(config.stages.len());
            // 先按给定的名字顺序排，再补上没提到的（避免误删）。
            for name in names {
                if let Some(pos) = config.stages.iter().position(|s| &s.name == name) {
                    ordered.push(config.stages.remove(pos));
                }
            }
            ordered.append(&mut config.stages);
            config.stages = ordered;
        })
    }

    // ---- 凭据 ----

    pub fn save_token(&self, stage: &str, token: &str) -> Result<(), String> {
        secret::save_token(stage, token)
    }

    pub fn clear_token(&self, stage: &str) -> Result<(), String> {
        secret::clear_token(stage)
    }

    /// 查询每个环境是否都已经存好 token。
    pub fn token_status(&self) -> Result<Vec<StageToken>, String> {
        let config = self.config.get()?;
        Ok(config
            .stages
            .iter()
            .map(|s| StageToken {
                name: s.name.clone(),
                has_token: secret::has_token(&s.name),
            })
            .collect())
    }

    // ---- 服务清单 ----

    fn sort_services(services: &mut [Service]) {
        services.sort_by(|a, b| {
            b.favorite
                .cmp(&a.favorite)
                .then_with(|| a.name.cmp(&b.name))
        });
    }

    /// 新增或更新一个服务。`original_name` 非空时表示重命名。
    pub fn save_service(
        &self,
        service: Service,
        original_name: Option<String>,
    ) -> Result<AppConfig, String> {
        let name = service.name.trim().to_string();
        if name.is_empty() {
            return Err("服务名不能为空".to_string());
        }
        self.config.update(|config| {
            let old = original_name.as_deref().unwrap_or(&name);
            // 重命名或改名后如果和已有服务撞名，直接覆盖那一条，避免出现重复。
            config.services.retain(|s| s.name != name && s.name != old);
            config.services.push(Service {
                name: name.clone(),
                favorite: service.favorite,
                params: service.params.clone(),
            });
            Self::sort_services(&mut config.services);
            config.last_selection = config
                .last_selection
                .iter()
                .map(|s| if s == old { name.clone() } else { s.clone() })
                .collect();
        })
    }

    pub fn delete_service(&self, name: &str) -> Result<AppConfig, String> {
        self.config.update(|config| {
            config.services.retain(|s| s.name != name);
            config.last_selection.retain(|s| s != name);
        })
    }

    /// 切换「常用」标记。
    pub fn toggle_favorite(&self, name: &str) -> Result<AppConfig, String> {
        self.config.update(|config| {
            if let Some(service) = config.services.iter_mut().find(|s| s.name == name) {
                service.favorite = !service.favorite;
            }
            Self::sort_services(&mut config.services);
        })
    }

    /// 批量新增服务（已完成存在的自动跳过）。
    pub fn add_services(&self, names: &[String]) -> Result<AppConfig, String> {
        let cleaned: Vec<String> = names
            .iter()
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .collect();
        if cleaned.is_empty() {
            return Err("没有可添加的服务名".to_string());
        }
        self.config.update(|config| {
            for name in cleaned {
                if config.services.iter().any(|s| s.name == name) {
                    continue;
                }
                config.services.push(Service {
                    name,
                    favorite: false,
                    params: Vec::new(),
                });
            }
            Self::sort_services(&mut config.services);
        })
    }

    // ---- 通知模板 ----

    pub fn save_template(&self, template: TemplateConfig) -> Result<AppConfig, String> {
        self.config.update(|config| config.template = template)
    }

    pub fn preview_template(template: &TemplateConfig) -> PreviewContent {
        notify::preview_template(template)
    }

    pub fn template_variables() -> Vec<TemplateVariable> {
        notify::template_variables()
    }

    // ---- 诊断 / 远程 Job ----

    /// 异步测试某个 Jenkins 环境是否可用，结果通过 [`AppEvent::Probe`] 送回。
    pub fn spawn_probe(&self, stage: StageConfig, request_id: u64) {
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = match JenkinsClient::new(&stage) {
                Ok(client) => match client.probe().await {
                    Ok(info) => ProbeResult {
                        ok: true,
                        message: format!(
                            "连接成功{}",
                            info.version
                                .as_deref()
                                .map(|v| format!("，Jenkins 版本 {v}"))
                                .unwrap_or_default()
                        ),
                        version: info.version,
                        mode: info.mode,
                    },
                    Err(err) => ProbeResult {
                        ok: false,
                        message: err.user_message(&stage.name),
                        version: None,
                        mode: None,
                    },
                },
                Err(err) => ProbeResult {
                    ok: false,
                    message: err,
                    version: None,
                    mode: None,
                },
            };
            let _ = tx.send(AppEvent::Probe { request_id, result }).await;
        });
    }

    /// 异步拉取某个环境上所有可构建的 Job；不指定时用流水线的第一个环境。
    pub fn spawn_list_jobs(&self, stage: Option<String>, request_id: u64) -> Result<(), String> {
        let config = self.config.get()?;
        let target = match stage.as_deref() {
            Some(name) => config
                .stage(name)
                .cloned()
                .ok_or_else(|| format!("找不到环境「{name}」"))?,
            None => config
                .stages
                .first()
                .cloned()
                .ok_or_else(|| "还没有配置任何流水线环境，请先到「设置」里添加".to_string())?,
        };
        if !target.is_ready() {
            return Err(format!(
                "[{}] 还没有配置好地址和用户名，请先到「设置」里填好",
                target.name
            ));
        }
        let client = JenkinsClient::new(&target)?;
        let label = target.name.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = client.list_jobs().await.map_err(|e| e.user_message(&label));
            let _ = tx.send(AppEvent::RemoteJobs { request_id, result }).await;
        });
        Ok(())
    }

    // ---- 发布队列 ----

    /// 把选中的服务加入发布队列；队列内全部并行执行，可逐个取消。
    pub fn enqueue_tasks(&self, services: Vec<String>) -> Result<Vec<String>, String> {
        let config = self.config.get()?;
        // 记住本次勾选，下次打开还在。
        let _ = self.config.update(|c| c.last_selection = services.clone());
        let sink: Arc<dyn Sink> = Arc::new(UiSink {
            tx: self.tx.clone(),
        });
        let _enter = self.runtime.enter();
        queue::enqueue_with(sink, self.queue.clone(), config, services)
    }

    /// 取消单个任务，其他任务不受影响。
    pub fn cancel_task(&self, task_id: &str) -> bool {
        self.queue.cancel(task_id)
    }

    pub fn queue_status(&self) -> QueueSnapshot {
        self.queue.snapshot()
    }

    /// 清空已经结束的任务，返回清掉的数量。
    pub fn clear_finished_tasks(&self) -> usize {
        self.queue.clear_finished()
    }

    /// 手动重发某次任务的通知。发送失败只会记日志，不影响发布流程。
    pub fn resend_notification(&self, task_id: &str) -> Result<(), String> {
        let task =
            queue::task(&self.queue, task_id).ok_or_else(|| format!("找不到任务 {task_id}"))?;
        let content = task
            .notification
            .ok_or_else(|| "这个任务还没有结束，暂时不能重发通知".to_string())?;
        self.tx
            .try_send(AppEvent::Notify(content))
            .map_err(|_| "通知通道已关闭".to_string())
    }
}

/// 供界面订阅事件用的辅助函数。
pub fn channel() -> (Sender<AppEvent>, Receiver<AppEvent>) {
    async_channel::unbounded()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jenkins_pipeline_core::config::BuildParam;
    use std::path::PathBuf;

    /// 每个用例一个独立的临时配置目录，互不干扰，也不碰真实用户配置。
    fn test_backend(name: &str) -> (Backend, PathBuf, Receiver<AppEvent>) {
        let dir =
            std::env::temp_dir().join(format!("jbt-backend-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let (tx, rx) = channel();
        let backend = Backend::new(&dir, tx).expect("创建后端");
        (backend, dir, rx)
    }

    #[test]
    fn service_crud_sorts_and_persists() {
        let (backend, dir, _rx) = test_backend("services");
        let updated = backend
            .add_services(&[" zeta ".into(), "alpha".into(), "zeta".into(), "  ".into()])
            .expect("批量添加服务");
        assert_eq!(
            updated
                .services
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            vec!["alpha", "zeta"]
        );

        let updated = backend
            .save_service(
                Service {
                    name: "zeta".into(),
                    favorite: true,
                    params: vec![BuildParam {
                        key: "BRANCH".into(),
                        value: "main".into(),
                    }],
                },
                Some("zeta".into()),
            )
            .expect("保存服务");
        assert_eq!(updated.services[0].name, "zeta", "常用服务排在前面");
        assert!(updated.services[0].favorite);
        assert_eq!(updated.services[0].params[0].key, "BRANCH");

        let updated = backend.toggle_favorite("alpha").expect("切换常用");
        assert_eq!(
            updated
                .services
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            vec!["alpha", "zeta"],
            "都标为常用后按名称排序"
        );

        let updated = backend
            .add_services(&["alpha".into()])
            .expect("重复添加自动跳过");
        assert_eq!(updated.services.len(), 2);

        let updated = backend.delete_service("alpha").expect("删除服务");
        assert_eq!(
            updated
                .services
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            vec!["zeta"]
        );

        // 落盘后重新读取，确认删除与参数都持久化了。
        let reread = ConfigStore::load(&dir).get().expect("重新读取配置");
        assert_eq!(reread.services.len(), 1);
        assert_eq!(reread.services[0].name, "zeta");
        assert_eq!(reread.services[0].params[0].value, "main");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn service_rename_updates_selection() {
        let (backend, dir, _rx) = test_backend("service-rename");
        backend
            .add_services(&["old-name".into()])
            .expect("添加服务");
        backend
            .config
            .update(|c| c.last_selection = vec!["old-name".into()])
            .expect("写入勾选记录");

        let updated = backend
            .save_service(
                Service {
                    name: "new-name".into(),
                    favorite: false,
                    params: Vec::new(),
                },
                Some("old-name".into()),
            )
            .expect("重命名服务");
        assert_eq!(
            updated
                .services
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            vec!["new-name"]
        );
        assert_eq!(updated.last_selection, vec!["new-name"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stage_reorder_rename_and_delete_round_trip() {
        let (backend, dir, _rx) = test_backend("stages");
        // 用临时环境名，避免读写真实凭据（默认的 dev/test 不动）。
        let mut stage = StageConfig::new("zz-test-s1");
        stage.base_url = "http://jenkins.test:8080".into();
        stage.username = "tester".into();
        let updated = backend.save_stage(stage, None).expect("新增环境");
        assert!(updated.stages.iter().any(|s| s.name == "zz-test-s1"));

        let updated = backend
            .save_stage(StageConfig::new("zz-test-s2"), Some("zz-test-s1".into()))
            .expect("改名环境");
        assert!(updated.stages.iter().any(|s| s.name == "zz-test-s2"));
        assert!(!updated.stages.iter().any(|s| s.name == "zz-test-s1"));

        let names: Vec<String> = updated
            .stages
            .iter()
            .rev()
            .map(|s| s.name.clone())
            .collect();
        let updated = backend.reorder_stages(&names).expect("重排环境");
        assert_eq!(updated.stage_names(), names);

        let updated = backend.delete_stage("zz-test-s2").expect("删除环境");
        assert!(!updated.stages.iter().any(|s| s.name == "zz-test-s2"));

        let reread = ConfigStore::load(&dir).get().expect("重新读取配置");
        assert_eq!(reread.stage_names(), updated.stage_names());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enqueue_is_rejected_when_stage_is_incomplete() {
        let (backend, dir, _rx) = test_backend("enqueue");
        backend.add_services(&["svc-a".into()]).expect("添加服务");
        let err = backend
            .enqueue_tasks(vec!["svc-a".into()])
            .expect_err("缺少环境配置时应整批拒绝");
        assert!(err.contains("补全"), "错误信息应提示去设置里补全：{err}");
        assert!(
            backend.queue_status().tasks.is_empty(),
            "被拒绝时不应留下半截任务"
        );

        let err = backend.enqueue_tasks(Vec::new()).expect_err("空选择应拒绝");
        assert!(err.contains("请至少选择一个服务"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn template_preview_and_variable_labels() {
        let vars = Backend::template_variables();
        assert_eq!(vars.len(), 11, "设置页列出的变量标签数量与旧版一致");
        assert_eq!(vars[0].key, "serviceCount");

        let preview = Backend::preview_template(&TemplateConfig::default());
        assert!(preview.success_title.contains("pay-service"));
        assert!(preview.failure_title.contains("pay-service"));
        assert!(preview.success_body.contains("dev → sit → prod"));
    }
}
