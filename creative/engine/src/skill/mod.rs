//! Skill 引擎一级模块。
//!
//! 这里承载主流 Skill 文件夹协议、校验、运行和创建流程的通用逻辑。
//! cloud 只负责数据库、用户目录、密钥和脚本执行等平台适配。

pub use crate::capability::skill::{
    SkillDraft, SkillToolDefinition, SkillToolType, ToolCall, ToolParameter, ToolResult, ToolSpec,
    ToolType, build_context_prompt, build_refine_messages, build_runtime_prompt,
    build_tool_builder_messages, build_tool_result_message, descriptor, draft_from_value,
    extract_json_payload, format_tools_for_context, parse_tool_calls_from_response, sanitize_key,
};

pub mod creator;
pub mod protocol;
pub use protocol::*;
