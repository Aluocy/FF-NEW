use crate::capability::get_platform_tool;
use crate::model::{ModelMessage, ModelRole};
use anchor::json::{Value, value as json};
use anchor::{Deserialize, Serialize};

const TOOL_RESULT_CONTEXT_MAX_CHARS: usize = 32_000;

/// Skill 工具类型
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SkillToolType {
    /// 系统内部函数工具。
    ///
    /// 运行时只把 `read-skill-file`、`list-skill-files`、`run-skill-script`
    /// 等固定工具暴露给模型。
    #[serde(rename = "function", alias = "Function")]
    Function,
}

impl Default for SkillToolType {
    fn default() -> Self {
        Self::Function
    }
}

/// Skill 运行工具类型别名。
pub type ToolType = SkillToolType;

fn default_param_type() -> String {
    "string".to_string()
}

fn default_return_type() -> String {
    "string".to_string()
}

fn default_enabled() -> bool {
    true
}

/// 工具参数定义
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolParameter {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_param_type")]
    pub param_type: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub enum_values: Vec<String>,
}

/// 工具规格定义
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolSpec {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub parameters: Vec<ToolParameter>,
    #[serde(default = "default_return_type")]
    pub return_type: String,
    #[serde(default)]
    pub return_description: String,
}

/// 工具调用请求
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub tool_name: String,
    pub arguments: Value,
}

/// 工具执行结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    pub tool_name: String,
    pub success: bool,
    pub content: String,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub metadata: Value,
}

/// Skill 工具定义
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillToolDefinition {
    #[serde(default)]
    pub tool_key: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tool_type: SkillToolType,
    #[serde(default)]
    pub spec: ToolSpec,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub handler_name: String,
    /// 工具执行配置。主流 Skill 本体不使用该字段；仅运行时固定工具可按需携带配置。
    #[serde(default)]
    pub config: Value,
    #[serde(default)]
    pub timeout_ms: u64,
    #[serde(default)]
    pub retries: u32,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

/// 将 Skill 工具转换为 OpenAI function 格式
pub fn tool_to_openai_function(tool: &SkillToolDefinition) -> Value {
    let mut properties = serde_json::Map::new();
    let mut required = Vec::new();

    for param in &tool.spec.parameters {
        let mut prop = serde_json::Map::new();
        match param.param_type.as_str() {
            "string" => prop.insert("type".to_string(), Value::String("string".to_string())),
            "number" => prop.insert("type".to_string(), Value::String("number".to_string())),
            "integer" => prop.insert("type".to_string(), Value::String("integer".to_string())),
            "boolean" => prop.insert("type".to_string(), Value::String("boolean".to_string())),
            "array" => prop.insert("type".to_string(), Value::String("array".to_string())),
            "object" => prop.insert("type".to_string(), Value::String("object".to_string())),
            _ => prop.insert("type".to_string(), Value::String("string".to_string())),
        };

        if !param.description.is_empty() {
            prop.insert(
                "description".to_string(),
                Value::String(param.description.clone()),
            );
        }

        if !param.enum_values.is_empty() {
            prop.insert(
                "enum".to_string(),
                Value::Array(
                    param
                        .enum_values
                        .iter()
                        .map(|v| Value::String(v.clone()))
                        .collect(),
                ),
            );
        }

        properties.insert(param.name.clone(), Value::Object(prop));

        if param.required {
            required.push(param.name.clone());
        }
    }

    json!({
        "name": tool.tool_key,
        "description": tool.description,
        "parameters": {
            "type": "object",
            "properties": properties,
            "required": required
        }
    })
}

/// 构建工具调用消息
pub fn build_tool_call_messages(
    system_prompt: &str,
    tool_calls: Vec<ToolCall>,
) -> Vec<ModelMessage> {
    let tool_descriptions = tool_calls
        .iter()
        .map(|call| {
            format!(
                "工具调用: {}\n参数: {}",
                call.tool_name,
                serde_json::to_string_pretty(&call.arguments).unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");

    vec![
        ModelMessage::text(
            ModelRole::System,
            format!(
                "你是一个智能助手，可以使用以下工具来完成任务。\n\
请根据用户需求，选择合适的工具并调用。\n\
调用工具时，请确保参数正确且完整。\n\n\
{}",
                system_prompt
            ),
        ),
        ModelMessage::text(
            ModelRole::User,
            format!("请执行以下工具调用：\n\n{}", tool_descriptions),
        ),
    ]
}

/// 构建工具结果消息
pub fn build_tool_result_message(results: Vec<ToolResult>) -> ModelMessage {
    fn truncate_for_context(content: &str) -> String {
        let mut truncated = content
            .chars()
            .take(TOOL_RESULT_CONTEXT_MAX_CHARS)
            .collect::<String>();
        if content.chars().count() > TOOL_RESULT_CONTEXT_MAX_CHARS {
            truncated.push_str("\n...[tool result truncated]");
        }
        truncated
    }

    let content = results
        .iter()
        .map(|result| {
            let result_content = truncate_for_context(&result.content);
            if result.success {
                format!("工具 {} 执行成功：\n{}\n", result.tool_name, result_content)
            } else {
                format!(
                    "工具 {} 执行失败：{}\n{}",
                    result.tool_name,
                    result.error.as_deref().unwrap_or("未知错误"),
                    if result_content.trim().is_empty() {
                        String::new()
                    } else {
                        format!("失败详情：{}", result_content)
                    }
                )
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n");

    ModelMessage::text(ModelRole::User, content)
}

fn extract_json_payload(content: &str) -> Option<&str> {
    let trimmed = content.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        return Some(trimmed);
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end <= start {
        return None;
    }
    Some(trimmed[start..=end].trim())
}

/// 从模型文本中解析 Skill 工具调用。
///
/// 期望模型返回：
/// `{ "tool_calls": [{ "tool_name": "...", "arguments": {...} }] }`
pub fn parse_tool_calls_from_response(response_text: &str) -> Vec<ToolCall> {
    let tagged_calls = parse_tagged_tool_calls(response_text);
    if !tagged_calls.is_empty() {
        return tagged_calls;
    }

    let Some(payload) = extract_json_payload(response_text) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(payload) else {
        return Vec::new();
    };
    parse_tool_calls_from_value(&value)
}

fn parse_tagged_tool_calls(response_text: &str) -> Vec<ToolCall> {
    let mut calls = Vec::new();
    let mut rest = response_text;
    while let Some(start) = rest.find("<tool_call>") {
        let after_start = &rest[start + "<tool_call>".len()..];
        let Some(end) = after_start.find("</tool_call>") else {
            break;
        };
        let payload = after_start[..end].trim();
        if let Ok(value) = serde_json::from_str::<Value>(payload) {
            calls.extend(parse_tool_calls_from_value(&value));
        }
        rest = &after_start[end + "</tool_call>".len()..];
    }
    calls
}

fn parse_single_tool_call(value: &Value) -> Option<ToolCall> {
    let tool_name = value
        .get("tool_name")
        .or_else(|| value.get("name"))?
        .as_str()?
        .trim();
    if tool_name.is_empty() {
        return None;
    }
    Some(ToolCall {
        tool_name: tool_name.to_string(),
        arguments: value.get("arguments").cloned().unwrap_or_else(|| json!({})),
    })
}

fn parse_tool_calls_from_value(value: &Value) -> Vec<ToolCall> {
    value
        .get("tool_calls")
        .and_then(Value::as_array)
        .map(|calls| calls.iter().filter_map(parse_single_tool_call).collect())
        .or_else(|| parse_single_tool_call(value).map(|call| vec![call]))
        .unwrap_or_default()
}

/// 格式化工具列表用于上下文注入
pub fn format_tools_for_context(tools: &[SkillToolDefinition]) -> String {
    if tools.is_empty() {
        return String::new();
    }

    let mut content = String::from("## 可用工具\n\n");
    for tool in tools {
        let platform_label = get_platform_tool(&tool.handler_name)
            .map(|platform_tool| format!("，平台能力：{}", platform_tool.name))
            .unwrap_or_default();
        content.push_str(&format!(
            "- **{}** ({})：{}；handler：{}{}\n",
            tool.name, tool.tool_key, tool.description, tool.handler_name, platform_label
        ));
        if !tool.spec.parameters.is_empty() {
            content.push_str("  参数：\n");
            for parameter in &tool.spec.parameters {
                let required = if parameter.required {
                    "必填"
                } else {
                    "可选"
                };
                let enum_values = if parameter.enum_values.is_empty() {
                    String::new()
                } else {
                    format!("；可选值：{}", parameter.enum_values.join(", "))
                };
                content.push_str(&format!(
                    "  - `{}` ({}, {})：{}{}\n",
                    parameter.name,
                    parameter.param_type,
                    required,
                    parameter.description,
                    enum_values
                ));
            }
        }
    }
    content
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tool_calls_object() {
        let calls = parse_tool_calls_from_response(
            r#"{"tool_calls":[{"tool_name":"run-skill-script","arguments":{"script_path":"scripts/fetch_orders.py","args":[]}}]}"#,
        );
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].tool_name, "run-skill-script");
        assert_eq!(
            calls[0]
                .arguments
                .get("script_path")
                .and_then(Value::as_str),
            Some("scripts/fetch_orders.py")
        );
    }

    #[test]
    fn parses_tagged_single_tool_call() {
        let calls = parse_tool_calls_from_response(
            r#"准备执行。
<tool_call>{"name":"run-skill-script","arguments":{"script_path":"scripts/fetch_orders.py","args":[],"timeout_ms":15000}}</tool_call>"#,
        );
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].tool_name, "run-skill-script");
        assert_eq!(
            calls[0].arguments.get("timeout_ms").and_then(Value::as_i64),
            Some(15000)
        );
    }
}
