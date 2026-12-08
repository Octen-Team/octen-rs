//! The Search Agent API: tasks that answer a question with cited sources.

use bytes::Bytes;
use serde::{Deserialize, Serialize};

use crate::client::Params;
use crate::error::Error;
use crate::types::{response_struct, string_enum};

string_enum! {
    /// Who wrote a message.
    SearchAgentRole { System = "system", User = "user", Assistant = "assistant" }
}

string_enum! {
    /// How much a task searches: `auto` (the API default, billed by actual usage), or `low`,
    /// `medium` and `high`, with more search depth, cost and time in that order.
    SearchAgentTier { Auto = "auto", Low = "low", Medium = "medium", High = "high" }
}

string_enum! {
    /// The type of a content block.
    SearchAgentContentType { Text = "text" }
}

/// A text block of a message's content.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchAgentTextContentBlock {
    /// Always `text`.
    pub r#type: SearchAgentContentType,
    /// The text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl SearchAgentTextContentBlock {
    /// A text block with this text.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            r#type: SearchAgentContentType::Text,
            text: Some(text.into()),
        }
    }
}

/// A message's content: a string, or text blocks.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum SearchAgentContent {
    /// Plain text.
    Text(String),
    /// Text blocks.
    Blocks(Vec<SearchAgentTextContentBlock>),
}

impl From<&str> for SearchAgentContent {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for SearchAgentContent {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<Vec<SearchAgentTextContentBlock>> for SearchAgentContent {
    fn from(blocks: Vec<SearchAgentTextContentBlock>) -> Self {
        Self::Blocks(blocks)
    }
}

/// A message of the conversation.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchAgentMessage {
    /// Who wrote it.
    pub role: SearchAgentRole,
    /// What it says.
    pub content: SearchAgentContent,
}

impl SearchAgentMessage {
    /// A message from this role with this content (a string or text blocks).
    pub fn new(role: SearchAgentRole, content: impl Into<SearchAgentContent>) -> Self {
        Self {
            role,
            content: content.into(),
        }
    }
}

/// The form of the answer: Markdown text (the default), or JSON that matches a schema.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum SearchAgentResponseFormat {
    /// A Markdown answer.
    Text,
    /// A JSON answer matching `schema`, whose top-level `type` must be `object`.
    JsonSchema {
        /// The JSON Schema of the answer.
        schema: serde_json::Map<String, serde_json::Value>,
    },
}

/// The request of `search_agent().create`. Build it with [`SearchAgentCreateParams::new`] and set
/// the other fields with `..`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SearchAgentCreateParams {
    /// The conversation, at least one message.
    pub messages: Vec<SearchAgentMessage>,
    /// A previous task, to ask a follow-up in the same conversation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_task_id: Option<String>,
    /// How much the task searches; the API default is `auto`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<SearchAgentTier>,
    /// The form of the answer; the API default is Markdown text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_format: Option<SearchAgentResponseFormat>,
}

impl SearchAgentCreateParams {
    /// A request with these messages and every other field unset.
    pub fn new(messages: Vec<SearchAgentMessage>) -> Self {
        Self {
            messages,
            ..Default::default()
        }
    }
}

impl Params for SearchAgentCreateParams {
    fn validate(&self) -> Result<(), Error> {
        if self.messages.is_empty() {
            return Err(Error::validation(
                "messages",
                "messages must be a non-empty array.",
            ));
        }
        if let Some(SearchAgentResponseFormat::JsonSchema { schema }) = &self.response_format {
            if schema.get("type").and_then(serde_json::Value::as_str) != Some("object") {
                return Err(Error::validation(
                    "response_format.schema",
                    "json_schema needs a schema whose top-level type is \"object\".",
                ));
            }
        }
        Ok(())
    }
}

/// The raw body, shown by size only.
#[derive(Clone, Default, PartialEq)]
struct RawBody(Bytes);

impl std::fmt::Debug for RawBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{} bytes>", self.0.len())
    }
}

/// The task as `create` returns it: queued. Read it with `get` until `status` is `succeeded`,
/// `failed` or `cancelled`. Enum values are strings, so values added later still decode.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[non_exhaustive]
pub struct SearchAgentResponse {
    /// The request ID; include it when contacting support.
    #[serde(default)]
    pub request_id: String,
    /// The task id, for `get` and `previous_task_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// The tier the task runs at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    /// `queued`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Creation time in Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<i64>,
    #[serde(skip)]
    raw: RawBody,
}

/// A task as `get` returns it. Enum values are strings, so values added later still decode.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[non_exhaustive]
pub struct SearchAgentTask {
    /// The request ID; include it when contacting support.
    #[serde(default)]
    pub request_id: String,
    /// The task id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// The tier the task runs at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    /// `queued`, `running`, `succeeded`, `failed` or `cancelled`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// The task this one follows up, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_task_id: Option<String>,
    /// Why the task stopped; unset while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_reason: Option<String>,
    /// The answer, once the task has succeeded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choices: Option<Vec<SearchAgentChoice>>,
    /// What went wrong, when the task failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<SearchAgentError>,
    /// Creation time in Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<i64>,
    /// Completion time in Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<i64>,
    /// Latency, billed tier and cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<SearchAgentMeta>,
    #[serde(skip)]
    raw: RawBody,
}

macro_rules! raw_json {
    ($($name:ident),+) => {$(
        impl $name {
            /// The response body exactly as received, including fields this SDK does not model.
            pub fn raw_json(&self) -> &[u8] {
                &self.raw.0
            }

            pub(crate) fn with_raw(mut self, raw: Bytes, header_id: Option<String>) -> Self {
                // The body carries the request ID as a rule; the header is the fallback
                if self.request_id.is_empty() {
                    self.request_id = header_id.unwrap_or_default();
                }
                self.raw = RawBody(raw);
                self
            }
        }
    )+};
}
raw_json!(SearchAgentResponse, SearchAgentTask);

response_struct! {
    /// One answer.
    SearchAgentChoice {
        /// The answer message.
        message: SearchAgentAnswer,
    }
}

response_struct! {
    /// The answer: Markdown, or JSON text for a `json_schema` request.
    SearchAgentAnswer {
        /// `assistant`.
        role: String,
        /// The answer.
        content: String,
        /// The sources cited in `content`.
        annotations: Vec<SearchAgentAnnotation>,
    }
}

response_struct! {
    /// A citation in the answer.
    SearchAgentAnnotation {
        /// `url_citation`.
        r#type: String,
        /// The cited source.
        url_citation: SearchAgentUrlCitation,
    }
}

response_struct! {
    /// A cited source and where `content` cites it.
    SearchAgentUrlCitation {
        /// The source URL.
        url: String,
        /// The source title.
        title: String,
        /// Where the citation starts in `content`.
        start_index: i64,
        /// Where the citation ends in `content`.
        end_index: i64,
    }
}

response_struct! {
    /// Why a task failed.
    SearchAgentError {
        /// Such as `AGENT_TIMEOUT` or `AGENT_FAILED`.
        code: String,
        /// What happened.
        message: String,
    }
}

response_struct! {
    /// Latency, billed tier and cost of a task.
    SearchAgentMeta {
        /// Milliseconds.
        latency: i64,
        /// The tier billed.
        billed_tier: String,
        /// The cost in USD.
        cost: f64,
    }
}
