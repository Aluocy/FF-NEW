use super::*;
use crate::capability::web_search::{self, WebSearchContext, WebSearchOutput, WebSearchResultItem};
use crate::capability::{self, skill};
use crate::capability::{SkillToolDefinition, ToolCall, ToolResult};
use crate::markdown::normalize_markdown;
use crate::model::ModelContentPart;

// 注意：这里的 Tool 是 Skill 专用工具，不是智能体直接使用的 Capability

use crate::model::{
    ModelChunkSink, ModelCompletionInput, ModelCompletionResult, ModelMessage, ModelRole,
    ModelUsage,
};
use crate::skill::creator::*;
use crate::skill::looks_like_env_name;
use crate::user::UserContext;
use std::time::{Duration, Instant};

const SKILL_MAX_STEPS: usize = 5;
const SKILL_MAX_CALLS_PER_STEP: usize = 2;
const KNOWLEDGE_RECALL_LIMIT: usize = 5;
const KNOWLEDGE_CONTEXT_MAX_CHARS: usize = 6000;
const KNOWLEDGE_ITEM_MAX_CHARS: usize = 1200;
const KNOWLEDGE_SNIPPET_MAX_CHARS: usize = 260;

#[derive(Debug, Clone)]
pub struct LongTermMemoryRecall {
    pub recall_key: String,
    pub memory_kind: String,
    pub source: String,
    pub content: String,
    pub score: usize,
}

#[derive(Debug, Clone)]
pub struct AttachmentDeliveryItem {
    pub attachment_id: Id,
    pub name: String,
    pub mime_type: String,
    pub media_kind: String,
    pub size_bytes: i64,
}

#[derive(Debug, Clone)]
pub struct KnowledgeRecallItem {
    pub knowledge_base_id: i64,
    pub document_id: i64,
    pub document_name: String,
    pub chunk_id: i64,
    pub chunk_index: i32,
    pub content: String,
    pub score: f64,
}

#[derive(Debug, Clone)]
pub struct KnowledgeSourceItem {
    pub knowledge_base_id: i64,
    pub document_id: i64,
    pub document_name: String,
    pub chunk_id: i64,
    pub chunk_index: i32,
    pub snippet: String,
    pub score: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct MemoryWindowConfig {
    pub short_term_max_messages: usize,
    pub summary_buffer_max_messages: usize,
}

#[derive(Debug, Clone)]
pub struct ChatTurnInput {
    pub user: UserContext,
    pub session_id: Id,
    pub system_prompt: Option<String>,
    pub user_message: String,
    pub attachment_ids: Vec<Id>,
    pub knowledge_base_ids: Vec<i64>,
    pub enable_thinking: Option<bool>,
    pub enable_web_search: Option<bool>,
    pub skill_key: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ChatTurnResult {
    pub session_id: Id,
    pub reply: String,
    pub provider: String,
    pub model: String,
    pub usage: ModelUsage,
    pub timings: ChatTurnTimings,
    pub context_profile: ChatTurnContextProfile,
    pub attachments: Vec<AttachmentDeliveryItem>,
    pub web_sources: Vec<WebSearchResultItem>,
    pub knowledge_sources: Vec<KnowledgeSourceItem>,
}

#[derive(Debug, Clone, Default)]
pub struct ChatTurnTimings {
    pub context_prepare_ms: u64,
    pub model_first_chunk_ms: Option<u64>,
    pub model_total_ms: u64,
    pub summary_compress_ms: u64,
    pub postprocess_ms: u64,
    pub total_ms: u64,
}

#[derive(Debug, Clone, Default)]
pub struct ChatTurnContextProfile {
    pub system_prompt_chars: usize,
    pub markdown_guidance_chars: usize,
    pub rolling_summary_chars: usize,
    pub summary_buffer_messages: usize,
    pub summary_buffer_chars: usize,
    pub short_term_messages: usize,
    pub short_term_chars: usize,
    pub long_term_memory_items: usize,
    pub long_term_memory_chars: usize,
    pub web_search_items: usize,
    pub web_search_chars: usize,
    pub knowledge_items: usize,
    pub knowledge_chars: usize,
    pub attachment_parts: usize,
    pub attachment_chars: usize,
    pub current_user_message_chars: usize,
    pub total_messages: usize,
    pub total_chars: usize,
}

#[engine]
pub trait Supply {
    async fn memory_window_config(&self) -> Result<MemoryWindowConfig>;
    async fn load_short_term_messages(&self, session_id: Id) -> Result<Vec<ModelMessage>>;
    async fn store_short_term_messages(
        &self,
        session_id: Id,
        messages: Vec<ModelMessage>,
    ) -> Result<()>;
    async fn load_rolling_summary(
        &self,
        context: &Context,
        session_id: Id,
    ) -> Result<Option<String>>;
    async fn store_rolling_summary(
        &self,
        context: &Context,
        session_id: Id,
        summary: String,
    ) -> Result<()>;
    async fn load_summary_buffer_messages(
        &self,
        context: &Context,
        session_id: Id,
    ) -> Result<Vec<ModelMessage>>;
    async fn load_attachment_context_items(
        &self,
        context: &Context,
        session_id: Id,
        attachment_ids: Vec<Id>,
    ) -> Result<Vec<ModelContentPart>>;
    async fn load_skill_prompt(
        &self,
        context: &Context,
        user: UserContext,
        skill_key: Option<String>,
    ) -> Result<Option<String>>;
    async fn load_skill_tools(
        &self,
        context: &Context,
        user: UserContext,
        skill_key: Option<String>,
    ) -> Result<Vec<SkillToolDefinition>>;
    async fn execute_skill_tool(
        &self,
        context: &Context,
        session_id: Id,
        user: UserContext,
        skill_key: String,
        tool_call: ToolCall,
    ) -> Result<ToolResult>;
    async fn search_attachment_delivery_items(
        &self,
        context: &Context,
        session_id: Id,
        query: String,
        limit: usize,
    ) -> Result<Vec<AttachmentDeliveryItem>>;
    async fn search_web(
        &self,
        context: &Context,
        query: String,
        limit: usize,
    ) -> Result<Vec<WebSearchResultItem>>;
    async fn search_knowledge(
        &self,
        context: &Context,
        user: UserContext,
        knowledge_base_ids: Vec<i64>,
        query: String,
        limit: usize,
    ) -> Result<Vec<KnowledgeRecallItem>>;
    async fn store_summary_buffer_messages(
        &self,
        context: &Context,
        session_id: Id,
        messages: Vec<ModelMessage>,
    ) -> Result<()>;
    async fn compress_summary(
        &self,
        session_id: Id,
        existing_summary: Option<String>,
        buffer_messages: Vec<ModelMessage>,
    ) -> Result<String>;
    async fn search_long_term_memories(
        &self,
        context: &Context,
        session_id: Id,
        query: String,
        limit: usize,
    ) -> Result<Vec<LongTermMemoryRecall>>;
    async fn record_long_term_recalls(
        &self,
        context: &Context,
        session_id: Id,
        query: String,
        recalls: Vec<LongTermMemoryRecall>,
    ) -> Result<()>;
    async fn schedule_long_term_message_persist(
        &self,
        context: &Context,
        session_id: Id,
        messages: Vec<ModelMessage>,
    ) -> Result<()>;

    async fn chat_completion(&self, input: ModelCompletionInput) -> Result<ModelCompletionResult>;

    async fn chat_completion_stream(
        &self,
        input: ModelCompletionInput,
        sink: &mut dyn ModelChunkSink,
    ) -> Result<ModelCompletionResult>;
}

fn build_rolling_summary_message(summary: Option<&str>) -> Option<ModelMessage> {
    let summary = summary?.trim();
    if summary.is_empty() {
        return None;
    }

    Some(ModelMessage::text(
        ModelRole::System,
        format!(
            "以下是当前会话的滚动摘要，请优先据此延续上下文：\n{}",
            summary
        ),
    ))
}

fn build_markdown_output_guidance_message() -> ModelMessage {
    ModelMessage::text(
        ModelRole::System,
        "请严格使用标准Markdown格式回答，合理使用标题、列表、代码块、表格，不要多余解释，只输出纯净Markdown内容。".to_string(),
    )
}

fn weekday_name_from_date(date: &str) -> Option<&'static str> {
    let mut parts = date.split('-');
    let year = parts.next()?.parse::<i32>().ok()?;
    let month = parts.next()?.parse::<usize>().ok()?;
    let day = parts.next()?.parse::<i32>().ok()?;
    if !(1..=12).contains(&month) {
        return None;
    }

    // Sakamoto's algorithm: 0 = Sunday, 1 = Monday, ...
    let offsets = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let adjusted_year = if month < 3 { year - 1 } else { year };
    let weekday = (adjusted_year + adjusted_year / 4 - adjusted_year / 100
        + adjusted_year / 400
        + offsets[month - 1]
        + day)
        .rem_euclid(7);

    match weekday {
        0 => Some("星期日"),
        1 => Some("星期一"),
        2 => Some("星期二"),
        3 => Some("星期三"),
        4 => Some("星期四"),
        5 => Some("星期五"),
        6 => Some("星期六"),
        _ => None,
    }
}

fn build_current_time_message() -> ModelMessage {
    let date = time::utc_offset_date(8);
    let weekday = weekday_name_from_date(&date).unwrap_or("星期未知");
    ModelMessage::text(
        ModelRole::System,
        format!(
            "当前系统日期为 {}（{}，UTC+8/北京时间）。当用户询问今天、昨天、明天、当前日期或相对日期时，必须以这个系统日期为准；不要根据模型训练记忆或联网搜索结果猜测当前日期。",
            date, weekday
        ),
    )
}

fn current_beijing_date_context() -> String {
    let date = time::utc_offset_date(8);
    let weekday = weekday_name_from_date(&date).unwrap_or("星期未知");
    format!("{}（{}，UTC+8/北京时间）", date, weekday)
}

fn build_long_term_memory_message(recalls: &[LongTermMemoryRecall]) -> Option<ModelMessage> {
    if recalls.is_empty() {
        return None;
    }

    let mut content = String::from(
        "以下是后台检索到的长期记忆，只能在与当前问题直接相关、且对准确回答确有帮助时简短参考。不要主动做自我介绍，不要主动汇报这些记忆，不要把它们当作寒暄、扩写或联想素材；在简单问候、事实陈述、日期天气、泛化常识问答中默认不要提及这些记忆：",
    );
    for recall in recalls {
        let snippet = recall.content.trim();
        if snippet.is_empty() {
            continue;
        }

        content.push_str("\n- [");
        content.push_str(recall.source.trim());
        content.push_str("] ");
        content.push_str(snippet);
    }

    Some(ModelMessage::text(ModelRole::System, content))
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    let mut output = value.chars().take(max_chars).collect::<String>();
    if value.chars().count() > max_chars {
        output.push_str("...");
    }
    output
}

fn build_knowledge_context_message(items: &[KnowledgeRecallItem]) -> Option<ModelMessage> {
    if items.is_empty() {
        return None;
    }

    let mut content = String::from(
        "以下内容来自用户本轮选择的知识库，是回答当前问题的优先参考资料。请优先依据这些资料回答；如果资料中没有明确答案，请说明知识库中没有找到明确依据，不要编造。引用资料时可以使用 [K1]、[K2] 这样的标记。",
    );
    let mut used_chars = text_len(&content);
    let mut has_entry = false;

    for (index, item) in items.iter().enumerate() {
        let body = truncate_chars(item.content.trim(), KNOWLEDGE_ITEM_MAX_CHARS);
        if body.trim().is_empty() {
            continue;
        }

        let entry = format!(
            "\n\n[K{}]\n文档：{}\n片段：#{}\n相关度：{:.3}\n内容：\n{}",
            index + 1,
            item.document_name.trim(),
            item.chunk_index + 1,
            item.score,
            body
        );
        let entry_chars = text_len(&entry);
        if used_chars + entry_chars > KNOWLEDGE_CONTEXT_MAX_CHARS {
            break;
        }
        used_chars += entry_chars;
        has_entry = true;
        content.push_str(&entry);
    }

    if has_entry {
        Some(ModelMessage::text(ModelRole::System, content))
    } else {
        None
    }
}

fn knowledge_sources_from_recalls(items: &[KnowledgeRecallItem]) -> Vec<KnowledgeSourceItem> {
    items
        .iter()
        .map(|item| KnowledgeSourceItem {
            knowledge_base_id: item.knowledge_base_id,
            document_id: item.document_id,
            document_name: item.document_name.clone(),
            chunk_id: item.chunk_id,
            chunk_index: item.chunk_index,
            snippet: truncate_chars(item.content.trim(), KNOWLEDGE_SNIPPET_MAX_CHARS),
            score: item.score,
        })
        .collect()
}

fn describe_current_attachment(part: &ModelContentPart) -> Option<String> {
    match part {
        ModelContentPart::Image {
            attachment_id,
            name,
            mime_type,
            ..
        } => Some(format!(
            "图片附件#{}：{}{}",
            attachment_id,
            name.trim(),
            if mime_type.trim().is_empty() {
                String::new()
            } else {
                format!(" ({})", mime_type.trim())
            }
        )),
        ModelContentPart::Audio {
            attachment_id,
            name,
            mime_type,
            ..
        } => Some(format!(
            "音频附件#{}：{}{}",
            attachment_id,
            name.trim(),
            if mime_type.trim().is_empty() {
                String::new()
            } else {
                format!(" ({})", mime_type.trim())
            }
        )),
        ModelContentPart::Video {
            attachment_id,
            name,
            mime_type,
            ..
        } => Some(format!(
            "视频附件#{}：{}{}",
            attachment_id,
            name.trim(),
            if mime_type.trim().is_empty() {
                String::new()
            } else {
                format!(" ({})", mime_type.trim())
            }
        )),
        ModelContentPart::File {
            attachment_id,
            name,
            mime_type,
            ..
        } => Some(format!(
            "文件附件#{}：{}{}",
            attachment_id,
            name.trim(),
            if mime_type.trim().is_empty() {
                String::new()
            } else {
                format!(" ({})", mime_type.trim())
            }
        )),
        ModelContentPart::Text { .. } => None,
    }
}

fn build_current_attachment_focus_message(
    attachment_parts: &[ModelContentPart],
) -> Option<ModelMessage> {
    let attachment_descriptions = attachment_parts
        .iter()
        .filter_map(describe_current_attachment)
        .collect::<Vec<_>>();
    if attachment_descriptions.is_empty() {
        return None;
    }

    let has_audio = attachment_parts
        .iter()
        .any(|part| matches!(part, ModelContentPart::Audio { .. }));
    let mut content = String::from(
        "你已经收到本轮用户刚上传的当前附件。若用户本轮是在请求识别、转写、解读、分析或总结附件内容，请优先且仅基于这些当前附件作答，不要复用历史轮次中的旧附件内容、旧转写结果、旧摘要或旧分析，除非用户明确要求比较历史内容。",
    );
    if has_audio {
        content.push_str(
            "\n若当前附件包含音频，请先转写当前音频，再给出简要概括；若音频内容较短或只是测试语句，也要如实转写，不要套用上一段音频的结果。",
        );
    }
    content.push_str("\n当前附件如下：");
    for item in attachment_descriptions {
        content.push_str("\n- ");
        content.push_str(&item);
    }

    Some(ModelMessage::text(ModelRole::System, content))
}

fn is_attachment_delivery_request(query: &str) -> bool {
    let normalized = query.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }

    let keywords = [
        "原文件",
        "原件",
        "下载",
        "发给我",
        "发我",
        "给我文件",
        "给我附件",
        "重新发",
        "再发",
        "download",
        "send me",
        "give me",
        "send back",
        "send it",
    ];

    keywords.iter().any(|keyword| normalized.contains(keyword))
}

fn should_skip_long_term_recall(query: &str, has_current_attachments: bool) -> bool {
    if !has_current_attachments {
        return false;
    }

    let normalized = query.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return true;
    }

    let generic_attachment_queries = [
        "解读一下",
        "看一下",
        "看一看",
        "看看",
        "分析一下",
        "分析",
        "介绍一下",
        "这是什么",
        "是什么",
        "这是啥",
        "说说",
        "讲讲",
        "帮我看看",
        "帮我分析",
        "read this",
        "analyze this",
        "what is this",
        "describe this",
    ];

    normalized.chars().count() <= 12
        || generic_attachment_queries
            .iter()
            .any(|pattern| normalized.contains(pattern))
}

fn is_simple_greeting_query(query: &str) -> bool {
    let normalized = query
        .trim()
        .trim_matches(|ch: char| ch.is_ascii_punctuation() || ch.is_whitespace())
        .to_ascii_lowercase();

    matches!(
        normalized.as_str(),
        "你好" | "你好啊" | "您好" | "嗨" | "哈喽" | "hello" | "hi" | "hey"
    )
}

fn is_simple_assistant_identity_query(query: &str) -> bool {
    let normalized = query.trim().to_ascii_lowercase();
    let patterns = [
        "你是谁",
        "你叫什么",
        "你叫什么名字",
        "你叫啥",
        "你叫啥名",
        "who are you",
        "what are you",
        "what is your name",
        "what's your name",
    ];

    patterns.iter().any(|pattern| normalized.contains(pattern))
}

fn is_simple_user_identity_query(query: &str) -> bool {
    let normalized = query.trim().to_ascii_lowercase();
    let patterns = [
        "我是谁",
        "我叫什么",
        "我叫什么名字",
        "我的名字",
        "还记得我是谁",
        "记得我吗",
        "你记得我吗",
        "还记得我吗",
        "who am i",
        "what is my name",
        "what's my name",
        "remember me",
        "remember who i am",
    ];

    patterns.iter().any(|pattern| normalized.contains(pattern))
}

fn is_simple_meta_query(query: &str) -> bool {
    is_simple_greeting_query(query)
        || is_simple_assistant_identity_query(query)
        || is_simple_user_identity_query(query)
}

fn should_limit_historical_context(query: &str, has_current_attachments: bool) -> bool {
    should_skip_long_term_recall(query, has_current_attachments) || is_simple_meta_query(query)
}

fn query_explicitly_needs_long_term_memory(query: &str) -> bool {
    let normalized = query.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }

    let patterns = [
        "还记得我是谁",
        "记得我吗",
        "还记得我吗",
        "我是谁",
        "我叫什么",
        "我叫什么名字",
        "我的名字",
        "之前给的",
        "之前提过",
        "之前说过",
        "之前那个",
        "长期记忆",
        "who am i",
        "what is my name",
        "what's my name",
        "remember me",
        "remember who i am",
        "my name",
        "long term memory",
    ];

    patterns.iter().any(|pattern| normalized.contains(pattern))
}

fn build_simple_meta_response_guidance_message(query: &str) -> Option<ModelMessage> {
    if is_simple_user_identity_query(query) {
        return Some(ModelMessage::text(
            ModelRole::System,
            "当前用户在做简短的身份确认。若长期记忆中有直接相关的用户身份信息，可简短直接回答；不要补充会话摘要、历史项目、附件测试、硬件分析或下一步建议。".to_string(),
        ));
    }

    if is_simple_greeting_query(query) || is_simple_assistant_identity_query(query) {
        return Some(ModelMessage::text(
            ModelRole::System,
            "当前用户在做简短问候或询问助手身份。请直接简短回答当前问题，不要主动补充会话摘要、历史项目、附件测试、硬件分析或下一步建议。".to_string(),
        ));
    }

    None
}

fn build_attachment_delivery_message(items: &[AttachmentDeliveryItem]) -> Option<ModelMessage> {
    if items.is_empty() {
        return None;
    }

    let mut content = String::from(
        "系统已经找到可直接回传给用户的历史附件。你不需要说自己无法发送文件或图片；请直接告诉用户相关附件已随本条消息附上，可下载查看。",
    );
    for item in items {
        content.push_str("\n- 附件#");
        content.push_str(&item.attachment_id.to_string());
        content.push_str(" [");
        content.push_str(item.media_kind.trim());
        content.push_str("] ");
        content.push_str(item.name.trim());
        if !item.mime_type.trim().is_empty() {
            content.push_str(" (");
            content.push_str(item.mime_type.trim());
            content.push(')');
        }
    }

    Some(ModelMessage::text(ModelRole::System, content))
}

fn build_attachment_delivery_reply(
    is_delivery_request: bool,
    items: &[AttachmentDeliveryItem],
) -> Option<String> {
    if !is_delivery_request {
        return None;
    }

    let attachment_names = items
        .iter()
        .map(|item| item.name.trim())
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>();

    if items.is_empty() {
        return Some(
            "我暂时没有找到与你这次描述匹配的历史附件。你可以换一个更具体的名字、类型或时间线索再试一次。"
                .to_string(),
        );
    }

    if attachment_names.is_empty() {
        return Some(
            "我已经为你找到相关附件，文件已随本条消息附上，你可以直接下载查看。".to_string(),
        );
    }

    if attachment_names.len() == 1 {
        return Some(format!(
            "我已经为你找到对应附件，文件已随本条消息附上，可直接下载查看：{}。",
            attachment_names[0]
        ));
    }

    Some(format!(
        "我找到了多个可能相关的附件，已一并附上供你选择下载：{}。",
        attachment_names.join("、")
    ))
}

fn align_reply_with_attachment_delivery(
    reply: String,
    attachments: &[AttachmentDeliveryItem],
) -> String {
    if attachments.is_empty() {
        return reply;
    }

    let normalized = reply.trim().to_ascii_lowercase();
    let denial_markers = [
        "不能发送",
        "无法发送",
        "没法发送",
        "没有办法发送",
        "不能直接发送",
        "无法直接发送",
        "无法访问图片",
        "不能提供",
        "cannot send",
        "can't send",
        "unable to send",
    ];

    if denial_markers
        .iter()
        .any(|marker| normalized.contains(marker))
    {
        return "我已经为你找到相关附件，文件已随本条消息附上，你可以直接下载查看。".to_string();
    }

    reply
}

fn drain_oldest_turn(messages: &mut Vec<ModelMessage>) -> Vec<ModelMessage> {
    let drain_count = usize::min(2, messages.len());
    messages.drain(0..drain_count).collect()
}

fn text_len(value: &str) -> usize {
    value.trim().chars().count()
}

fn message_chars(messages: &[ModelMessage]) -> usize {
    messages
        .iter()
        .map(ModelMessage::text_content)
        .map(|content| text_len(&content))
        .sum()
}

fn duration_to_millis(duration: Duration) -> u64 {
    duration.as_millis().min(u128::from(u64::MAX)) as u64
}

fn fallback_single_string_argument(user_query: &str) -> String {
    let mut value = user_query.trim().to_string();
    for pattern in [
        "现在",
        "当前",
        "当地",
        "那边",
        "那儿",
        "时间",
        "是多少",
        "是几点",
        "几点",
        "查询",
        "请问",
        "的",
        "？",
        "?",
    ] {
        value = value.replace(pattern, "");
    }
    let value = value.trim();
    if value.is_empty() {
        user_query.trim().to_string()
    } else {
        value.to_string()
    }
}

fn build_single_tool_fallback_call(
    tool: &SkillToolDefinition,
    user_query: &str,
) -> Option<ToolCall> {
    let required_parameters = tool
        .spec
        .parameters
        .iter()
        .filter(|parameter| parameter.required)
        .collect::<Vec<_>>();
    if required_parameters.len() != 1 {
        return None;
    }
    let parameter = required_parameters[0];
    if parameter.name.trim().is_empty() || parameter.param_type != "string" {
        return None;
    }

    let mut arguments = serde_json::Map::new();
    arguments.insert(
        parameter.name.clone(),
        anchor::json::Value::String(fallback_single_string_argument(user_query)),
    );

    Some(ToolCall {
        tool_name: tool.tool_key.clone(),
        arguments: anchor::json::Value::Object(arguments),
    })
}

fn build_read_skill_file_fallback_call(tools: &[SkillToolDefinition]) -> Option<ToolCall> {
    let tool = tools
        .iter()
        .find(|tool| tool.enabled && tool.tool_key == "read-skill-file")?;

    let mut arguments = serde_json::Map::new();
    arguments.insert(
        "path".to_string(),
        anchor::json::Value::String("SKILL.md".to_string()),
    );

    Some(ToolCall {
        tool_name: tool.tool_key.clone(),
        arguments: anchor::json::Value::Object(arguments),
    })
}

fn build_skill_tool_failure_reply(results: &[ToolResult]) -> Option<String> {
    if results.is_empty() || results.iter().any(|result| result.success) {
        return None;
    }

    let details = results
        .iter()
        .map(|result| {
            let error = result.error.as_deref().unwrap_or("未知错误").trim();
            let content = result.content.trim();
            if content.is_empty() {
                format!("- `{}`：{}", result.tool_name, error)
            } else {
                format!("- `{}`：{}；{}", result.tool_name, error, content)
            }
        })
        .collect::<Vec<_>>()
        .join("\n");

    Some(format!(
        "抱歉，当前 Skill 的工具调用全部失败，所以我不能继续用常识、系统时间或历史知识推算答案。\n\n失败详情：\n{}\n\n请检查该 Skill 的 `SKILL.md`、脚本参数、用户级环境变量或上游服务状态后再试。",
        details
    ))
}

fn maybe_inject_qr_attachment(call: ToolCall, attachment_ids: &[Id]) -> ToolCall {
    if !is_qr_tool_name(&call.tool_name) {
        return call;
    }

    let mut arguments = call.arguments.as_object().cloned().unwrap_or_default();
    if let Some(attachment_id) = attachment_ids.first() {
        arguments.insert(
            "attachment_id".to_string(),
            anchor::json::Value::String(attachment_id.to_string()),
        );
    }

    ToolCall {
        tool_name: call.tool_name,
        arguments: anchor::json::Value::Object(arguments),
    }
}

fn is_qr_tool_name(tool_name: &str) -> bool {
    let normalized = tool_name.trim().to_ascii_lowercase();
    normalized.contains("qr") || normalized.contains("二维码")
}

struct AgenticSkillRuntime<'ctx, 'sink> {
    engine: &'ctx Engine,
    context: &'ctx Context,
    session_id: Id,
    user: &'ctx UserContext,
    skill_key: &'ctx str,
    attachment_ids: &'ctx [Id],
    progress_sink: Option<&'sink mut dyn ModelChunkSink>,
}

impl AgenticSkillCreationRuntime for AgenticSkillRuntime<'_, '_> {
    async fn select_tool_call_text(&mut self, messages: Vec<ModelMessage>) -> Result<String> {
        let selection = self
            .engine
            .supply
            .chat_completion(ModelCompletionInput {
                messages,
                enable_thinking: Some(false),
            })
            .await?;
        Ok(selection.message.text_content())
    }

    async fn execute_tool_call(&mut self, call: ToolCall) -> Result<ToolResult> {
        self.engine
            .supply
            .execute_skill_tool(
                self.context,
                self.session_id,
                self.user.clone(),
                self.skill_key.to_string(),
                call,
            )
            .await
    }

    fn prepare_tool_call(&mut self, call: ToolCall) -> ToolCall {
        maybe_inject_qr_attachment(call, self.attachment_ids)
    }

    fn push_progress_text(&mut self, text: &str) -> Result<()> {
        if let Some(sink) = self.progress_sink.as_deref_mut() {
            sink.push_text(text)?;
        }
        Ok(())
    }
}

fn extract_json_value_from_text(text: &str) -> Option<anchor::json::Value> {
    let trimmed = text.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        return serde_json::from_str::<anchor::json::Value>(trimmed).ok();
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end <= start {
        return None;
    }
    serde_json::from_str::<anchor::json::Value>(&trimmed[start..=end]).ok()
}

fn should_rewrite_skill_tool_arguments(tool: &SkillToolDefinition) -> bool {
    !matches!(
        tool.handler_name.as_str(),
        "skill_file_read" | "skill_file_list" | "skill_env_inspect"
    )
}

fn trim_config_value(value: &str) -> String {
    value
        .trim()
        .trim_matches(|ch: char| {
            matches!(
                ch,
                '：' | ':' | '=' | '，' | ',' | ';' | '；' | ' ' | '\t' | '"' | '\'' | '“' | '”'
            )
        })
        .trim()
        .to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConfigValueKind {
    Identity,
    Secret,
    Endpoint,
    Other,
}

fn compact_config_text(value: &str) -> String {
    value
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || ('\u{4e00}'..='\u{9fff}').contains(ch))
        .collect()
}

fn classify_env_value_kind(env_name: &str) -> ConfigValueKind {
    let normalized = env_name.trim().to_ascii_uppercase();
    if normalized.ends_with("_URL")
        || normalized.ends_with("_HOST")
        || normalized.ends_with("_BASE_URL")
        || normalized.ends_with("_ENDPOINT")
        || normalized.ends_with("_URI")
        || normalized.ends_with("_DOMAIN")
    {
        ConfigValueKind::Endpoint
    } else if normalized.ends_with("_USER")
        || normalized.ends_with("_EMAIL")
        || normalized.ends_with("_ACCOUNT")
        || normalized.ends_with("_USERNAME")
        || normalized.ends_with("_LOGIN")
    {
        ConfigValueKind::Identity
    } else if normalized.ends_with("_PASS")
        || normalized.ends_with("_PASSWORD")
        || normalized.ends_with("_TOKEN")
        || normalized.ends_with("_SECRET")
        || normalized.ends_with("_KEY")
        || normalized.ends_with("_ACCESS_KEY")
        || normalized.ends_with("_API_KEY")
    {
        ConfigValueKind::Secret
    } else {
        ConfigValueKind::Other
    }
}

fn config_value_kind_aliases(kind: ConfigValueKind) -> &'static [&'static str] {
    match kind {
        ConfigValueKind::Identity => &[
            "邮箱",
            "账号",
            "账户",
            "用户名",
            "用户",
            "email",
            "mail",
            "user",
            "username",
            "account",
            "login",
        ],
        ConfigValueKind::Secret => &[
            "密码",
            "口令",
            "授权码",
            "验证码",
            "密钥",
            "令牌",
            "token",
            "secret",
            "key",
            "api_key",
            "api key",
            "access key",
            "pass",
        ],
        ConfigValueKind::Endpoint => &[
            "url",
            "地址",
            "网址",
            "接口地址",
            "endpoint",
            "host",
            "域名",
            "uri",
        ],
        ConfigValueKind::Other => &[],
    }
}

fn config_segments(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .flat_map(|line| line.split(|ch: char| matches!(ch, '，' | ',' | '；' | ';' | '、')))
}

fn extract_config_pairs_from_text(text: &str) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for segment in config_segments(text) {
        let segment = segment.trim();
        if segment.is_empty() {
            continue;
        }
        if segment.contains("://") {
            continue;
        }

        let delimiter = segment
            .char_indices()
            .find(|(_, ch)| matches!(ch, '：' | ':' | '='));
        let Some((delimiter_index, delimiter_char)) = delimiter else {
            continue;
        };

        let label = trim_config_value(&segment[..delimiter_index]);
        let value = trim_config_value(&segment[delimiter_index + delimiter_char.len_utf8()..]);
        if label.is_empty() || value.is_empty() {
            continue;
        }
        if matches!(label.as_str(), "http" | "https" | "ftp" | "file") {
            continue;
        }
        pairs.push((label, value));
    }
    pairs
}

fn label_matches_env_name(label: &str, env_name: &str) -> bool {
    let label_compact = compact_config_text(label);
    let env_compact = compact_config_text(env_name);
    if label_compact.is_empty() || env_compact.is_empty() {
        return false;
    }
    if label_compact == env_compact
        || label_compact.contains(&env_compact)
        || env_compact.contains(&label_compact)
    {
        return true;
    }

    let meaningful_tokens = env_name
        .split(|ch: char| matches!(ch, '_' | '-' | '.' | '/'))
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(compact_config_text)
        .filter(|token| {
            !matches!(
                token.as_str(),
                "api"
                    | "key"
                    | "secret"
                    | "token"
                    | "pass"
                    | "password"
                    | "user"
                    | "email"
                    | "account"
                    | "host"
                    | "url"
                    | "uri"
                    | "endpoint"
                    | "base"
                    | "config"
                    | "setting"
            )
        })
        .collect::<Vec<_>>();

    !meaningful_tokens.is_empty()
        && meaningful_tokens
            .iter()
            .all(|token| label_compact.contains(token.as_str()))
}

fn label_matches_value_kind(label: &str, kind: ConfigValueKind) -> bool {
    let label_compact = compact_config_text(label);
    if label_compact.is_empty() {
        return false;
    }
    config_value_kind_aliases(kind).iter().any(|alias| {
        let alias_compact = compact_config_text(alias);
        !alias_compact.is_empty() && label_compact.contains(&alias_compact)
    })
}

fn config_argument_value_to_string(value: &anchor::json::Value) -> Option<String> {
    if let Some(text) = value.as_str() {
        return Some(text.trim().to_string());
    }
    if let Some(number) = value.as_i64() {
        return Some(number.to_string());
    }
    if let Some(number) = value.as_u64() {
        return Some(number.to_string());
    }
    if let Some(number) = value.as_f64() {
        return Some(number.to_string());
    }
    if let Some(boolean) = value.as_bool() {
        return Some(boolean.to_string());
    }
    if value.is_null() {
        return None;
    }
    Some(serde_json::to_string(value).unwrap_or_default())
}

fn collect_config_pairs_from_arguments(
    initial_arguments: &anchor::json::Value,
) -> serde_json::Map<String, anchor::json::Value> {
    let mut pairs = serde_json::Map::new();

    if let Some(env_values) = initial_arguments
        .get("env_values")
        .and_then(anchor::json::Value::as_object)
    {
        for (key, value) in env_values {
            if looks_like_env_name(key) {
                if let Some(value) = config_argument_value_to_string(value)
                    .map(|value| value.trim().to_string())
                    .filter(|value| !value.is_empty())
                {
                    pairs.insert(key.trim().to_string(), anchor::json::Value::String(value));
                }
            }
        }
    }

    if let Some(object) = initial_arguments.as_object() {
        for (key, value) in object {
            if key == "env_name" || key == "env_value" || key == "env_values" {
                continue;
            }
            if looks_like_env_name(key) {
                if let Some(value) = config_argument_value_to_string(value)
                    .map(|value| value.trim().to_string())
                    .filter(|value| !value.is_empty())
                {
                    pairs
                        .entry(key.trim().to_string())
                        .or_insert(anchor::json::Value::String(value));
                }
            }
        }
    }

    let env_name = initial_arguments
        .get("env_name")
        .and_then(anchor::json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string);
    let env_value = initial_arguments
        .get("env_value")
        .and_then(config_argument_value_to_string)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    if let (Some(env_name), Some(env_value)) = (env_name, env_value) {
        if looks_like_env_name(&env_name) {
            pairs
                .entry(env_name)
                .or_insert(anchor::json::Value::String(env_value));
        }
    }

    pairs
}

fn insert_inferred_env_pair(
    inferred: &mut serde_json::Map<String, anchor::json::Value>,
    env_name: &str,
    env_value: &str,
) {
    if looks_like_env_name(env_name) && !env_value.trim().is_empty() {
        inferred
            .entry(env_name.trim().to_string())
            .or_insert(anchor::json::Value::String(env_value.trim().to_string()));
    }
}

fn infer_configure_skill_env_arguments(
    tool: &SkillToolDefinition,
    user_query: &str,
    initial_arguments: &anchor::json::Value,
) -> Option<anchor::json::Value> {
    let required_env = tool
        .spec
        .parameters
        .iter()
        .find(|parameter| parameter.name == "env_name")
        .map(|parameter| parameter.enum_values.clone())
        .unwrap_or_default();
    if required_env.is_empty() {
        return None;
    }

    if !collect_config_pairs_from_arguments(initial_arguments).is_empty() {
        return None;
    }

    let user_query = user_query.trim();
    if user_query.is_empty() {
        return None;
    }

    let parsed_pairs = extract_config_pairs_from_text(user_query);
    let has_parsed_pairs = !parsed_pairs.is_empty();
    if !has_parsed_pairs {
        return None;
    }

    let identity_envs = required_env
        .iter()
        .filter(|env_name| classify_env_value_kind(env_name) == ConfigValueKind::Identity)
        .cloned()
        .collect::<Vec<_>>();
    let secret_envs = required_env
        .iter()
        .filter(|env_name| classify_env_value_kind(env_name) == ConfigValueKind::Secret)
        .cloned()
        .collect::<Vec<_>>();
    let endpoint_envs = required_env
        .iter()
        .filter(|env_name| classify_env_value_kind(env_name) == ConfigValueKind::Endpoint)
        .cloned()
        .collect::<Vec<_>>();

    let mut inferred_env_values = serde_json::Map::new();
    let mut label_matched = false;
    for (label, value) in &parsed_pairs {
        if value.trim().is_empty() {
            continue;
        }

        if let Some(env_name) = required_env
            .iter()
            .find(|env_name| label_matches_env_name(label, env_name))
        {
            insert_inferred_env_pair(&mut inferred_env_values, env_name, value);
            label_matched = true;
            continue;
        }

        if label_matches_value_kind(label, ConfigValueKind::Identity) && !identity_envs.is_empty() {
            for env_name in &identity_envs {
                insert_inferred_env_pair(&mut inferred_env_values, env_name, value);
            }
            label_matched = true;
            continue;
        }
        if label_matches_value_kind(label, ConfigValueKind::Secret) && !secret_envs.is_empty() {
            for env_name in &secret_envs {
                insert_inferred_env_pair(&mut inferred_env_values, env_name, value);
            }
            label_matched = true;
            continue;
        }
        if label_matches_value_kind(label, ConfigValueKind::Endpoint) && !endpoint_envs.is_empty() {
            for env_name in &endpoint_envs {
                insert_inferred_env_pair(&mut inferred_env_values, env_name, value);
            }
            label_matched = true;
            continue;
        }

        if required_env.len() == 1 {
            insert_inferred_env_pair(&mut inferred_env_values, &required_env[0], value);
            label_matched = true;
        }
    }

    if inferred_env_values.is_empty() && required_env.len() == 1 && has_parsed_pairs {
        if let Some((_, value)) = parsed_pairs.first() {
            insert_inferred_env_pair(&mut inferred_env_values, &required_env[0], value);
        }
    }

    if inferred_env_values.is_empty() {
        return None;
    }

    if inferred_env_values.len() == 1 && label_matched {
        if let Some((env_name, env_value)) = inferred_env_values.iter().next() {
            if let Some(value) = env_value.as_str().map(str::to_string) {
                let mut object = serde_json::Map::new();
                object.insert(
                    "env_name".to_string(),
                    anchor::json::Value::String(env_name.clone()),
                );
                object.insert("env_value".to_string(), anchor::json::Value::String(value));
                return Some(anchor::json::Value::Object(object));
            }
        }
    }

    Some(anchor::json::Value::Object({
        let mut object = serde_json::Map::new();
        object.insert(
            "env_values".to_string(),
            anchor::json::Value::Object(inferred_env_values),
        );
        object
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configure_tool(required_env: &[&str]) -> SkillToolDefinition {
        SkillToolDefinition {
            tool_key: "configure-skill-env".to_string(),
            name: "配置 Skill 环境变量".to_string(),
            description: String::new(),
            tool_type: crate::skill::ToolType::Function,
            spec: crate::skill::ToolSpec {
                name: "configure-skill-env".to_string(),
                description: String::new(),
                parameters: vec![crate::skill::ToolParameter {
                    name: "env_name".to_string(),
                    description: String::new(),
                    param_type: "string".to_string(),
                    required: true,
                    default: None,
                    enum_values: required_env.iter().map(|value| value.to_string()).collect(),
                }],
                return_type: "json".to_string(),
                return_description: String::new(),
            },
            prompt: String::new(),
            handler_name: "skill_env_configure".to_string(),
            config: serde_json::json!({}),
            timeout_ms: 5_000,
            retries: 0,
            enabled: true,
        }
    }

    #[test]
    fn infers_multiple_env_values_from_labeled_config_pairs() {
        let tool = configure_tool(&["IMAP_USER", "SMTP_USER", "IMAP_PASS", "SMTP_PASS"]);
        let arguments = infer_configure_skill_env_arguments(
            &tool,
            "QQ邮箱号：1627660599@qq.com，授权码：bipmisrfpbkreaji",
            &serde_json::json!({
                "env_name": "IMAP_USER",
                "env_value": ""
            }),
        )
        .expect("should infer env values");

        let env_values = arguments
            .get("env_values")
            .and_then(serde_json::Value::as_object)
            .expect("expected env_values");
        assert_eq!(
            env_values
                .get("IMAP_USER")
                .and_then(serde_json::Value::as_str),
            Some("1627660599@qq.com")
        );
        assert_eq!(
            env_values
                .get("SMTP_USER")
                .and_then(serde_json::Value::as_str),
            Some("1627660599@qq.com")
        );
        assert_eq!(
            env_values
                .get("IMAP_PASS")
                .and_then(serde_json::Value::as_str),
            Some("bipmisrfpbkreaji")
        );
        assert_eq!(
            env_values
                .get("SMTP_PASS")
                .and_then(serde_json::Value::as_str),
            Some("bipmisrfpbkreaji")
        );
    }

    #[test]
    fn infers_single_config_pair_from_explicit_key_value() {
        let tool = configure_tool(&["OPENAI_API_KEY"]);
        let arguments = infer_configure_skill_env_arguments(
            &tool,
            "OPENAI_API_KEY: sk-abc123",
            &serde_json::json!({
                "env_name": "OPENAI_API_KEY",
                "env_value": ""
            }),
        )
        .expect("should infer env value");

        assert_eq!(
            arguments
                .get("env_name")
                .and_then(serde_json::Value::as_str),
            Some("OPENAI_API_KEY")
        );
        assert_eq!(
            arguments
                .get("env_value")
                .and_then(serde_json::Value::as_str),
            Some("sk-abc123")
        );
    }
}

struct TimingChunkSink<'a> {
    inner: &'a mut dyn ModelChunkSink,
    model_started_at: Instant,
    first_emit_ms: Option<u64>,
}

impl<'a> TimingChunkSink<'a> {
    fn new(inner: &'a mut dyn ModelChunkSink, model_started_at: Instant) -> Self {
        Self {
            inner,
            model_started_at,
            first_emit_ms: None,
        }
    }

    fn mark_first_emit(&mut self) {
        if self.first_emit_ms.is_none() {
            self.first_emit_ms = Some(duration_to_millis(self.model_started_at.elapsed()));
        }
    }
}

impl ModelChunkSink for TimingChunkSink<'_> {
    fn push_text(&mut self, text: &str) -> Result<()> {
        if !text.is_empty() {
            self.mark_first_emit();
        }
        self.inner.push_text(text)
    }

    fn push_reasoning(&mut self, text: &str) -> Result<()> {
        if !text.is_empty() {
            self.mark_first_emit();
        }
        self.inner.push_reasoning(text)
    }
}

impl Engine {
    async fn rewrite_web_search_query(
        &self,
        user_query: &str,
        short_term_messages: &[ModelMessage],
        summary_buffer_messages: &[ModelMessage],
        rolling_summary: Option<&str>,
    ) -> Result<String> {
        let user_query = user_query.trim();
        if user_query.is_empty() {
            return Ok(String::new());
        }

        let prompt = web_search::build_rewrite_prompt(WebSearchContext {
            current_date: current_beijing_date_context(),
            user_query,
            rolling_summary,
            summary_buffer_messages,
            short_term_messages,
        });

        let result = self
            .supply
            .chat_completion(ModelCompletionInput {
                messages: vec![
                    ModelMessage::text(
                        ModelRole::System,
                        "你是搜索查询改写器，只输出最终搜索查询句。".to_string(),
                    ),
                    ModelMessage::text(ModelRole::User, prompt),
                ],
                enable_thinking: Some(false),
            })
            .await?;
        Ok(web_search::normalize_query_text(
            &result.message.text_content(),
            user_query,
        ))
    }

    async fn run_web_search_capability(
        &self,
        context: &Context,
        enabled: bool,
        user_query: &str,
        short_term_messages: &[ModelMessage],
        summary_buffer_messages: &[ModelMessage],
        rolling_summary: Option<&str>,
    ) -> Result<(String, WebSearchOutput)> {
        if !enabled || user_query.trim().is_empty() {
            return Ok((
                String::new(),
                WebSearchOutput {
                    messages: Vec::new(),
                    sources: Vec::new(),
                    source_chars: 0,
                },
            ));
        }

        let query = match self
            .rewrite_web_search_query(
                user_query,
                short_term_messages,
                summary_buffer_messages,
                rolling_summary,
            )
            .await
        {
            Ok(query) => query,
            Err(_) => user_query.trim().to_string(),
        };

        if query.trim().is_empty() {
            return Ok((
                query,
                WebSearchOutput {
                    messages: Vec::new(),
                    sources: Vec::new(),
                    source_chars: 0,
                },
            ));
        }

        let results = self.supply.search_web(context, query.clone(), 5).await?;
        Ok((
            query.clone(),
            web_search::output(user_query, &query, results),
        ))
    }

    async fn rewrite_skill_tool_arguments(
        &self,
        messages: &[ModelMessage],
        user_query: &str,
        tool: &SkillToolDefinition,
        initial_arguments: &anchor::json::Value,
    ) -> Result<anchor::json::Value> {
        if tool.handler_name == "skill_env_configure"
            && let Some(inferred) =
                infer_configure_skill_env_arguments(tool, user_query, initial_arguments)
        {
            return Ok(inferred);
        }
        if !should_rewrite_skill_tool_arguments(tool) {
            return Ok(initial_arguments.clone());
        }

        let mut rewrite_messages = messages.to_vec();
        rewrite_messages.push(ModelMessage::text(
            ModelRole::System,
            format!(
                "你是 Skill 工具参数转换器，只输出工具 arguments JSON 对象。\n\n\
你的任务：把用户自然语言转换成当前工具真实需要的参数。\n\n\
严格规则：\n\
- 只能输出 JSON object，不要解释、不要 Markdown、不要回答用户问题。\n\
- 必须依据工具 schema、参数描述、`SKILL.md`、脚本帮助说明以及上下文中的联网搜索结果来规范化参数。\n\
- 如果当前工具是 `run-skill-script`，必须把用户自然语言转换成脚本真实需要的 `script_path` 和命令行 `args`；例如脚本要求 IANA timezone 时，应在 args 中传入 `Asia/Shanghai` 这类值，而不是整句用户问题。\n\
- 如果当前工具是 `run-http-request`，必须严格依据 `SKILL.md`、curl 示例或 API 说明构造 method、url、headers、body；例如天气 Skill 写了 `wttr.in/Shanghai?format=3` 时，应把用户的“上海”转换为 URL 中的 `Shanghai`。\n\
- 只保留工具声明的参数；除非 schema 本身要求 object/freeform，不要新增未知字段。\n\
- 必填参数缺失且无法从用户话语或上下文确定时，保留原始参数，不要编造。\n\
- 不要调用 API，不要替换 Skill 的 API，不要模拟接口结果。\n\
- 如果参数是密钥、Token 或 API Key，必须逐字保留用户提供的值，不要改写、截断或展示在额外文本中。\n\n\
当前工具：\n{}\n\n\
初始 arguments：\n{}",
                skill::format_tools_for_context(&[tool.clone()]),
                serde_json::to_string_pretty(initial_arguments).unwrap_or_else(|_| "{}".into())
            ),
        ));
        rewrite_messages.push(ModelMessage::text(
            ModelRole::User,
            format!("当前用户问题：{}", user_query.trim()),
        ));

        let rewritten = self
            .supply
            .chat_completion(ModelCompletionInput {
                messages: rewrite_messages,
                enable_thinking: Some(false),
            })
            .await?;

        let Some(value) = extract_json_value_from_text(&rewritten.message.text_content()) else {
            return Ok(initial_arguments.clone());
        };
        if value.is_object() {
            Ok(value)
        } else {
            Ok(initial_arguments.clone())
        }
    }

    async fn run_skill_tool_calls(
        &self,
        context: &Context,
        session_id: Id,
        user: &UserContext,
        skill_key: &str,
        tools: &[SkillToolDefinition],
        messages: &[ModelMessage],
        user_query: &str,
        attachment_ids: &[Id],
    ) -> Result<Vec<ToolResult>> {
        if tools.is_empty() || user_query.trim().is_empty() {
            return Ok(Vec::new());
        }

        let enabled_tool_keys = tools
            .iter()
            .filter(|tool| tool.enabled)
            .map(|tool| tool.tool_key.as_str())
            .collect::<Vec<_>>();
        if enabled_tool_keys.is_empty() {
            return Ok(Vec::new());
        }

        let mut loop_messages = messages.to_vec();
        let mut results = Vec::new();
        let mut no_call_retries = 0usize;
        for step_index in 0..SKILL_MAX_STEPS {
            let mut selector_messages = loop_messages.clone();
            selector_messages.push(ModelMessage::text(
                ModelRole::System,
                format!(
                    "你是 Skill 工具调度器。当前用户选择的 Skill 是 `{}`。\n\n{}\n\
这是第 {} 轮工具调度。只判断下一步是否需要调用工具，不要回答用户问题。\n\
如果需要调用工具，只输出严格 JSON：{{\"tool_calls\":[{{\"tool_name\":\"工具标识\",\"arguments\":{{}}}}]}}。\n\
如果已经拿到足够工具结果，或本轮确实不需要再调用工具，只输出严格 JSON：{{\"tool_calls\":[]}}。\n\
执行主流 Skill 时，通常应先调用 `read-skill-file` 读取 `SKILL.md`；读完后如果任务需要脚本、API、邮件、网页、实时数据或外部系统，必须继续调用 `run-skill-script` 或 `run-http-request`，不能把 `<tool_call>` 或工具 JSON 留到最终回答里。\n\
如果用户询问当前 Skill 需要配置什么 API Key、Token、环境变量、密钥，或为什么缺配置，优先调用 `inspect-skill-env`。\n\
如果用户提供了 API Key、Token、环境变量值或密钥，优先调用 `configure-skill-env`；配置保存成功后，如本轮还要求继续执行任务，再调用对应业务工具。\n\
如果上下文中已有联网搜索结果，请仅用它来判断和修正传给 Skill 脚本的参数；不得改造 Skill 的 API、替换接口、模拟返回或用常识补工具结果。\n\
tool_name 必须从可用工具标识中选择，最多调用 {} 个工具。",
                    skill_key,
                    skill::format_tools_for_context(tools),
                    step_index + 1,
                    SKILL_MAX_CALLS_PER_STEP,
                ),
            ));
            selector_messages.push(ModelMessage::text(
                ModelRole::User,
                format!("当前用户问题：{}", user_query.trim()),
            ));

            let selection = self
                .supply
                .chat_completion(ModelCompletionInput {
                    messages: selector_messages,
                    enable_thinking: Some(false),
                })
                .await?;
            let mut tool_calls =
                skill::parse_tool_calls_from_response(&selection.message.text_content())
                    .into_iter()
                    .filter(|call| enabled_tool_keys.iter().any(|key| *key == call.tool_name))
                    .take(SKILL_MAX_CALLS_PER_STEP)
                    .collect::<Vec<_>>();

            if tool_calls.is_empty() && step_index == 0 {
                if let Some(fallback_call) = build_read_skill_file_fallback_call(tools) {
                    tool_calls.push(fallback_call);
                } else if tools.len() == 1
                    && let Some(fallback_call) =
                        build_single_tool_fallback_call(&tools[0], user_query)
                {
                    tool_calls.push(fallback_call);
                }
            }

            if tool_calls.is_empty() {
                if results.is_empty() && no_call_retries < 1 {
                    no_call_retries += 1;
                    loop_messages.push(ModelMessage::text(
                        ModelRole::System,
                        format!(
                            "上一轮没有返回可解析的工具调用 JSON，原始输出如下：\n{}\n\n如果用户任务需要读取 Skill 说明或执行脚本，必须继续输出真实工具调用 JSON；不要用自然语言解释将要调用工具，也不要输出 `<tool_call>` 给最终用户。",
                            selection.message.text_content()
                        ),
                    ));
                    continue;
                }
                break;
            }
            no_call_retries = 0;

            let mut step_results = Vec::new();
            for call in tool_calls {
                let mut call = maybe_inject_qr_attachment(call, attachment_ids);
                if let Some(tool) = tools.iter().find(|tool| tool.tool_key == call.tool_name) {
                    let rewritten_arguments = self
                        .rewrite_skill_tool_arguments(
                            &loop_messages,
                            user_query,
                            tool,
                            &call.arguments,
                        )
                        .await
                        .unwrap_or_else(|_| call.arguments.clone());
                    call.arguments = rewritten_arguments;
                    call = maybe_inject_qr_attachment(call, attachment_ids);
                }
                let tool_name = call.tool_name.clone();
                let result = match self
                    .supply
                    .execute_skill_tool(
                        context,
                        session_id,
                        user.clone(),
                        skill_key.to_string(),
                        call,
                    )
                    .await
                {
                    Ok(result) => result,
                    Err(error) => ToolResult {
                        tool_name,
                        success: false,
                        content: String::new(),
                        error: Some(error.to_string()),
                        metadata: serde_json::json!({ "skill_key": skill_key }),
                    },
                };
                step_results.push(result.clone());
                results.push(result);
            }

            loop_messages.push(skill::build_tool_result_message(step_results));
        }

        Ok(results)
    }

    async fn run_agentic_skill_loop(
        &self,
        context: &Context,
        session_id: Id,
        user: &UserContext,
        skill_key: &str,
        tools: &[SkillToolDefinition],
        messages: &[ModelMessage],
        user_query: &str,
        attachment_ids: &[Id],
        progress_sink: &mut Option<&mut dyn ModelChunkSink>,
    ) -> Result<Vec<ToolResult>> {
        let progress = progress_sink.take();
        let mut runtime = AgenticSkillRuntime {
            engine: self,
            context,
            session_id,
            user,
            skill_key,
            attachment_ids,
            progress_sink: progress,
        };
        let result =
            run_agentic_skill_loop(&mut runtime, skill_key, tools, messages, user_query).await;
        *progress_sink = runtime.progress_sink;
        result
    }
    async fn run_chat_turn_inner(
        &self,
        context: &Context,
        input: ChatTurnInput,
        mut stream_sink: Option<&mut dyn ModelChunkSink>,
    ) -> Result<ChatTurnResult> {
        let total_started_at = Instant::now();
        if input.user_message.trim().is_empty() && input.attachment_ids.is_empty() {
            return Unexpected!("user_message 和 attachment_ids 不能同时为空");
        }

        let session_id = input.session_id;
        let user_query = input.user_message.trim().to_string();
        let user_message_content = if user_query.is_empty() {
            "请结合我本轮上传的附件继续分析。".to_string()
        } else {
            input.user_message
        };
        let memory_window_config = self.supply.memory_window_config().await?;
        let short_term_max_messages = memory_window_config.short_term_max_messages.max(2);
        let summary_buffer_max_messages = memory_window_config.summary_buffer_max_messages.max(2);
        let has_current_attachments = !input.attachment_ids.is_empty();
        let limit_historical_context =
            should_limit_historical_context(&user_query, has_current_attachments);
        let skip_long_term_recall =
            should_skip_long_term_recall(&user_query, has_current_attachments);

        let mut messages = Vec::new();
        let mut context_profile = ChatTurnContextProfile::default();
        if let Some(system_prompt) = input.system_prompt.clone() {
            if !system_prompt.trim().is_empty() {
                context_profile.system_prompt_chars = text_len(&system_prompt);
                messages.push(ModelMessage {
                    role: ModelRole::System,
                    parts: vec![ModelContentPart::text(system_prompt)],
                });
            }
        }
        let rolling_summary = if limit_historical_context {
            None
        } else {
            self.supply
                .load_rolling_summary(context, session_id)
                .await?
        };
        context_profile.rolling_summary_chars =
            rolling_summary.as_deref().map(text_len).unwrap_or_default();
        if let Some(summary_message) = build_rolling_summary_message(rolling_summary.as_deref()) {
            messages.push(summary_message);
        }

        let summary_buffer_messages = if limit_historical_context {
            Vec::new()
        } else {
            self.supply
                .load_summary_buffer_messages(context, session_id)
                .await?
        };
        context_profile.summary_buffer_messages = summary_buffer_messages.len();
        context_profile.summary_buffer_chars = message_chars(&summary_buffer_messages);

        let short_term_messages = if limit_historical_context {
            Vec::new()
        } else {
            self.supply.load_short_term_messages(session_id).await?
        };
        context_profile.short_term_messages = short_term_messages.len();
        context_profile.short_term_chars = message_chars(&short_term_messages);

        let is_delivery_request =
            !has_current_attachments && is_attachment_delivery_request(&user_query);
        let attachment_delivery_items = if is_delivery_request {
            self.supply
                .search_attachment_delivery_items(context, session_id, user_query.clone(), 3)
                .await?
        } else {
            Vec::new()
        };
        let selected_skill_key = input
            .skill_key
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToString::to_string);
        if let Some(capability_manifest_message) = capability::build_manifest_message(&[
            web_search::descriptor(input.enable_web_search.unwrap_or(false)),
            skill::descriptor(selected_skill_key.is_some()),
        ]) {
            messages.push(capability_manifest_message);
        }
        if let Some(skill_prompt) = self
            .supply
            .load_skill_prompt(context, input.user.clone(), selected_skill_key.clone())
            .await?
        {
            messages.push(ModelMessage::text(ModelRole::System, skill_prompt));
        }
        let skill_tools = self
            .supply
            .load_skill_tools(context, input.user.clone(), selected_skill_key.clone())
            .await?;
        if !skill_tools.is_empty() {
            messages.push(ModelMessage::text(
                ModelRole::System,
                format!(
                    "当前 Skill 提供以下可执行工具。执行 Skill 步骤时，涉及 API、查询、实时数据或外部数据的步骤必须先调用对应工具，再基于工具结果回答。\n\n{}",
                    skill::format_tools_for_context(&skill_tools)
                ),
            ));
        }
        let skill_creation_needs_research = selected_skill_key
            .as_deref()
            .is_some_and(|skill_key| skill_key.trim().eq_ignore_ascii_case("skill-creator"));
        messages.push(build_current_time_message());
        let (web_search_query, web_search_output) = self
            .run_web_search_capability(
                context,
                input.enable_web_search.unwrap_or(false) || skill_creation_needs_research,
                &user_query,
                &short_term_messages,
                &summary_buffer_messages,
                rolling_summary.as_deref(),
            )
            .await?;
        context_profile.web_search_items = web_search_output.sources.len();
        context_profile.web_search_chars = web_search_output.source_chars;
        messages.extend(web_search_output.messages.clone());
        if input.enable_web_search.unwrap_or(false) && !web_search_output.sources.is_empty() {
            messages.push(ModelMessage::text(
                ModelRole::System,
                format!(
                    "本轮已开启联网搜索并获得了搜索结果。搜索查询句为：{}。请只在搜索结果与用户问题的主题、地点、日期或对象直接匹配时使用这些结果；若结果不匹配或没有明确答案，请说明信息不足，不要根据历史上下文、用户纠正、常识或概率推断事实。不要回答“没有联网权限”或“无法访问实时信息”，除非搜索结果为空或确实没有相关内容。",
                    web_search_query
                ),
            ));
        }
        if skill_creation_needs_research && !web_search_output.sources.is_empty() {
            messages.push(ModelMessage::text(
                ModelRole::System,
                format!(
                    "当前正在创建 Skill，系统已自动进行了联网搜索辅助 API/参数调研。搜索查询句为：{}。创建 Skill 时必须优先依据搜索结果判断 API 是否真实可用、参数名/参数值格式、认证要求、返回格式和错误边界；如果搜索结果不足以确认 API，请创建需要用户配置 API 文档/Key 或明确说明待验证的 Skill，不要凭空编造接口。Skill 执行层只能调用自身声明的 API/脚本，不能做本地兜底或替代接口。",
                    web_search_query
                ),
            ));
        }
        let markdown_guidance_message = build_markdown_output_guidance_message();
        context_profile.markdown_guidance_chars =
            text_len(&markdown_guidance_message.text_content());
        messages.push(markdown_guidance_message);
        if let Some(simple_meta_response_guidance) =
            build_simple_meta_response_guidance_message(&user_query)
        {
            messages.push(simple_meta_response_guidance);
        }
        messages.extend(summary_buffer_messages.clone());

        if let Some(attachment_delivery_message) =
            build_attachment_delivery_message(&attachment_delivery_items)
        {
            messages.push(attachment_delivery_message);
        }

        let attachment_parts = self
            .supply
            .load_attachment_context_items(context, session_id, input.attachment_ids.clone())
            .await?;
        context_profile.attachment_parts = attachment_parts.len();
        context_profile.attachment_chars = attachment_parts
            .iter()
            .map(ModelContentPart::as_text)
            .map(|content| text_len(&content))
            .sum();
        if let Some(attachment_focus_message) =
            build_current_attachment_focus_message(&attachment_parts)
        {
            messages.push(attachment_focus_message);
        }

        messages.extend(short_term_messages.clone());

        let long_term_memories = if user_query.is_empty()
            || skip_long_term_recall
            || !query_explicitly_needs_long_term_memory(&user_query)
        {
            Vec::new()
        } else {
            let recalls = self
                .supply
                .search_long_term_memories(context, session_id, user_query.clone(), 3)
                .await?;
            self.supply
                .record_long_term_recalls(context, session_id, user_query.clone(), recalls.clone())
                .await?;
            recalls
        };
        context_profile.long_term_memory_items = long_term_memories.len();
        context_profile.long_term_memory_chars = long_term_memories
            .iter()
            .map(|recall| text_len(&recall.content))
            .sum();
        if let Some(memory_message) = build_long_term_memory_message(&long_term_memories) {
            messages.push(memory_message);
        }

        let knowledge_recalls = if user_query.is_empty()
            || input.knowledge_base_ids.is_empty()
            || skip_long_term_recall
            || is_simple_meta_query(&user_query)
        {
            Vec::new()
        } else {
            self.supply
                .search_knowledge(
                    context,
                    input.user.clone(),
                    input.knowledge_base_ids.clone(),
                    user_query.clone(),
                    KNOWLEDGE_RECALL_LIMIT,
                )
                .await
                .unwrap_or_default()
        };
        context_profile.knowledge_items = knowledge_recalls.len();
        context_profile.knowledge_chars = knowledge_recalls
            .iter()
            .map(|item| text_len(&item.content))
            .sum();
        let knowledge_sources = knowledge_sources_from_recalls(&knowledge_recalls);
        if let Some(knowledge_message) = build_knowledge_context_message(&knowledge_recalls) {
            messages.push(knowledge_message);
            messages.push(ModelMessage::text(
                ModelRole::System,
                "当前轮已加载用户知识库内容。若知识库内容与模型常识、历史记忆或联网搜索结果冲突，请优先依据知识库内容作答；如果知识库内容没有明确答案，再说明信息不足，不要自行补全或猜测。".to_string(),
            ));
        }

        let mut user_parts = vec![ModelContentPart::text(user_message_content)];
        user_parts.extend(attachment_parts);
        let user_message = ModelMessage::with_parts(ModelRole::User, user_parts);
        context_profile.current_user_message_chars = text_len(&user_message.text_content());
        messages.push(user_message.clone());

        let agentic_skill_loop = selected_skill_key
            .as_deref()
            .is_some_and(|skill_key| should_use_agentic_skill_loop(skill_key, &skill_tools));
        let skill_tool_results = if let Some(skill_key) = selected_skill_key.as_deref() {
            if agentic_skill_loop {
                self.run_agentic_skill_loop(
                    context,
                    session_id,
                    &input.user,
                    skill_key,
                    &skill_tools,
                    &messages,
                    &user_query,
                    &input.attachment_ids,
                    &mut stream_sink,
                )
                .await?
            } else {
                self.run_skill_tool_calls(
                    context,
                    session_id,
                    &input.user,
                    skill_key,
                    &skill_tools,
                    &messages,
                    &user_query,
                    &input.attachment_ids,
                )
                .await?
            }
        } else {
            Vec::new()
        };
        let skill_tool_failure_reply = if agentic_skill_loop {
            if has_successful_skill_registration(&skill_tool_results) {
                None
            } else {
                Some(build_agentic_skill_incomplete_reply(&skill_tool_results))
            }
        } else {
            build_skill_tool_failure_reply(&skill_tool_results)
        };
        if !skill_tool_results.is_empty() {
            let skill_tool_failed = skill_tool_results.iter().any(|result| !result.success);
            messages.push(skill::build_tool_result_message(skill_tool_results));
            messages.push(ModelMessage::text(
                ModelRole::System,
                if agentic_skill_loop {
                    "本轮已执行 Agentic Skill 创建工具调用。只有工具结果中真实出现 `register-skill` 成功时，最终回答才能说 Skill 已创建、已保存、已注册或已启用；否则必须明确说明创建尚未完成。不要使用“模拟执行”“假设已注册”等措辞，不要泄露任何密钥值。"
                } else if skill_tool_failed {
                    "本轮已执行当前 Skill 的工具调用，但至少有一个工具失败。最终回答必须严格依据工具结果；如果工具失败或结果不足，请明确说明失败原因或信息不足，不要用常识、系统时间、历史记忆或概率推断去补一个看似正确的答案。"
                } else {
                    "本轮已执行当前 Skill 的工具调用。最终回答必须优先依据工具结果；如果结果不足，请明确说明信息不足，不要用常识猜测工具本应返回的数据。"
                },
            ));
        }
        if selected_skill_key.is_some() {
            messages.push(ModelMessage::text(
                ModelRole::System,
                "工具调用只能由系统内部执行。最终回答中不要输出 `<tool_call>`、`</tool_call>`、`tool_calls` JSON、函数调用 JSON 或“正在执行”但没有结果的占位文本；如果需要工具结果，请只基于本轮已经返回的真实工具结果回答，未执行成功则说明没有取得结果。",
            ));
        }

        context_profile.total_messages = messages.len();
        context_profile.total_chars = message_chars(&messages);

        let context_prepare_ms = duration_to_millis(total_started_at.elapsed());
        let mut model_first_chunk_ms = None;
        let mut model_total_ms = 0;
        let (reply, provider, model, usage) = if let Some(delivery_reply) =
            build_attachment_delivery_reply(is_delivery_request, &attachment_delivery_items)
        {
            if let Some(sink) = stream_sink {
                sink.push_text(&delivery_reply)?;
            }
            (
                delivery_reply,
                "system".to_string(),
                "attachment-delivery".to_string(),
                ModelUsage::default(),
            )
        } else if let Some(skill_tool_failure_reply) = skill_tool_failure_reply {
            if let Some(sink) = stream_sink {
                sink.push_text(&skill_tool_failure_reply)?;
            }
            (
                skill_tool_failure_reply,
                "system".to_string(),
                "skill-tool-failure".to_string(),
                ModelUsage::default(),
            )
        } else {
            let model_started_at = Instant::now();
            let (response, first_emit_ms) = match stream_sink {
                Some(sink) => {
                    let mut timing_sink = TimingChunkSink::new(sink, model_started_at);
                    let response = self
                        .supply
                        .chat_completion_stream(
                            ModelCompletionInput {
                                messages,
                                enable_thinking: input.enable_thinking,
                            },
                            &mut timing_sink,
                        )
                        .await?;
                    (response, timing_sink.first_emit_ms)
                }
                None => {
                    let response = self
                        .supply
                        .chat_completion(ModelCompletionInput {
                            messages,
                            enable_thinking: input.enable_thinking,
                        })
                        .await?;
                    (response, None)
                }
            };
            model_total_ms = duration_to_millis(model_started_at.elapsed());
            model_first_chunk_ms = first_emit_ms;
            (
                align_reply_with_attachment_delivery(
                    response.message.text_content(),
                    &attachment_delivery_items,
                ),
                response.provider,
                response.model,
                response.usage,
            )
        };
        let reply = normalize_markdown(&reply);

        let turn_messages = vec![
            user_message.clone(),
            ModelMessage::text(ModelRole::Assistant, reply.clone()),
        ];

        let mut new_short_term_messages = short_term_messages;
        let mut new_summary_buffer_messages = summary_buffer_messages;
        new_short_term_messages.extend(turn_messages.clone());
        while new_short_term_messages.len() > short_term_max_messages {
            let overflow_turn = drain_oldest_turn(&mut new_short_term_messages);
            if overflow_turn.is_empty() {
                break;
            }
            new_summary_buffer_messages.extend(overflow_turn);
        }

        let postprocess_started_at = Instant::now();

        self.supply
            .store_short_term_messages(session_id, new_short_term_messages)
            .await?;

        let mut summary_compress_ms = 0;
        if new_summary_buffer_messages.len() >= summary_buffer_max_messages {
            let summary_compress_started_at = Instant::now();
            let compressed_summary = self
                .supply
                .compress_summary(
                    session_id,
                    rolling_summary,
                    new_summary_buffer_messages.clone(),
                )
                .await?;
            summary_compress_ms = duration_to_millis(summary_compress_started_at.elapsed());
            if !compressed_summary.trim().is_empty() {
                self.supply
                    .store_rolling_summary(context, session_id, compressed_summary)
                    .await?;
            }
            self.supply
                .store_summary_buffer_messages(context, session_id, Vec::new())
                .await?;
        } else {
            self.supply
                .store_summary_buffer_messages(context, session_id, new_summary_buffer_messages)
                .await?;
        }

        self.supply
            .schedule_long_term_message_persist(context, session_id, turn_messages)
            .await?;

        let postprocess_ms = duration_to_millis(postprocess_started_at.elapsed());
        let total_ms = duration_to_millis(total_started_at.elapsed());

        Ok(ChatTurnResult {
            session_id,
            reply,
            provider,
            model,
            usage,
            timings: ChatTurnTimings {
                context_prepare_ms,
                model_first_chunk_ms,
                model_total_ms,
                summary_compress_ms,
                postprocess_ms,
                total_ms,
            },
            context_profile,
            attachments: attachment_delivery_items,
            web_sources: web_search_output.sources,
            knowledge_sources,
        })
    }

    pub async fn run_chat_turn(
        &self,
        context: &Context,
        input: ChatTurnInput,
    ) -> Result<ChatTurnResult> {
        self.run_chat_turn_inner(context, input, None).await
    }

    pub async fn run_chat_turn_stream(
        &self,
        context: &Context,
        input: ChatTurnInput,
        sink: &mut dyn ModelChunkSink,
    ) -> Result<ChatTurnResult> {
        self.run_chat_turn_inner(context, input, Some(sink)).await
    }
}
