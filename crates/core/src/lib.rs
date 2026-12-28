//! 多 Jenkins 发布管道工具的核心逻辑。
//!
//! 这一层不依赖任何 GUI 框架：配置读写、系统凭据、Jenkins REST 客户端、
//! 发布队列与通知模板都可以单独测试，也供上层 GPUI 应用直接调用。

pub mod config;
pub mod jenkins;
pub mod notify;
pub mod queue;
pub mod secret;
