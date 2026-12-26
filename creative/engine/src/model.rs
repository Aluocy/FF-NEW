use super::*;

#[derive(Debug, Clone)]
pub enum ModelRole {
    System,
    User,
    Assistant,
}

#[derive(Debug, Clone)]
pub enum ModelContentPart {
    Text {
        text: String,
    },
    Image {
        attachment_id: Id,
        name: String,
        mime_type: String,
        extracted_text: Option<String>,
        data_url: Option<String>,
    },
    Audio {
        attachment_id: Id,
        name: String,
        mime_type: String,
        extracted_text: Option<String>,
        data_url: Option<String>,
    },
    Video {
        attachment_id: Id,
        name: String,
        mime_type: String,
        extracted_text: Option<String>,
        data_url: Option<String>,
    },
    File {
        attachment_id: Id,
        name: String,
        mime_type: String,
        extracted_text: Option<String>,
        data_url: Option<String>,
    },
}

impl ModelContentPart {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text { text: text.into() }
    }

    pub fn from_attachment(
        attachment_id: Id,
        name: impl Into<String>,
        mime_type: impl Into<String>,
        media_kind: &str,
        extracted_text: Option<String>,
        data_url: Option<String>,
    ) -> Self {
        let name = name.into();
        let mime_type = mime_type.into();
        match media_kind.trim().to_ascii_lowercase().as_str() {
            "image" => Self::Image {
                attachment_id,
                name,
                mime_type,
                extracted_text,
                data_url,
            },
            "audio" => Self::Audio {
                attachment_id,
                name,
                mime_type,
                extracted_text,
                data_url,
            },
            "video" => Self::Video {
                attachment_id,
                name,
                mime_type,
                extracted_text,
                data_url,
            },
            _ => Self::File {
                attachment_id,
                name,
                mime_type,
                extracted_text,
                data_url,
            },
        }
    }

    pub fn as_text(&self) -> String {
        match self {
            Self::Text { text } => text.trim().to_string(),
            Self::Image {
                attachment_id,
                name,
                mime_type,
                extracted_text,
                data_url: _,
            } => format_attachment_part(
                "图片",
                *attachment_id,
                name,
                mime_type,
                extracted_text.as_deref(),
            ),
            Self::Audio {
                attachment_id,
                name,
                mime_type,
                extracted_text,
                data_url: _,
            } => format_attachment_part(
                "音频",
                *attachment_id,
                name,
                mime_type,
                extracted_text.as_deref(),
            ),
            Self::Video {
                attachment_id,
                name,
                mime_type,
                extracted_text,
                data_url: _,
            } => format_attachment_part(
                "视频",
                *attachment_id,
                name,
                mime_type,
                extracted_text.as_deref(),
            ),
            Self::File {
                attachment_id,
                name,
                mime_type,
                extracted_text,
                data_url: _,
            } => format_attachment_part(
                "文件",
                *attachment_id,
                name,
                mime_type,
                extracted_text.as_deref(),
            ),
        }
    }
}

fn format_attachment_part(
    label: &str,
    attachment_id: Id,
    name: &str,
    mime_type: &str,
    extracted_text: Option<&str>,
) -> String {
    let mut content = format!("{}附件#{}：{}", label, attachment_id, name.trim());

    if !mime_type.trim().is_empty() {
        content.push_str(" (");
        content.push_str(mime_type.trim());
        content.push(')');
    }

    if let Some(extracted_text) = extracted_text {
        let extracted_text = extracted_text.trim();
        if !extracted_text.is_empty() {
            content.push_str("\n提取内容：");
            content.push_str(extracted_text);
        }
    }

    content
}

#[derive(Debug, Clone)]
pub struct ModelMessage {
    pub role: ModelRole,
    pub parts: Vec<ModelContentPart>,
}

impl ModelMessage {
    pub fn text(role: ModelRole, content: impl Into<String>) -> Self {
        Self {
            role,
            parts: vec![ModelContentPart::text(content)],
        }
    }

    pub fn with_parts(role: ModelRole, parts: Vec<ModelContentPart>) -> Self {
        Self { role, parts }
    }

    pub fn text_content(&self) -> String {
        self.parts
            .iter()
            .map(ModelContentPart::as_text)
            .filter(|content| !content.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn is_empty(&self) -> bool {
        self.parts
            .iter()
            .all(|part| part.as_text().trim().is_empty())
    }
}

#[derive(Debug, Clone)]
pub struct ModelCompletionInput {
    pub messages: Vec<ModelMessage>,
    pub enable_thinking: Option<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct ModelUsage {
    pub input_tokens: Option<u32>,
    pub output_tokens: Option<u32>,
    pub total_tokens: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct ModelCompletionResult {
    pub message: ModelMessage,
    pub provider: String,
    pub model: String,
    pub usage: ModelUsage,
}

pub trait ModelChunkSink: Send {
    fn push_text(&mut self, text: &str) -> Result<()>;

    fn push_reasoning(&mut self, _text: &str) -> Result<()> {
        Ok(())
    }
}

pub struct NoopModelChunkSink;

impl ModelChunkSink for NoopModelChunkSink {
    fn push_text(&mut self, _text: &str) -> Result<()> {
        Ok(())
    }
}

#[engine]
pub trait Supply {
    async fn chat_completion(&self, input: ModelCompletionInput) -> Result<ModelCompletionResult>;

    async fn chat_completion_stream(
        &self,
        input: ModelCompletionInput,
        sink: &mut dyn ModelChunkSink,
    ) -> Result<ModelCompletionResult>;
}

impl Engine {
    pub async fn chat_completion(
        &self,
        input: ModelCompletionInput,
    ) -> Result<ModelCompletionResult> {
        if input.messages.is_empty() {
            return Unexpected!("messages 不能为空");
        }

        self.supply.chat_completion(input).await
    }

    pub async fn chat_completion_stream(
        &self,
        input: ModelCompletionInput,
        sink: &mut dyn ModelChunkSink,
    ) -> Result<ModelCompletionResult> {
        if input.messages.is_empty() {
            return Unexpected!("messages 不能为空");
        }

        self.supply.chat_completion_stream(input, sink).await
    }
}
