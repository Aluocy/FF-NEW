use super::skill::tool::ToolParameter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolRiskLevel {
    Safe,
    Moderate,
    Restricted,
}

#[derive(Debug, Clone)]
pub struct PlatformToolDescriptor {
    pub handler_name: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub parameters: &'static [ToolParameterDescriptor],
    pub return_type: &'static str,
    pub return_description: &'static str,
    pub available_in_skill: bool,
    pub risk_level: ToolRiskLevel,
}

#[derive(Debug, Clone, Copy)]
pub struct ToolParameterDescriptor {
    pub name: &'static str,
    pub description: &'static str,
    pub param_type: &'static str,
    pub required: bool,
}

impl ToolParameterDescriptor {
    pub const fn new(
        name: &'static str,
        description: &'static str,
        param_type: &'static str,
        required: bool,
    ) -> Self {
        Self {
            name,
            description,
            param_type,
            required,
        }
    }

    pub fn to_tool_parameter(self) -> ToolParameter {
        ToolParameter {
            name: self.name.to_string(),
            description: self.description.to_string(),
            param_type: self.param_type.to_string(),
            required: self.required,
            default: None,
            enum_values: Vec::new(),
        }
    }
}

const EMPTY_PARAMS: &[ToolParameterDescriptor] = &[];

const DOCUMENT_EXTRACT_PARAMS: &[ToolParameterDescriptor] = &[ToolParameterDescriptor::new(
    "attachment_id",
    "要提取文本的附件 ID。",
    "string",
    true,
)];

pub const PLATFORM_TOOL_REGISTRY: &[PlatformToolDescriptor] = &[
    PlatformToolDescriptor {
        handler_name: "web_search",
        name: "联网搜索",
        description: "通过系统联网搜索获取网页结果。",
        parameters: EMPTY_PARAMS,
        return_type: "json",
        return_description: "搜索结果列表。",
        available_in_skill: false,
        risk_level: ToolRiskLevel::Safe,
    },
    PlatformToolDescriptor {
        handler_name: "document_extract",
        name: "文档文本提取",
        description: "从附件中提取可读文本内容。",
        parameters: DOCUMENT_EXTRACT_PARAMS,
        return_type: "string",
        return_description: "提取出的文本内容。",
        available_in_skill: true,
        risk_level: ToolRiskLevel::Safe,
    },
];

pub fn get_platform_tool(handler_name: &str) -> Option<&'static PlatformToolDescriptor> {
    PLATFORM_TOOL_REGISTRY
        .iter()
        .find(|tool| tool.handler_name == handler_name)
}

pub fn skill_available_platform_tools() -> impl Iterator<Item = &'static PlatformToolDescriptor> {
    PLATFORM_TOOL_REGISTRY
        .iter()
        .filter(|tool| tool.available_in_skill)
}
