use crate::capability::{CapabilityDescriptor, CapabilityOutput};
use crate::model::{ModelMessage, ModelRole};

pub type WebSearchOutput = CapabilityOutput<WebSearchResultItem>;

#[derive(Debug, Clone)]
pub struct WebSearchResultItem {
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub summary: Option<String>,
    pub source: Option<String>,
    pub published_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct WebSearchContext<'a> {
    pub current_date: String,
    pub user_query: &'a str,
    pub rolling_summary: Option<&'a str>,
    pub summary_buffer_messages: &'a [ModelMessage],
    pub short_term_messages: &'a [ModelMessage],
}

pub fn descriptor(enabled: bool) -> CapabilityDescriptor {
    CapabilityDescriptor {
        key: "web_search",
        name: "联网搜索",
        description: "查询新闻、天气、赛事、政策、价格等实时网页信息。",
        enabled,
    }
}

fn model_role_label(role: &ModelRole) -> &'static str {
    match role {
        ModelRole::System => "System",
        ModelRole::User => "User",
        ModelRole::Assistant => "Assistant",
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }

    let mut truncated = value.chars().take(max_chars).collect::<String>();
    truncated.push('…');
    truncated
}

fn text_len(value: &str) -> usize {
    value.trim().chars().count()
}

fn format_search_rewrite_messages(messages: &[ModelMessage], limit: usize) -> String {
    let content = messages
        .iter()
        .rev()
        .take(limit)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .filter_map(|message| {
            let text = message.text_content();
            let text = text.trim();
            if text.is_empty() {
                return None;
            }

            Some(format!(
                "{}：{}",
                model_role_label(&message.role),
                truncate_chars(text, 300)
            ))
        })
        .collect::<Vec<_>>()
        .join("\n");

    if content.trim().is_empty() {
        "无".to_string()
    } else {
        content
    }
}

pub fn build_rewrite_prompt(input: WebSearchContext<'_>) -> String {
    format!(
        "请把当前用户问题改写成适合搜索引擎使用的独立中文查询句。\n\
要求：\n\
- 只输出一条搜索查询句，不要解释。\n\
- 如果当前问题已经完整，尽量保持原意。\n\
- 历史上下文只用于当前问题明显是追问、省略句或代词句时补全主题、地点、时间和对象，例如“杭州呢”“那明天呢”“这个价格呢”。\n\
- 如果当前问题已经切换主题，或历史上下文与当前问题主题不一致，必须忽略历史上下文，不要继承上一轮的地点、球队、人物或事件。\n\
- 如果当前问题缺少必要条件且历史上下文无法同主题补全，不要从无关历史中补条件，保持用户原问题或改写成更通用的查询。\n\
- 如果涉及今天、昨天、明天、当前、最新、刚刚等相对时间，请根据当前系统日期自行换算为明确日期。\n\
- 如果询问体育赛程，请优先包含赛事名称、日期、赛程/比赛、北京时间等关键词。\n\
- 不要编造历史上下文中没有的新约束。\n\
- 查询句不超过 60 个中文字符。\n\n\
当前系统日期：{}\n\n\
滚动摘要：\n{}\n\n\
较早上下文：\n{}\n\n\
最近对话：\n{}\n\n\
当前用户问题：{}",
        input.current_date,
        input.rolling_summary.unwrap_or("无"),
        format_search_rewrite_messages(input.summary_buffer_messages, 4),
        format_search_rewrite_messages(input.short_term_messages, 6),
        input.user_query,
    )
}

pub fn normalize_query_text(raw: &str, fallback: &str) -> String {
    let mut text = raw.trim().to_string();
    if text.starts_with("```") {
        text = text
            .lines()
            .filter(|line| !line.trim().starts_with("```"))
            .collect::<Vec<_>>()
            .join("\n");
    }

    let mut query = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .trim_start_matches("- ")
        .trim_start_matches("* ")
        .trim_start_matches("+ ")
        .trim_matches('"')
        .trim_matches('\'')
        .trim_matches('“')
        .trim_matches('”')
        .trim()
        .to_string();

    for prefix in [
        "搜索查询句：",
        "搜索查询：",
        "查询句：",
        "搜索词：",
        "Query:",
        "query:",
    ] {
        if let Some(stripped) = query.strip_prefix(prefix) {
            query = stripped.trim().to_string();
            break;
        }
    }

    query = query
        .trim_matches('"')
        .trim_matches('\'')
        .trim_matches('“')
        .trim_matches('”')
        .trim()
        .to_string();

    if query.is_empty() {
        fallback.trim().to_string()
    } else {
        truncate_chars(&query, 80)
    }
}

pub fn build_context_message(
    user_query: &str,
    search_query: &str,
    items: &[WebSearchResultItem],
) -> Option<ModelMessage> {
    if items.is_empty() {
        return None;
    }

    let mut content = format!(
        "以下是联网搜索得到的外部网页信息。\n\
用户原问题：{}\n\
实际搜索查询句：{}\n\
使用规则：\n\
- 回答前必须核对搜索结果是否与用户原问题的主题、地点、日期或对象直接匹配。\n\
- 如果搜索结果日期、地点、对象或赛事不匹配，只能说明搜索结果不匹配或信息不足，不能把不匹配结果当成答案依据。\n\
- 对赛程、天气、政策、价格、新闻等时效性问题，不要根据常识、赛程规律或用户暗示推断事实，必须以搜索结果中明确出现的信息为准。\n\
- 如果搜索结果之间存在冲突，请说明不确定性。引用事实时尽量带上来源标题或链接，不要编造搜索结果中没有的信息。\n\n\
搜索结果：",
        user_query.trim(),
        search_query.trim(),
    );

    for (index, item) in items.iter().enumerate() {
        let title = item.title.trim();
        let url = item.url.trim();
        if title.is_empty() && url.is_empty() {
            continue;
        }

        content.push_str("\n\n");
        content.push_str(&(index + 1).to_string());
        content.push_str(". ");
        content.push_str(if title.is_empty() {
            "未命名网页"
        } else {
            title
        });
        if !url.is_empty() {
            content.push_str("\n链接：");
            content.push_str(url);
        }
        if let Some(source) = item
            .source
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            content.push_str("\n来源：");
            content.push_str(source);
        }
        if let Some(published_at) = item
            .published_at
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            content.push_str("\n时间：");
            content.push_str(published_at);
        }
        let summary = item
            .summary
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| item.snippet.trim());
        if !summary.is_empty() {
            content.push_str("\n摘要：");
            content.push_str(summary);
        }
    }

    Some(ModelMessage::text(ModelRole::System, content))
}

pub fn output(
    user_query: &str,
    search_query: &str,
    items: Vec<WebSearchResultItem>,
) -> WebSearchOutput {
    let source_chars = items
        .iter()
        .map(|item| {
            text_len(&item.title)
                + text_len(&item.url)
                + text_len(&item.snippet)
                + item.summary.as_deref().map(text_len).unwrap_or_default()
        })
        .sum();
    let messages = build_context_message(user_query, search_query, &items)
        .into_iter()
        .collect();

    WebSearchOutput {
        messages,
        sources: items,
        source_chars,
    }
}
