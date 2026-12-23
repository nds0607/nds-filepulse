//! FilePulse 文件哨兵核心库。
//!
//! 模块边界：
//! - [`config`]：配置模型、校验与路径解析；
//! - [`matcher`]：文件类型过滤与「今日 / 最新」时间匹配规则；
//! - [`state`]：已处理文件指纹（去重、幂等、可在重启后恢复）；
//! - [`fsops`]：目录枚举与原子覆盖复制；
//! - [`engine`]：一次扫描的编排与日志生成；
//! - [`logging`]：按天 JSONL 工作日志、每日统计与文本导出；
//! - [`worker`]：后台定时调度线程（GUI 通过消息通道与其交互）。

pub mod config;
pub mod engine;
pub mod fsops;
pub mod logging;
pub mod matcher;
pub mod paths;
pub mod state;
pub mod worker;
