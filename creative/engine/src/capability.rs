use crate::model::{ModelMessage, ModelRole};

pub mod registry;
pub mod skill;
pub mod web_search;

// 为方便使用，重新导出 Skill 相关类型
pub use registry::{
    PlatformToolDescriptor, ToolParameterDescriptor, ToolRiskLevel, get_platform_tool,
    skill_available_platform_tools,
};
pub use skill::{SkillDraft, SkillToolDefinition, SkillToolType, ToolCall, ToolResult, ToolType};

#[derive(Debug, Clone)]
pub struct CapabilityOutput<Source> {
    pub messages: Vec<ModelMessage>,
    pub sources: Vec<Source>,
    pub source_chars: usize,
}

#[derive(Debug, Clone)]
pub struct CapabilityDescriptor {
    pub key: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub enabled: bool,
}

pub fn build_manifest_message(items: &[CapabilityDescriptor]) -> Option<ModelMessage> {
    let enabled_items = items.iter().filter(|item| item.enabled).collect::<Vec<_>>();

    if enabled_items.is_empty() {
        return None;
    }

    let mut content = String::from(
        "当前系统侧已为本轮启用以下能力。能力由系统执行或注入；你只能使用系统已提供的能力结果，不要声称调用了未提供结果的能力：",
    );

    for item in enabled_items {
        content.push_str("\n- ");
        content.push_str(item.name);
        content.push_str("（");
        content.push_str(item.key);
        content.push_str("）：");
        content.push_str(item.description);
    }

    Some(ModelMessage::text(ModelRole::System, content))
}
