//! Skill Capability 模块
//!
//! Skill 是一种特殊的 Capability，允许用户定义固定的任务流程、格式和风格。
//!
//! ## 模块结构
//!
//! - `draft.rs` - SkillDraft 定义和生成逻辑
//! - `tool.rs` - Skill 专用工具定义（Tool 是 Skill 的子能力，不是独立的 Capability）

// SkillDraft 相关定义
pub mod draft;
pub use draft::*;

// Skill 工具相关定义
pub mod tool;
pub use tool::*;
