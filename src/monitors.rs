//! The Monitor API: monitors that watch a search topic or web pages on a schedule.

use std::collections::BTreeMap;

use serde::{Serialize, Serializer};

use crate::client::Params;
use crate::error::Error;
use crate::types::{response_struct, string_enum, FullContentOptions, HighlightOptions, Response};

const MAX_URLS: usize = 10;
const MAX_URL_BYTES: usize = 2048;
const MAX_QUERY: usize = 500;
const MAX_NAME: usize = 256;
const MAX_CONDITION: usize = 1000;
const MAX_FIELDS: usize = 20;
const MAX_FIELD_NAME: usize = 64;
const MAX_FIELD_DESC: usize = 500;
const MAX_METADATA: usize = 8;
const MAX_METADATA_KEY: usize = 16;
const MAX_METADATA_VALUE: usize = 512;
const MAX_EMAILS: usize = 5;

/// A field of an update request with three states: [`Patch::Unchanged`] (the default) is not sent,
/// [`Patch::Null`] sends `null` to clear the field, and [`Patch::Set`] sends the value.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Patch<T> {
    /// Leave the field as it is.
    #[default]
    Unchanged,
    /// Clear the field (a topic field goes back to its default).
    Null,
    /// Set the field to this value.
    Set(T),
}

impl<T> Patch<T> {
    /// Whether the field is left out of the request.
    pub fn is_unchanged(&self) -> bool {
        matches!(self, Patch::Unchanged)
    }

    fn value(&self) -> Option<&T> {
        match self {
            Patch::Set(v) => Some(v),
            _ => None,
        }
    }
}

impl<T: Serialize> Serialize for Patch<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Patch::Set(v) => v.serialize(serializer),
            // An unchanged field is skipped by the struct holding it.
            Patch::Unchanged | Patch::Null => serializer.serialize_none(),
        }
    }
}

/// A webhook signing secret. Its `Debug` output is masked so it does not end up in logs; read it
/// with [`WebhookSecret::expose`]. It serializes as the full value.
#[derive(Clone, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(transparent)]
pub struct WebhookSecret(String);

impl WebhookSecret {
    /// The secret itself, to store or to pass to [`webhook::verify`](crate::webhook::verify).
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for WebhookSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.0.is_empty() {
            f.write_str("WebhookSecret(\"\")")
        } else {
            f.write_str("WebhookSecret(\"octen_whsec_***\")")
        }
    }
}

string_enum! {
    /// What a monitor watches: new results for a search query, or changes to web pages.
    MonitorType { Topic = "topic", Page = "page" }
}

string_enum! {
    /// Whether a monitor runs on its schedule.
    MonitorStatus { Active = "active", Paused = "paused" }
}

string_enum! {
    /// The type of an output schema field.
    MonitorFieldType { String = "string", Number = "number", Boolean = "boolean" }
}

string_enum! {
    /// The state of a run.
    MonitorRunStatus {
        Queued = "queued", Processing = "processing", Completed = "completed", Skipped = "skipped", Failed = "failed",
    }
}

string_enum! {
    /// The order of runs or events.
    MonitorOrder { TimeDesc = "time_desc", TimeAsc = "time_asc" }
}

/// A field to extract from each result or page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MonitorOutputSchemaField {
    /// The key of the field: letters, digits and underscores.
    pub field_name: String,
    /// The type of the value.
    pub field_type: MonitorFieldType,
    /// What the field holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field_desc: Option<String>,
}

impl MonitorOutputSchemaField {
    /// A field with this name and type and no description.
    pub fn new(field_name: impl Into<String>, field_type: MonitorFieldType) -> Self {
        Self {
            field_name: field_name.into(),
            field_type,
            field_desc: None,
        }
    }
}

/// What a topic monitor searches for.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MonitorTopicOptions {
    /// The search query, at most 500 characters.
    pub query: String,
    /// Only results from these domains.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub include_domains: Vec<String>,
    /// No results from these domains.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exclude_domains: Vec<String>,
    /// The highlights returned with each result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highlight: Option<HighlightOptions>,
    /// The full content returned with each result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_content: Option<FullContentOptions>,
    /// Whether to return images with each result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_images: Option<bool>,
    /// Fields to extract from each result, at most 20.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub output_schema: Vec<MonitorOutputSchemaField>,
}

/// The pages a page monitor watches.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MonitorPageOptions {
    /// 1 to 10 http(s) URLs of at most 2048 bytes.
    pub urls: Vec<String>,
    /// Fields to extract from each page, at most 20.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub output_schema: Vec<MonitorOutputSchemaField>,
}

/// How often a monitor runs: `interval` (such as `1d`) or `cron`, not both.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MonitorSchedule {
    /// The interval between runs, such as `1h` or `1d`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interval: Option<String>,
    /// A cron expression, used instead of `interval`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cron: Option<String>,
    /// The time zone of `cron`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
}

/// The https URL that receives a signed POST after each run with events.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MonitorWebhookParams {
    /// The URL.
    pub url: String,
}

/// The addresses that receive notifications.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MonitorEmailParams {
    /// 1 to 5 addresses.
    pub to: Vec<String>,
}

/// The request of `monitors().create`. Build it with [`MonitorCreateParams::topic`] or
/// [`MonitorCreateParams::page`] and set the other fields with `..`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MonitorCreateParams {
    /// What the monitor watches.
    #[serde(rename = "type")]
    pub kind: MonitorType,
    /// The search, for a topic monitor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic: Option<MonitorTopicOptions>,
    /// The pages, for a page monitor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<MonitorPageOptions>,
    /// A name, at most 256 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What counts as worth notifying, at most 1000 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    /// How often it runs; every hour by default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule: Option<MonitorSchedule>,
    /// Where to POST the events of each run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webhook: Option<MonitorWebhookParams>,
    /// Who gets an email about the events.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<MonitorEmailParams>,
    /// Up to 8 key-value pairs returned with the monitor and its webhook deliveries.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
}

impl MonitorCreateParams {
    /// A topic monitor for this search query, with every other field unset.
    pub fn topic(query: impl Into<String>) -> Self {
        Self::with(
            MonitorType::Topic,
            Some(MonitorTopicOptions {
                query: query.into(),
                ..Default::default()
            }),
            None,
        )
    }

    /// A page monitor for these URLs, with every other field unset.
    pub fn page<I, S>(urls: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self::with(
            MonitorType::Page,
            None,
            Some(MonitorPageOptions {
                urls: urls.into_iter().map(Into::into).collect(),
                ..Default::default()
            }),
        )
    }

    fn with(
        kind: MonitorType,
        topic: Option<MonitorTopicOptions>,
        page: Option<MonitorPageOptions>,
    ) -> Self {
        Self {
            kind,
            topic,
            page,
            name: None,
            condition: None,
            schedule: None,
            webhook: None,
            email: None,
            metadata: BTreeMap::new(),
        }
    }
}

impl Params for MonitorCreateParams {
    fn validate(&self) -> Result<(), Error> {
        match (self.kind, &self.topic, &self.page) {
            (MonitorType::Topic, None, _) => {
                return Err(Error::validation(
                    "topic",
                    "topic is required when type is \"topic\".",
                ))
            }
            (MonitorType::Page, _, None) => {
                return Err(Error::validation(
                    "page",
                    "page is required when type is \"page\".",
                ))
            }
            _ => {}
        }
        if let Some(t) = &self.topic {
            check_query(&t.query)?;
            check_output_schema("topic.output_schema", &t.output_schema)?;
        }
        if let Some(p) = &self.page {
            check_urls(&p.urls)?;
            check_output_schema("page.output_schema", &p.output_schema)?;
        }
        if let Some(s) = &self.schedule {
            if s.interval.is_some() && s.cron.is_some() {
                return Err(both_modes());
            }
        }
        if let Some(w) = &self.webhook {
            check_url("webhook.url", &w.url, true)?;
        }
        if let Some(e) = &self.email {
            check_emails(&e.to)?;
        }
        check_common(
            self.name.as_deref(),
            self.condition.as_deref(),
            Some(&self.metadata),
        )
    }
}

/// Changes to the search of a topic monitor. `query` can't be cleared; [`Patch::Null`] on any
/// other field restores its default.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MonitorTopicUpdate {
    /// A new search query.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Only results from these domains.
    #[serde(skip_serializing_if = "Patch::is_unchanged")]
    pub include_domains: Patch<Vec<String>>,
    /// No results from these domains.
    #[serde(skip_serializing_if = "Patch::is_unchanged")]
    pub exclude_domains: Patch<Vec<String>>,
    /// The highlights returned with each result.
    #[serde(skip_serializing_if = "Patch::is_unchanged")]
    pub highlight: Patch<HighlightOptions>,
    /// The full content returned with each result.
    #[serde(skip_serializing_if = "Patch::is_unchanged")]
    pub full_content: Patch<FullContentOptions>,
    /// Whether to return images with each result.
    #[serde(skip_serializing_if = "Patch::is_unchanged")]
    pub include_images: Patch<bool>,
    /// Replaces the fields to extract; an empty list removes them all.
    #[serde(skip_serializing_if = "Patch::is_unchanged")]
    pub output_schema: Patch<Vec<MonitorOutputSchemaField>>,
}

/// Changes to a page monitor.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MonitorPageUpdate {
    /// Replaces the list of URLs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub urls: Option<Vec<String>>,
    /// Replaces the fields to extract; an empty list removes them all.
    #[serde(skip_serializing_if = "Patch::is_unchanged")]
    pub output_schema: Patch<Vec<MonitorOutputSchemaField>>,
}

/// Sets the webhook URL, or with `rotate_secret` alone a new signing secret. The response carries a
/// secret only when the call adds a webhook or rotates the secret, never when it only changes the
/// URL of an existing one, so keep the stored secret in that case.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MonitorWebhookUpdate {
    /// The https URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Whether to issue a new signing secret.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotate_secret: Option<bool>,
}

/// The request of `monitors().update`; only the fields you set are sent.
/// [`Patch::Null`] clears `condition`, `webhook`, `email` or `metadata`, and regenerates `name`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MonitorUpdateParams {
    /// `paused` stops scheduled runs and `active` resumes them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<MonitorStatus>,
    /// A new name; [`Patch::Null`] or an empty string regenerates it from the updated settings.
    #[serde(skip_serializing_if = "Patch::is_unchanged")]
    pub name: Patch<String>,
    /// The monitor type, which can't be changed: the current type has no effect and a different
    /// one returns `400100`.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<MonitorType>,
    /// The condition.
    #[serde(skip_serializing_if = "Patch::is_unchanged")]
    pub condition: Patch<String>,
    /// Changes to the search of a topic monitor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic: Option<MonitorTopicUpdate>,
    /// Changes to a page monitor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<MonitorPageUpdate>,
    /// A replacement schedule: `interval` or `cron`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule: Option<MonitorSchedule>,
    /// The webhook.
    #[serde(skip_serializing_if = "Patch::is_unchanged")]
    pub webhook: Patch<MonitorWebhookUpdate>,
    /// The email notifications.
    #[serde(skip_serializing_if = "Patch::is_unchanged")]
    pub email: Patch<MonitorEmailParams>,
    /// The metadata, replaced as a whole.
    #[serde(skip_serializing_if = "Patch::is_unchanged")]
    pub metadata: Patch<BTreeMap<String, String>>,
}

impl Params for MonitorUpdateParams {
    fn validate(&self) -> Result<(), Error> {
        if let Some(t) = &self.topic {
            if let Some(q) = &t.query {
                check_query(q)?;
            }
            if let Some(fields) = t.output_schema.value() {
                check_output_schema("topic.output_schema", fields)?;
            }
        }
        if let Some(p) = &self.page {
            if let Some(urls) = &p.urls {
                check_urls(urls)?;
            }
            if let Some(fields) = p.output_schema.value() {
                check_output_schema("page.output_schema", fields)?;
            }
        }
        if let Some(s) = &self.schedule {
            if s.interval.is_some() && s.cron.is_some() {
                return Err(both_modes());
            }
            let set = |v: &Option<String>| v.as_deref().is_some_and(|v| !v.trim().is_empty());
            if !set(&s.interval) && !set(&s.cron) {
                return Err(Error::validation(
                    "schedule",
                    "schedule needs a non-blank interval or cron.",
                ));
            }
        }
        if let Some(url) = self.webhook.value().and_then(|w| w.url.as_deref()) {
            check_url("webhook.url", url, true)?;
        }
        if let Some(e) = self.email.value() {
            check_emails(&e.to)?;
        }
        check_common(
            self.name.value().map(String::as_str),
            self.condition.value().map(String::as_str),
            self.metadata.value(),
        )
    }
}

/// Filters for `monitors().list`. Use `cursor` from the previous page's `next_cursor`, or
/// `page_no`, not both.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MonitorListParams {
    /// Only monitors with this status.
    pub status: Option<MonitorStatus>,
    /// 1 to 100 monitors per page (20 by default).
    pub limit: Option<i64>,
    /// The `next_cursor` of the previous page.
    pub cursor: Option<String>,
    /// Only monitors whose name contains this text.
    pub name: Option<String>,
    /// A page number from 1 to 10000, for page-based pagination.
    pub page_no: Option<i64>,
}

impl MonitorListParams {
    pub(crate) fn query(&self) -> Result<Vec<(&'static str, String)>, Error> {
        check_limit(self.limit, 100)?;
        if let Some(n) = self.page_no {
            if !(1..=10_000).contains(&n) {
                return Err(Error::validation(
                    "page_no",
                    "page_no must be from 1 to 10000.",
                ));
            }
            if self.cursor.is_some() {
                return Err(Error::validation(
                    "page_no",
                    "page_no can't be combined with cursor.",
                ));
            }
        }
        let mut q = Vec::new();
        push(&mut q, "status", self.status.map(|s| s.to_string()));
        push(&mut q, "limit", self.limit.map(|v| v.to_string()));
        push(&mut q, "cursor", self.cursor.clone());
        push(&mut q, "name", self.name.clone());
        push(&mut q, "page_no", self.page_no.map(|v| v.to_string()));
        Ok(q)
    }
}

/// Filters for `monitors().list_runs`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MonitorListRunsParams {
    /// Only runs in this state.
    pub status: Option<MonitorRunStatus>,
    /// Newest first (the default) or oldest first.
    pub order_by: Option<MonitorOrder>,
    /// Only runs with changes (`items_changed` greater than 0).
    pub only_changed: Option<bool>,
    /// Only runs that generated events (`items_notified` greater than 0).
    pub only_notified: Option<bool>,
    /// 1 to 100 runs per page (20 by default).
    pub limit: Option<i64>,
    /// The `next_cursor` of the previous page.
    pub cursor: Option<String>,
}

impl MonitorListRunsParams {
    pub(crate) fn query(&self) -> Result<Vec<(&'static str, String)>, Error> {
        check_limit(self.limit, 100)?;
        let mut q = Vec::new();
        push(&mut q, "status", self.status.map(|s| s.to_string()));
        push(&mut q, "order_by", self.order_by.map(|s| s.to_string()));
        push(
            &mut q,
            "only_changed",
            self.only_changed.map(|v| v.to_string()),
        );
        push(
            &mut q,
            "only_notified",
            self.only_notified.map(|v| v.to_string()),
        );
        push(&mut q, "limit", self.limit.map(|v| v.to_string()));
        push(&mut q, "cursor", self.cursor.clone());
        Ok(q)
    }
}

/// Filters for `monitors().list_events`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MonitorListEventsParams {
    /// Only the events of this run.
    pub run_id: Option<String>,
    /// Newest first (the default) or oldest first.
    pub order_by: Option<MonitorOrder>,
    /// 1 to 20 events per page (20 by default).
    pub limit: Option<i64>,
    /// The `next_cursor` of the previous page.
    pub cursor: Option<String>,
}

impl MonitorListEventsParams {
    pub(crate) fn query(&self) -> Result<Vec<(&'static str, String)>, Error> {
        check_limit(self.limit, 20)?;
        let mut q = Vec::new();
        push(&mut q, "run_id", self.run_id.clone());
        push(&mut q, "order_by", self.order_by.map(|s| s.to_string()));
        push(&mut q, "limit", self.limit.map(|v| v.to_string()));
        push(&mut q, "cursor", self.cursor.clone());
        Ok(q)
    }
}

fn push(q: &mut Vec<(&'static str, String)>, key: &'static str, value: Option<String>) {
    if let Some(v) = value {
        q.push((key, v));
    }
}

/// Rejects an id that would change the path; the transport escapes the rest.
pub(crate) fn check_id(field: &str, value: &str) -> Result<(), Error> {
    if value.trim().is_empty() {
        return Err(Error::validation(
            field,
            format!("{field} must be a non-blank string."),
        ));
    }
    if value == "." || value == ".." {
        return Err(Error::validation(
            field,
            format!("{field} must not be \".\" or \"..\"."),
        ));
    }
    Ok(())
}

fn both_modes() -> Error {
    Error::validation(
        "schedule",
        "schedule takes either interval or cron, not both.",
    )
}

fn check_limit(limit: Option<i64>, max: i64) -> Result<(), Error> {
    match limit {
        Some(n) if !(1..=max).contains(&n) => Err(Error::validation(
            "limit",
            format!("limit must be from 1 to {max}."),
        )),
        _ => Ok(()),
    }
}

fn check_query(q: &str) -> Result<(), Error> {
    if q.trim().is_empty() {
        return Err(Error::validation(
            "topic.query",
            "topic.query must be a non-blank string.",
        ));
    }
    if q.chars().count() > MAX_QUERY {
        return Err(Error::validation(
            "topic.query",
            "topic.query must be at most 500 characters.",
        ));
    }
    Ok(())
}

fn check_urls(urls: &[String]) -> Result<(), Error> {
    if urls.is_empty() || urls.len() > MAX_URLS {
        return Err(Error::validation(
            "page.urls",
            "page.urls must have 1 to 10 URLs.",
        ));
    }
    for (i, u) in urls.iter().enumerate() {
        check_url(&format!("page.urls[{i}]"), u, false)?;
    }
    Ok(())
}

// Bytes, as the spec states for page URLs; the server rejects any raw non-ASCII webhook URL, so
// the same count is never stricter there.
fn check_url(field: &str, value: &str, https_only: bool) -> Result<(), Error> {
    if value.chars().any(|c| c.is_control()) {
        return Err(Error::validation(
            field,
            format!("{field} must not contain control characters."),
        ));
    }
    let lower = value.to_ascii_lowercase();
    let scheme_ok = lower.starts_with("https://") || (!https_only && lower.starts_with("http://"));
    if !scheme_ok {
        let want = if https_only {
            "an https"
        } else {
            "an http or https"
        };
        return Err(Error::validation(
            field,
            format!("{field} must be {want} URL."),
        ));
    }
    // The URL parser turns "https:///host" and "https://\host" into "https://host"; the string sent
    // must itself have a host.
    let rest = &value[lower.find("://").map_or(0, |i| i + 3)..];
    if rest.starts_with(['/', '\\', '?', '#']) {
        return Err(Error::validation(
            field,
            format!("{field} must be a valid URL with a host."),
        ));
    }
    if value.len() > MAX_URL_BYTES {
        return Err(Error::validation(
            field,
            format!("{field} must be at most 2048 bytes."),
        ));
    }
    let host_ok =
        reqwest::Url::parse(value).is_ok_and(|u| u.host_str().is_some_and(|h| !h.is_empty()));
    if !host_ok {
        return Err(Error::validation(
            field,
            format!("{field} must be a valid URL with a host."),
        ));
    }
    Ok(())
}

fn check_output_schema(field: &str, fields: &[MonitorOutputSchemaField]) -> Result<(), Error> {
    if fields.len() > MAX_FIELDS {
        return Err(Error::validation(
            field,
            format!("{field} must have at most 20 fields."),
        ));
    }
    for (i, f) in fields.iter().enumerate() {
        let p = format!("{field}[{i}]");
        if f.field_name.trim().is_empty() || f.field_name.chars().count() > MAX_FIELD_NAME {
            return Err(Error::validation(
                format!("{p}.field_name"),
                format!("{p}.field_name must be a non-blank string of at most 64 characters."),
            ));
        }
        if f.field_desc
            .as_ref()
            .is_some_and(|d| d.chars().count() > MAX_FIELD_DESC)
        {
            return Err(Error::validation(
                format!("{p}.field_desc"),
                format!("{p}.field_desc must be at most 500 characters."),
            ));
        }
    }
    Ok(())
}

fn check_emails(to: &[String]) -> Result<(), Error> {
    if to.is_empty() || to.len() > MAX_EMAILS {
        return Err(Error::validation(
            "email.to",
            "email.to must have 1 to 5 addresses.",
        ));
    }
    Ok(())
}

fn check_common(
    name: Option<&str>,
    condition: Option<&str>,
    metadata: Option<&BTreeMap<String, String>>,
) -> Result<(), Error> {
    if name.is_some_and(|n| n.chars().count() > MAX_NAME) {
        return Err(Error::validation(
            "name",
            "name must be at most 256 characters.",
        ));
    }
    if condition.is_some_and(|c| c.chars().count() > MAX_CONDITION) {
        return Err(Error::validation(
            "condition",
            "condition must be at most 1000 characters.",
        ));
    }
    let Some(metadata) = metadata else {
        return Ok(());
    };
    if metadata.len() > MAX_METADATA {
        return Err(Error::validation(
            "metadata",
            "metadata must have at most 8 pairs.",
        ));
    }
    for (k, v) in metadata {
        if k.chars().count() > MAX_METADATA_KEY {
            return Err(Error::validation(
                "metadata",
                "metadata keys must be at most 16 characters.",
            ));
        }
        if v.chars().count() > MAX_METADATA_VALUE {
            return Err(Error::validation(
                "metadata",
                "metadata values must be at most 512 characters.",
            ));
        }
    }
    Ok(())
}

response_struct! {
    /// The monitor created by `create`; `first_run_id` is the run started right away.
    MonitorCreateData {
        /// The monitor id.
        monitor_id: String,
        /// The monitor name.
        name: String,
        /// `topic` or `page`.
        r#type: String,
        /// The topic.
        topic: MonitorTopicConfig,
        /// The page.
        page: MonitorPageConfig,
        /// The notification condition.
        condition: String,
        /// How often the monitor runs.
        schedule: MonitorScheduleConfig,
        /// The webhook settings.
        webhook: MonitorWebhookSettings,
        /// The email.
        email: MonitorEmailConfig,
        /// Your key-value pairs.
        metadata: BTreeMap<String, String>,
        /// `active` on creation.
        status: String,
        /// The next scheduled run.
        next_run_at: String,
        /// When the monitor last sent a notification.
        last_notified_at: String,
        /// Creation time in ISO 8601.
        created_at: String,
        /// Events generated in the past 7 days.
        notifications_7d: i64,
        /// The id of the run started on creation.
        first_run_id: String,
    }
}

response_struct! {
    /// Search settings for a topic monitor.
    MonitorTopicConfig {
        /// The search query.
        query: String,
        /// Domains to include.
        include_domains: Vec<String>,
        /// Domains to exclude.
        exclude_domains: Vec<String>,
        /// Highlight settings.
        highlight: MonitorTopicConfigHighlight,
        /// Full content settings.
        full_content: MonitorTopicConfigFullContent,
        /// Whether images are included.
        include_images: bool,
        /// Fields to extract.
        output_schema: Vec<MonitorOutputSchemaFieldInfo>,
    }
}

response_struct! {
    /// Settings for a page monitor.
    MonitorPageConfig {
        /// The watched page URLs.
        urls: Vec<String>,
        /// Fields to watch on each page.
        output_schema: Vec<MonitorOutputSchemaFieldInfo>,
    }
}

response_struct! {
    /// How often the monitor runs.
    MonitorScheduleConfig {
        /// The run interval, such as `1h` or `1d`.
        interval: String,
        /// The cron expression.
        cron: String,
        /// The time zone for `cron`.
        timezone: String,
    }
}

response_struct! {
    /// The webhook of a `create` or `update` response. `secret` is set only when the call added a
    /// webhook or rotated its secret, and prints masked; store it right away.
    MonitorWebhookSettings {
        /// The webhook URL.
        url: String,
        /// The webhook signing secret.
        secret: WebhookSecret,
    }
}

response_struct! {
    /// Email notifications.
    MonitorEmailConfig {
        /// Recipient addresses.
        to: Vec<String>,
    }
}

response_struct! {
    /// Highlight settings.
    MonitorTopicConfigHighlight {
        /// Whether highlights are returned.
        enable: bool,
        /// Max tokens returned per highlight.
        max_tokens: i64,
    }
}

response_struct! {
    /// Full content settings.
    MonitorTopicConfigFullContent {
        /// Whether full content is returned.
        enable: bool,
        /// Maximum tokens of full content included per result.
        max_tokens: i64,
    }
}

response_struct! {
    /// One field of an output schema as stored on the monitor.
    MonitorOutputSchemaFieldInfo {
        /// The key of the field in `fields`.
        field_name: String,
        /// `string`, `number`, or `boolean`.
        field_type: String,
        /// What the field holds.
        field_desc: String,
    }
}

response_struct! {
    /// One page of monitors. With cursor pagination `next_cursor` is empty on the last page; with
    /// `page_no` it is always empty and `total` counts the matching monitors.
    MonitorListData {
        /// Monitors, newest first.
        monitors: Vec<MonitorListItem>,
        /// Pass as `cursor` to get the next page.
        next_cursor: String,
        /// Total number of matching monitors.
        total: i64,
    }
}

response_struct! {
    /// A monitor in a `list` page.
    MonitorListItem {
        /// The monitor id.
        monitor_id: String,
        /// The monitor name.
        name: String,
        /// `topic` or `page`.
        r#type: String,
        /// `active` or `paused`.
        status: String,
        /// Creation time in ISO 8601.
        created_at: String,
        /// The schedule.
        schedule: MonitorScheduleConfig,
        /// The notification condition.
        condition: String,
        /// The search query.
        query: String,
        /// The watched pages.
        urls: Vec<String>,
        /// The last run.
        last_run: MonitorLastRun,
        /// Why the monitor is paused: `user` (manually), `fetch_failed` (automatically, after repeated failures), or `insufficient_balance` (automatically, for low balance).
        pause_reason: String,
    }
}

response_struct! {
    /// The latest run.
    MonitorLastRun {
        /// The run id.
        run_id: String,
        /// The run status: `queued`, `processing`, `completed`, `skipped`, or `failed`.
        status: String,
        /// When the run finished, in ISO 8601.
        at: String,
    }
}

response_struct! {
    /// A monitor as returned by `get`.
    Monitor {
        /// The monitor id.
        monitor_id: String,
        /// The monitor name.
        name: String,
        /// `topic` or `page`.
        r#type: String,
        /// The topic.
        topic: MonitorTopicConfig,
        /// The page.
        page: MonitorPageConfig,
        /// The notification condition.
        condition: String,
        /// The schedule.
        schedule: MonitorScheduleConfig,
        /// The webhook settings.
        webhook: MonitorWebhook,
        /// The email.
        email: MonitorEmailConfig,
        /// Your key-value pairs.
        metadata: BTreeMap<String, String>,
        /// `active` or `paused`.
        status: String,
        /// Why the monitor is paused: `user` (manually), `fetch_failed` (automatically, after repeated failures), or `insufficient_balance` (automatically, for low balance).
        pause_reason: String,
        /// The next scheduled run.
        next_run_at: String,
        /// The last run.
        last_run: MonitorLastRun,
        /// When the monitor last sent a notification.
        last_notified_at: String,
        /// Creation time in ISO 8601.
        created_at: String,
        /// Events generated in the past 7 days.
        notifications_7d: i64,
    }
}

response_struct! {
    /// The webhook of a monitor; the secret is returned only by `create` and `update`.
    MonitorWebhook {
        /// The webhook URL.
        url: String,
    }
}

response_struct! {
    /// The monitor after `update`.
    MonitorUpdateData {
        /// The monitor id.
        monitor_id: String,
        /// The monitor name.
        name: String,
        /// `topic` or `page`.
        r#type: String,
        /// The topic.
        topic: MonitorTopicConfig,
        /// The page.
        page: MonitorPageConfig,
        /// The notification condition.
        condition: String,
        /// The schedule.
        schedule: MonitorScheduleConfig,
        /// The webhook settings.
        webhook: MonitorWebhookSettings,
        /// The email.
        email: MonitorEmailConfig,
        /// Your key-value pairs.
        metadata: BTreeMap<String, String>,
        /// `active` or `paused`.
        status: String,
        /// Why the monitor is paused: `user` (manually), `fetch_failed` (automatically, after repeated failures), or `insufficient_balance` (automatically, for low balance).
        pause_reason: String,
        /// The next scheduled run.
        next_run_at: String,
        /// The last run.
        last_run: MonitorLastRun,
        /// When the monitor last sent a notification.
        last_notified_at: String,
        /// Creation time in ISO 8601.
        created_at: String,
        /// Events generated in the past 7 days.
        notifications_7d: i64,
    }
}

response_struct! {
    /// The deleted monitor; `status` is `deleted`.
    MonitorDeleteData {
        /// The id of the deleted monitor.
        monitor_id: String,
        /// Always `deleted`.
        status: String,
    }
}

response_struct! {
    /// The manual run started by `trigger`; `status` is `queued`.
    MonitorTriggerData {
        /// The id of this manual run.
        run_id: String,
        /// `queued` when triggered.
        status: String,
    }
}

response_struct! {
    /// One page of runs; `next_cursor` is empty on the last page.
    MonitorRunListData {
        /// Runs on this page.
        runs: Vec<MonitorRunSummary>,
        /// Pass as `cursor` to get the next page.
        next_cursor: String,
    }
}

response_struct! {
    /// A run in a `list_runs` page.
    MonitorRunSummary {
        /// The run id.
        run_id: String,
        /// `create` (the first run), `scheduled`, or `manual`.
        kind: String,
        /// `queued`, `processing`, `completed`, `skipped`, or `failed`.
        status: String,
        /// When the run was scheduled.
        scheduled_at: String,
        /// When the run started.
        started_at: String,
        /// When the run finished.
        finished_at: String,
        /// Why the run was skipped: `overlap` (the previous run is still going), `paused` (the monitor is paused), `insufficient_balance` (low balance), or `stale` (waited in the queue for over 1 hour while the system was busy).
        skip_reason: String,
        /// The error code, such as `fetch_failed`, `judge_failed`, `timeout`, or `internal_error`.
        error_code: String,
        /// Number of results or pages checked, excluding URLs that failed to fetch.
        items_total: i64,
        /// Number of new results or changed pages.
        items_changed: i64,
        /// Number of events generated, that is, changes that met the condition.
        items_notified: i64,
        /// The usage.
        usage: MonitorUsage,
    }
}

response_struct! {
    /// Usage for this run.
    MonitorUsage {
        /// Number of searches run.
        num_queries: i64,
        /// Number of pages fetched successfully.
        num_urls: i64,
        /// The run's cost in USD.
        cost: f64,
    }
}

response_struct! {
    /// A run with its items, as returned by `get_run`.
    MonitorRun {
        /// The run id.
        run_id: String,
        /// The monitor id.
        monitor_id: String,
        /// `create` (the first run), `scheduled`, or `manual`.
        kind: String,
        /// `queued`, `processing`, `completed`, `skipped`, or `failed`.
        status: String,
        /// When the run was scheduled.
        scheduled_at: String,
        /// When the run started.
        started_at: String,
        /// When the run finished.
        finished_at: String,
        /// Why the run was skipped: `overlap` (the previous run is still going), `paused` (the monitor is paused), `insufficient_balance` (low balance), or `stale` (waited in the queue for over 1 hour while the system was busy).
        skip_reason: String,
        /// The error code, such as `fetch_failed`, `judge_failed`, `timeout`, or `internal_error`.
        error_code: String,
        /// Number of results or pages checked, excluding URLs that failed to fetch.
        items_total: i64,
        /// Number of new results or changed pages.
        items_changed: i64,
        /// Number of events generated, that is, changes that met the condition.
        items_notified: i64,
        /// The usage.
        usage: MonitorUsage,
        /// Every result or page this run checked.
        items: Vec<MonitorRunItem>,
    }
}

response_struct! {
    /// A result or page checked by a run.
    MonitorRunItem {
        /// The URL of the result or page.
        url: String,
        /// The title of the page.
        title: String,
        /// `new`, `changed`, `baseline` (the first run), `unchanged` (already seen, or no change), or `failed` (fetch failed).
        change_status: String,
        /// Whether a notification was generated.
        notified: bool,
        /// Whether it was delivered by webhook or email.
        delivered: bool,
        /// The event id.
        event_id: String,
        /// Why the item wasn't notified, such as `duplicate` (a repeat of a result already pushed) or `stale` (old news published more than 5 days ago; not applied on the first run).
        filtered: String,
        /// Why the fetch failed, such as `fetch_failed`, `timeout`, `blocked`, or `not_found`.
        error: String,
        /// The result of a measurable condition.
        rule: MonitorRunItemRule,
        /// Values extracted with `output_schema`, keyed by `field_name`.
        fields: serde_json::Map<String, serde_json::Value>,
        /// Previous and current values of each `output_schema` field, and whether it changed, keyed by `field_name`.
        changed: BTreeMap<String, MonitorFieldChange>,
        /// When the previous value was recorded, in ISO 8601.
        previous_detected_at: String,
        /// Full raw page content.
        full_content: String,
        /// Images on the result page.
        images: Vec<MonitorImage>,
        /// Query-relevant highlight snippets.
        highlight: String,
        /// Website name or author.
        authors: String,
        /// Publish time in ISO 8601.
        time_published: String,
        /// The judgment result.
        judgment: MonitorJudgment,
    }
}

response_struct! {
    /// The result of a measurable condition.
    MonitorRunItemRule {
        /// Whether the condition is met.
        satisfied: bool,
        /// Why the condition couldn't be evaluated, such as `missing_field` or `eval_error`; `satisfied`
        /// then keeps the previous run's result, or is `false` if there isn't one.
        unknown: String,
    }
}

response_struct! {
    /// How one output schema field changed. `previous` and `current` hold a JSON string, number or
    /// boolean.
    MonitorFieldChange {
        /// The value before the change: the value at the last notification, or the first run's value if there hasn't been one.
        previous: serde_json::Value,
        /// The value after the change.
        current: serde_json::Value,
        /// Whether the field changed.
        changed: bool,
        /// The amount of change.
        delta: f64,
        /// The relative change, such as `-0.5` for a 50% drop.
        pct: f64,
    }
}

response_struct! {
    /// Part of a Monitor API response.
    MonitorImage {
        /// The image URL.
        url: String,
        /// Text description of the image.
        description: String,
    }
}

response_struct! {
    /// The judgment result.
    MonitorJudgment {
        /// Whether the change was judged worth notifying.
        meaningful: bool,
        /// Confidence of the judgment.
        confidence: String,
        /// Why the event was sent, such as `price: 51.77 → 45 (-13.1%) (price < 50)`.
        reason: String,
    }
}

response_struct! {
    /// One page of events; `next_cursor` is empty on the last page.
    MonitorEventListData {
        /// Events, newest first.
        events: Vec<MonitorEvent>,
        /// Pass as `cursor` to get the next page.
        next_cursor: String,
    }
}

response_struct! {
    /// A notified change, as returned by `list_events`.
    MonitorEvent {
        /// The event id.
        event_id: String,
        /// `monitor.new` for a new `topic` result, or `monitor.change` for a `page` change.
        event_type: String,
        /// The monitor id.
        monitor_id: String,
        /// The run that generated the event.
        run_id: String,
        /// The URL of the result or page.
        url: String,
        /// The title of the page.
        title: String,
        /// `new`, `changed`, or `baseline` (the first run).
        change_status: String,
        /// Values extracted with `output_schema`, keyed by `field_name`.
        fields: serde_json::Map<String, serde_json::Value>,
        /// Previous and current values of each `output_schema` field, and whether it changed, keyed by `field_name`.
        changed: BTreeMap<String, MonitorFieldChange>,
        /// When the previous value was recorded, in ISO 8601.
        previous_detected_at: String,
        /// The first 500 characters of the content.
        content_preview: String,
        /// Query-relevant highlight snippets.
        highlight: String,
        /// Images on the result page.
        images: Vec<MonitorImage>,
        /// Website name or author.
        authors: String,
        /// Publish time in ISO 8601.
        time_published: String,
        /// The judgment.
        judgment: MonitorJudgment,
        /// Whether it was delivered by webhook or email.
        delivered: bool,
        /// When the change was detected, in ISO 8601.
        detected_at: String,
    }
}

response_struct! {
    /// The JSON body of a Monitor webhook delivery; decode it after [`webhook::verify`](crate::webhook::verify) succeeds.
    MonitorWebhookPayload {
        /// Always `monitor.run.completed`.
        event_type: String,
        /// The monitor id.
        monitor_id: String,
        /// The run that generated these events.
        run_id: String,
        /// The events generated by this run.
        items: Vec<MonitorWebhookItem>,
        /// The monitor's `metadata`.
        metadata: BTreeMap<String, String>,
        /// When this run detected the changes, in ISO 8601.
        detected_at: String,
    }
}

response_struct! {
    /// One event in a webhook payload.
    MonitorWebhookItem {
        /// `monitor.new` for a new `topic` result, or `monitor.change` for a `page` change.
        event_type: String,
        /// Same as the top-level `run_id`.
        run_id: String,
        /// When the event was detected, in ISO 8601.
        detected_at: String,
        /// The event id.
        event_id: String,
        /// The URL of the result or page.
        url: String,
        /// The title of the page.
        title: String,
        /// `new`, `changed`, or `baseline` (the first run).
        change_status: String,
        /// Values extracted with `output_schema`, keyed by `field_name`.
        fields: serde_json::Map<String, serde_json::Value>,
        /// Previous and current values of each `output_schema` field, and whether it changed, keyed by `field_name`.
        changed: BTreeMap<String, MonitorFieldChange>,
        /// When the previous value was recorded, in ISO 8601.
        previous_detected_at: String,
        /// Full raw page content.
        full_content: String,
        /// If true, `full_content` was shortened.
        full_content_truncated: bool,
        /// Query-relevant highlight snippets.
        highlight: String,
        /// If true, `highlight` was shortened.
        highlight_truncated: bool,
        /// Website name or author.
        authors: String,
        /// Publish time in ISO 8601.
        time_published: String,
        /// Images on the result page.
        images: Vec<MonitorImage>,
        /// The judgment.
        judgment: MonitorJudgment,
    }
}

/// The response of `monitors().create`; Monitor responses have no meta.
pub type MonitorCreateResponse = Response<MonitorCreateData, serde_json::Value>;
/// The response of `monitors().list`; Monitor responses have no meta.
pub type MonitorListResponse = Response<MonitorListData, serde_json::Value>;
/// The response of `monitors().get`; Monitor responses have no meta.
pub type MonitorGetResponse = Response<Monitor, serde_json::Value>;
/// The response of `monitors().update`; Monitor responses have no meta.
pub type MonitorUpdateResponse = Response<MonitorUpdateData, serde_json::Value>;
/// The response of `monitors().delete`; Monitor responses have no meta.
pub type MonitorDeleteResponse = Response<MonitorDeleteData, serde_json::Value>;
/// The response of `monitors().trigger`; Monitor responses have no meta.
pub type MonitorTriggerResponse = Response<MonitorTriggerData, serde_json::Value>;
/// The response of `monitors().list_runs`; Monitor responses have no meta.
pub type MonitorRunListResponse = Response<MonitorRunListData, serde_json::Value>;
/// The response of `monitors().get_run`; Monitor responses have no meta.
pub type MonitorRunResponse = Response<MonitorRun, serde_json::Value>;
/// The response of `monitors().list_events`; Monitor responses have no meta.
pub type MonitorEventListResponse = Response<MonitorEventListData, serde_json::Value>;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn spec_params(path: &str) -> Vec<(String, Option<Vec<String>>)> {
        // The weekly drift check points OCTEN_SPEC_PATH at the live spec, as for tests/contract.rs.
        let file = std::env::var("OCTEN_SPEC_PATH").unwrap_or_else(|_| {
            concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/openapi.json").to_owned()
        });
        let spec: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let mut out: Vec<_> = spec["paths"][path]["get"]["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["in"] == "query")
            .map(|p| {
                let values = p["schema"]["enum"].as_array().map(|e| {
                    e.iter()
                        .map(|v| v.as_str().unwrap().to_owned())
                        .collect::<Vec<_>>()
                });
                (p["name"].as_str().unwrap().to_owned(), values)
            })
            .collect();
        out.sort();
        out
    }

    fn sdk(
        query: Vec<(&str, String)>,
        enums: &[(&str, Vec<String>)],
    ) -> Vec<(String, Option<Vec<String>>)> {
        let mut out: Vec<_> = query
            .into_iter()
            .map(|(k, _)| {
                let values = enums.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
                (k.to_owned(), values)
            })
            .collect();
        out.sort();
        out
    }

    fn strs<T: std::fmt::Display>(all: &[T]) -> Vec<String> {
        all.iter().map(ToString::to_string).collect()
    }

    // Every query parameter of the list operations, with its enum, matches the spec. The published
    // crate ships without the snapshot, so there the check is left to the repository.
    #[test]
    fn query_parameters_match_spec() {
        let snapshot = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/openapi.json");
        if std::env::var_os("OCTEN_SPEC_PATH").is_none() && !std::path::Path::new(snapshot).exists()
        {
            eprintln!("skipped: {snapshot} is not part of the published crate");
            return;
        }
        let list = MonitorListParams {
            status: Some(MonitorStatus::Active),
            limit: Some(1),
            name: Some("n".into()),
            cursor: Some("c".into()),
            ..Default::default()
        };
        let mut q = list.query().unwrap();
        q.push(("page_no", "1".into()));
        assert_eq!(
            sdk(q, &[("status", strs(MonitorStatus::ALL))]),
            spec_params("/monitors")
        );
        let runs = MonitorListRunsParams {
            status: Some(MonitorRunStatus::Queued),
            order_by: Some(MonitorOrder::TimeAsc),
            only_changed: Some(true),
            only_notified: Some(true),
            limit: Some(1),
            cursor: Some("c".into()),
        };
        assert_eq!(
            sdk(
                runs.query().unwrap(),
                &[
                    ("status", strs(MonitorRunStatus::ALL)),
                    ("order_by", strs(MonitorOrder::ALL))
                ]
            ),
            spec_params("/monitors/{id}/runs")
        );
        let events = MonitorListEventsParams {
            run_id: Some("r".into()),
            order_by: Some(MonitorOrder::TimeAsc),
            limit: Some(1),
            cursor: Some("c".into()),
        };
        assert_eq!(
            sdk(
                events.query().unwrap(),
                &[("order_by", strs(MonitorOrder::ALL))]
            ),
            spec_params("/monitors/{id}/events")
        );
    }

    // page_no is sent too, when used alone.
    #[test]
    fn page_number_is_sent() {
        let q = MonitorListParams {
            page_no: Some(3),
            ..Default::default()
        }
        .query()
        .unwrap();
        assert_eq!(q, vec![("page_no", "3".to_owned())]);
    }
}
