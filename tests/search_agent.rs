//! The Search Agent API through the public API, against a local mock server. Responses are
//! production samples captured on 2026-12-08 (testdata/search_agent).

use octen::*;
use serde_json::{json, Value};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// (HTTP status, body) of a captured response.
fn fixture(name: &str) -> (u16, String) {
    let v: Value = serde_json::from_str(
        &std::fs::read_to_string(format!("testdata/search_agent/{name}.json")).unwrap(),
    )
    .unwrap();
    (
        v["http_status"].as_u64().unwrap() as u16,
        v["body"].to_string(),
    )
}

fn client(server: &MockServer, max_retries: u32) -> Client {
    Client::builder()
        .api_key("test-key")
        .base_url(server.uri())
        .max_retries(max_retries)
        .build()
        .unwrap()
}

async fn stub(name: &str) -> (MockServer, Client) {
    let server = MockServer::start().await;
    let (status, body) = fixture(name);
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(status).set_body_raw(body, "application/json"))
        .mount(&server)
        .await;
    let c = client(&server, 0);
    (server, c)
}

/// (method, path, body) of every request the server saw.
async fn seen(server: &MockServer) -> Vec<(String, String, Value)> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| {
            (
                r.method.to_string(),
                r.url.path().to_owned(),
                serde_json::from_slice(&r.body).unwrap_or(Value::Null),
            )
        })
        .collect()
}

fn question() -> Vec<SearchAgentMessage> {
    vec![SearchAgentMessage::new(
        SearchAgentRole::User,
        "Who won the 2025 Nobel Prize in Physics?",
    )]
}

#[tokio::test]
async fn create_sends_only_messages_by_default() {
    let (server, c) = stub("submit").await;
    let r = c
        .search_agent()
        .create(&SearchAgentCreateParams::new(question()))
        .await
        .unwrap();
    assert_eq!(
        r.task_id.as_deref(),
        Some("agent-fc6032b5ab2fe15ba9416fec0647f732")
    );
    assert_eq!(r.status.as_deref(), Some("queued"));
    assert_eq!(r.request_id, "20261208112945431FJ6RZWGR5K");
    assert!(!r.raw_json().is_empty());
    assert_eq!(
        seen(&server).await,
        [(
            "POST".to_owned(),
            "/v1/agent".to_owned(),
            json!({"messages": [{"role": "user", "content": "Who won the 2025 Nobel Prize in Physics?"}]})
        )]
    );
}

#[tokio::test]
async fn create_sends_every_field_that_is_set() {
    let (server, c) = stub("submit").await;
    let schema = json!({"type": "object", "properties": {"laureates": {"type": "array"}}});
    let params = SearchAgentCreateParams {
        messages: vec![
            SearchAgentMessage::new(SearchAgentRole::System, "Answer briefly."),
            SearchAgentMessage::new(
                SearchAgentRole::User,
                vec![SearchAgentTextContentBlock::new("Who won?")],
            ),
        ],
        previous_task_id: Some("agent-1".into()),
        tier: Some(SearchAgentTier::Low),
        response_format: Some(SearchAgentResponseFormat::JsonSchema {
            schema: schema.as_object().unwrap().clone(),
        }),
    };
    c.search_agent().create(&params).await.unwrap();
    assert_eq!(
        seen(&server).await[0].2,
        json!({
            "messages": [
                {"role": "system", "content": "Answer briefly."},
                {"role": "user", "content": [{"type": "text", "text": "Who won?"}]}
            ],
            "previous_task_id": "agent-1",
            "tier": "low",
            "response_format": {"type": "json_schema", "schema": schema}
        })
    );
}

#[tokio::test]
async fn create_checks_what_the_api_reference_states() {
    let not_object = json!({"type": "array"});
    let cases = [
        (
            "no messages",
            SearchAgentCreateParams::new(vec![]),
            "messages",
        ),
        (
            "json_schema without a type",
            SearchAgentCreateParams {
                response_format: Some(SearchAgentResponseFormat::JsonSchema {
                    schema: Default::default(),
                }),
                ..SearchAgentCreateParams::new(question())
            },
            "response_format.schema",
        ),
        (
            "json_schema with an array schema",
            SearchAgentCreateParams {
                response_format: Some(SearchAgentResponseFormat::JsonSchema {
                    schema: not_object.as_object().unwrap().clone(),
                }),
                ..SearchAgentCreateParams::new(question())
            },
            "response_format.schema",
        ),
    ];
    for (name, params, want) in cases {
        let (server, c) = stub("submit").await;
        match c.search_agent().create(&params).await {
            Err(Error::Validation { field, .. }) => assert_eq!(field, want, "{name}"),
            other => panic!("{name}: {other:?}"),
        }
        assert!(seen(&server).await.is_empty(), "{name}: a request was sent");
    }
}

#[tokio::test]
async fn text_response_format_is_sent_as_its_type() {
    let (server, c) = stub("submit").await;
    let params = SearchAgentCreateParams {
        response_format: Some(SearchAgentResponseFormat::Text),
        ..SearchAgentCreateParams::new(question())
    };
    c.search_agent().create(&params).await.unwrap();
    assert_eq!(
        seen(&server).await[0].2["response_format"],
        json!({"type": "text"})
    );
}

#[tokio::test]
async fn get_reads_a_running_task() {
    let (server, c) = stub("get_running").await;
    let t = c.search_agent().get("agent-1").await.unwrap();
    assert_eq!(t.status.as_deref(), Some("queued"));
    assert_eq!(t.stop_reason, None);
    assert_eq!(t.previous_task_id, None);
    assert_eq!(seen(&server).await[0].1, "/v1/agent/agent-1");
}

#[tokio::test]
async fn get_escapes_the_id_and_refuses_unusable_ids() {
    let (server, c) = stub("get_running").await;
    c.search_agent().get("a/b?c").await.unwrap();
    assert_eq!(seen(&server).await[0].1, "/v1/agent/a%2Fb%3Fc");
    for id in ["", "  ", ".", ".."] {
        match c.search_agent().get(id).await {
            Err(Error::Validation { field, .. }) => assert_eq!(field, "task_id", "{id:?}"),
            other => panic!("{id:?}: {other:?}"),
        }
    }
    assert_eq!(seen(&server).await.len(), 1);
}

#[tokio::test]
async fn succeeded_task_has_the_answer_and_citations() {
    let (_server, c) = stub("get_succeeded").await;
    let t = c.search_agent().get("agent-1").await.unwrap();
    assert_eq!(t.status.as_deref(), Some("succeeded"));
    assert_eq!(t.stop_reason.as_deref(), Some("schema_satisfied"));
    let message = t.choices.as_ref().unwrap()[0].message.as_ref().unwrap();
    assert!(message
        .content
        .as_deref()
        .unwrap()
        .starts_with("**The 2025 Nobel Prize"));
    let a = &message.annotations.as_ref().unwrap()[0];
    assert_eq!(a.r#type.as_deref(), Some("url_citation"));
    let cite = a.url_citation.as_ref().unwrap();
    assert_eq!(
        cite.url.as_deref(),
        Some("https://www.nobelprize.org/prizes/physics/2025/press-release/")
    );
    assert_eq!((cite.start_index, cite.end_index), (Some(216), Some(220)));
    let meta = t.meta.as_ref().unwrap();
    assert_eq!(meta.billed_tier.as_deref(), Some("low"));
    assert!(meta.cost.unwrap() > 0.0);
    assert!(t.completed_at.unwrap() >= t.created_at.unwrap());
}

#[tokio::test]
async fn json_answer_is_the_raw_string() {
    let (_server, c) = stub("get_json").await;
    let t = c.search_agent().get("agent-1").await.unwrap();
    let content = t.choices.unwrap()[0]
        .message
        .clone()
        .unwrap()
        .content
        .unwrap();
    let v: Value = serde_json::from_str(&content).unwrap();
    assert!(v["laureates"].is_array());
}

#[tokio::test]
async fn unlisted_values_still_decode() {
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"request_id":"r","task_id":"t","tier":"ultra","status":"paused","stop_reason":"new_reason","error":{"code":"AGENT_NEW","message":"m"},"meta":{"billed_tier":"ultra"}}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let t = client(&server, 0).search_agent().get("t").await.unwrap();
    assert_eq!(t.tier.as_deref(), Some("ultra"));
    assert_eq!(t.status.as_deref(), Some("paused"));
    assert_eq!(t.stop_reason.as_deref(), Some("new_reason"));
    assert_eq!(t.error.unwrap().code.as_deref(), Some("AGENT_NEW"));
}

#[tokio::test]
async fn unknown_task_is_a_404() {
    let (_server, c) = stub("get_404").await;
    let err = c.search_agent().get("agent-0").await.unwrap_err();
    let api = err.as_api().expect("an ApiError");
    assert_eq!(api.status, 404);
}

#[tokio::test]
async fn rejected_tier_is_a_400() {
    let (_server, c) = stub("submit_400").await;
    let err = c
        .search_agent()
        .create(&SearchAgentCreateParams::new(question()))
        .await
        .unwrap_err();
    assert_eq!(err.as_api().expect("an ApiError").status, 400);
}

// create starts a billed task, so it is retried only on 429; get is a read and retries on 5xx.
#[tokio::test]
async fn create_is_not_retried_after_send_get_is() {
    for (name, first, want) in [("create", 502, 1), ("create", 429, 2), ("get", 502, 2)] {
        let server = MockServer::start().await;
        Mock::given(wiremock::matchers::any())
            .respond_with(ResponseTemplate::new(first).insert_header("retry-after", "0"))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        let (_, body) = fixture("submit");
        Mock::given(wiremock::matchers::any())
            .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/json"))
            .mount(&server)
            .await;
        let c = client(&server, 1);
        let result = match name {
            "create" => c
                .search_agent()
                .create(&SearchAgentCreateParams::new(question()))
                .await
                .map(drop),
            _ => c.search_agent().get("agent-1").await.map(drop),
        };
        assert_eq!(
            result.is_err(),
            want == 1,
            "{name} after {first}: {result:?}"
        );
        assert_eq!(
            server.received_requests().await.unwrap().len(),
            want,
            "{name} after {first}"
        );
    }
}
