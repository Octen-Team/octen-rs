//! The Monitor API through the public API, against a local mock server. Responses are trimmed
//! production samples (testdata/monitors/README.md).

use std::collections::BTreeMap;

use octen::*;
use wiremock::{Mock, MockServer, ResponseTemplate};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("testdata/monitors/{name}.json")).unwrap()
}

async fn stub(status: u16, body: &str) -> (MockServer, Client) {
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(
            ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json"),
        )
        .mount(&server)
        .await;
    let client = Client::builder()
        .api_key("test-key")
        .base_url(server.uri())
        .max_retries(0)
        .build()
        .unwrap();
    (server, client)
}

/// (method, path with query, body, content type) of every request the server saw.
async fn seen(server: &MockServer) -> Vec<(String, String, String, Option<String>)> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| {
            (
                r.method.to_string(),
                format!(
                    "{}{}",
                    r.url.path(),
                    r.url.query().map(|q| format!("?{q}")).unwrap_or_default()
                ),
                String::from_utf8_lossy(&r.body).into_owned(),
                r.headers
                    .get("content-type")
                    .map(|v| v.to_str().unwrap().to_owned()),
            )
        })
        .collect()
}

fn get(method: &str, uri: &str) -> (String, String, String, Option<String>) {
    (method.into(), uri.into(), String::new(), None)
}

fn with_body(method: &str, uri: &str, body: &str) -> (String, String, String, Option<String>) {
    (
        method.into(),
        uri.into(),
        body.into(),
        Some("application/json".into()),
    )
}

#[tokio::test]
async fn m1_create() {
    let (server, c) = stub(200, &fixture("create_topic")).await;
    let r = c
        .monitors()
        .create(&MonitorCreateParams {
            name: Some("n".into()),
            ..MonitorCreateParams::topic("solid-state battery")
        })
        .await
        .unwrap();
    assert!(r.data.unwrap().first_run_id.is_some());
    assert_eq!(
        seen(&server).await,
        vec![with_body(
            "POST",
            "/monitors",
            r#"{"type":"topic","topic":{"query":"solid-state battery"},"name":"n"}"#
        )]
    );
}

#[tokio::test]
async fn m2_list() {
    let (server, c) = stub(200, &fixture("list")).await;
    let r = c
        .monitors()
        .list(&MonitorListParams {
            status: Some(MonitorStatus::Active),
            limit: Some(5),
            name: Some("bat".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(!r.data.unwrap().monitors.unwrap().is_empty());
    assert_eq!(
        seen(&server).await,
        vec![get("GET", "/monitors?status=active&limit=5&name=bat")]
    );
}

#[tokio::test]
async fn m3_get_and_m10_unknown_fields() {
    let body = fixture("get").replacen(r#"{"code":0,"#, r#"{"code":0,"future_field":1,"#, 1);
    assert!(body.contains("future_field"));
    let (server, c) = stub(200, &body).await;
    let r = c.monitors().get("mon_1").await.unwrap();
    assert!(r.data.as_ref().unwrap().monitor_id.is_some());
    assert!(!r.request_id.is_empty());
    assert_eq!(r.raw_json(), body.as_bytes());
    assert_eq!(seen(&server).await, vec![get("GET", "/monitors/mon_1")]);
}

#[tokio::test]
async fn m4_update() {
    let (server, c) = stub(200, &fixture("update_pause")).await;
    let params = MonitorUpdateParams {
        status: Some(MonitorStatus::Paused),
        ..Default::default()
    };
    c.monitors().update("mon_1", &params).await.unwrap();
    assert_eq!(
        seen(&server).await,
        vec![with_body(
            "PATCH",
            "/monitors/mon_1",
            r#"{"status":"paused"}"#
        )]
    );
}

// M4b: changing only the URL returns the webhook without a secret.
#[tokio::test]
async fn m4b_update_without_secret() {
    let (_server, c) = stub(200, &fixture("update_change_url")).await;
    let params = MonitorUpdateParams {
        webhook: Patch::Set(MonitorWebhookUpdate {
            url: Some("https://example.com/b".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let r = c.monitors().update("mon_1", &params).await.unwrap();
    let webhook = r.data.unwrap().webhook.unwrap();
    assert!(webhook.url.is_some());
    assert!(webhook.secret.is_none());
}

#[tokio::test]
async fn m5_delete() {
    let (server, c) = stub(200, &fixture("delete")).await;
    let r = c.monitors().delete("mon_1").await.unwrap();
    let data = r.data.unwrap();
    assert!(data.monitor_id.is_some());
    assert_eq!(data.status.as_deref(), Some("deleted"));
    assert_eq!(seen(&server).await, vec![get("DELETE", "/monitors/mon_1")]);
}

#[tokio::test]
async fn m6_trigger_sends_no_body() {
    let (server, c) = stub(200, &fixture("trigger")).await;
    let r = c.monitors().trigger("mon_1").await.unwrap();
    assert!(r.data.unwrap().run_id.is_some());
    assert_eq!(
        seen(&server).await,
        vec![get("POST", "/monitors/mon_1/trigger")]
    );
}

#[tokio::test]
async fn m7_list_runs() {
    let (server, c) = stub(200, &fixture("list_runs")).await;
    let params = MonitorListRunsParams {
        status: Some(MonitorRunStatus::Completed),
        order_by: Some(MonitorOrder::TimeAsc),
        only_changed: Some(true),
        only_notified: Some(false),
        limit: Some(10),
        cursor: Some("c".into()),
    };
    let r = c.monitors().list_runs("mon_1", &params).await.unwrap();
    assert!(!r.data.unwrap().runs.unwrap().is_empty());
    assert_eq!(
        seen(&server).await,
        vec![get(
            "GET",
            "/monitors/mon_1/runs?status=completed&order_by=time_asc&only_changed=true&only_notified=false&limit=10&cursor=c"
        )]
    );
}

#[tokio::test]
async fn m8_get_run() {
    let (server, c) = stub(200, &fixture("get_run")).await;
    let r = c.monitors().get_run("mon_1", "run_9").await.unwrap();
    assert!(r.data.unwrap().run_id.is_some());
    assert_eq!(
        seen(&server).await,
        vec![get("GET", "/monitors/mon_1/runs/run_9")]
    );
}

#[tokio::test]
async fn m9_list_events() {
    let (server, c) = stub(200, &fixture("list_events")).await;
    let params = MonitorListEventsParams {
        run_id: Some("run_9".into()),
        limit: Some(20),
        ..Default::default()
    };
    c.monitors().list_events("mon_1", &params).await.unwrap();
    assert_eq!(
        seen(&server).await,
        vec![get("GET", "/monitors/mon_1/events?run_id=run_9&limit=20")]
    );
}

#[tokio::test]
async fn create_page_decodes() {
    let (_server, c) = stub(200, &fixture("create_page")).await;
    let r = c
        .monitors()
        .create(&MonitorCreateParams::page(["https://example.com/"]))
        .await
        .unwrap();
    let data = r.data.unwrap();
    assert_eq!(data.page.unwrap().urls.unwrap().len(), 1);
    assert!(data.first_run_id.is_some());
}

// T: only the fields that were set are sent, and Patch::Null sends null.
#[tokio::test]
async fn t_update_tri_state() {
    let meta = BTreeMap::from([("k".to_owned(), "v".to_owned())]);
    let cases: Vec<(&str, MonitorUpdateParams, &str)> = vec![
        (
            "T1",
            MonitorUpdateParams {
                name: Patch::Set("x".into()),
                ..Default::default()
            },
            r#"{"name":"x"}"#,
        ),
        (
            "name null regenerates it",
            MonitorUpdateParams {
                name: Patch::Null,
                ..Default::default()
            },
            r#"{"name":null}"#,
        ),
        (
            "name empty regenerates it",
            MonitorUpdateParams {
                name: Patch::Set(String::new()),
                ..Default::default()
            },
            r#"{"name":""}"#,
        ),
        (
            "type",
            MonitorUpdateParams {
                kind: Some(MonitorType::Page),
                ..Default::default()
            },
            r#"{"type":"page"}"#,
        ),
        (
            "T2",
            MonitorUpdateParams {
                condition: Patch::Null,
                ..Default::default()
            },
            r#"{"condition":null}"#,
        ),
        (
            "T2 value",
            MonitorUpdateParams {
                condition: Patch::Set("c".into()),
                ..Default::default()
            },
            r#"{"condition":"c"}"#,
        ),
        (
            "T3",
            MonitorUpdateParams {
                webhook: Patch::Null,
                ..Default::default()
            },
            r#"{"webhook":null}"#,
        ),
        (
            "T4",
            MonitorUpdateParams {
                email: Patch::Null,
                ..Default::default()
            },
            r#"{"email":null}"#,
        ),
        (
            "T5",
            MonitorUpdateParams {
                metadata: Patch::Null,
                ..Default::default()
            },
            r#"{"metadata":null}"#,
        ),
        (
            "T6",
            MonitorUpdateParams {
                topic: Some(MonitorTopicUpdate {
                    include_domains: Patch::Null,
                    ..Default::default()
                }),
                ..Default::default()
            },
            r#"{"topic":{"include_domains":null}}"#,
        ),
        (
            "T6 every topic field null",
            MonitorUpdateParams {
                topic: Some(MonitorTopicUpdate {
                    include_domains: Patch::Null,
                    exclude_domains: Patch::Null,
                    highlight: Patch::Null,
                    full_content: Patch::Null,
                    include_images: Patch::Null,
                    output_schema: Patch::Null,
                    ..Default::default()
                }),
                ..Default::default()
            },
            r#"{"topic":{"include_domains":null,"exclude_domains":null,"highlight":null,"full_content":null,"include_images":null,"output_schema":null}}"#,
        ),
        (
            "T6 values",
            MonitorUpdateParams {
                topic: Some(MonitorTopicUpdate {
                    query: Some("q".into()),
                    include_domains: Patch::Set(vec![]),
                    include_images: Patch::Set(false),
                    ..Default::default()
                }),
                ..Default::default()
            },
            r#"{"topic":{"query":"q","include_domains":[],"include_images":false}}"#,
        ),
        (
            "page output schema emptied",
            MonitorUpdateParams {
                page: Some(MonitorPageUpdate {
                    output_schema: Patch::Set(vec![]),
                    ..Default::default()
                }),
                ..Default::default()
            },
            r#"{"page":{"output_schema":[]}}"#,
        ),
        (
            "T7",
            MonitorUpdateParams {
                webhook: Patch::Set(MonitorWebhookUpdate {
                    rotate_secret: Some(true),
                    ..Default::default()
                }),
                ..Default::default()
            },
            r#"{"webhook":{"rotate_secret":true}}"#,
        ),
        ("empty", MonitorUpdateParams::default(), "{}"),
        (
            "every top-level field",
            MonitorUpdateParams {
                status: Some(MonitorStatus::Active),
                name: Patch::Set("n".into()),
                condition: Patch::Set("c".into()),
                page: Some(MonitorPageUpdate {
                    urls: Some(vec!["https://example.com/".into()]),
                    ..Default::default()
                }),
                schedule: Some(MonitorSchedule {
                    interval: Some("1d".into()),
                    ..Default::default()
                }),
                webhook: Patch::Set(MonitorWebhookUpdate {
                    url: Some("https://example.com/h".into()),
                    ..Default::default()
                }),
                email: Patch::Set(MonitorEmailParams {
                    to: vec!["a@example.com".into()],
                }),
                metadata: Patch::Set(meta),
                ..Default::default()
            },
            r#"{"status":"active","name":"n","condition":"c","page":{"urls":["https://example.com/"]},"schedule":{"interval":"1d"},"webhook":{"url":"https://example.com/h"},"email":{"to":["a@example.com"]},"metadata":{"k":"v"}}"#,
        ),
    ];
    for (name, params, want) in cases {
        let (server, c) = stub(200, &fixture("update_pause")).await;
        c.monitors().update("m", &params).await.unwrap();
        assert_eq!(seen(&server).await[0].2, want, "{name}");
    }
}

fn topic() -> MonitorCreateParams {
    MonitorCreateParams::topic("q")
}

fn page(urls: Vec<String>) -> MonitorCreateParams {
    MonitorCreateParams::page(urls)
}

fn field(name: &str) -> MonitorOutputSchemaField {
    MonitorOutputSchemaField::new(name, MonitorFieldType::String)
}

async fn assert_invalid<T: std::fmt::Debug>(
    server: &MockServer,
    result: Result<T, Error>,
    want: &str,
    case: &str,
) {
    match result {
        Err(Error::Validation { field, .. }) => assert_eq!(field, want, "{case}"),
        other => panic!("{case}: {other:?}, want a validation error for {want}"),
    }
    assert!(
        server.received_requests().await.unwrap().is_empty(),
        "{case}"
    );
}

#[tokio::test]
async fn v_create_validation() {
    let urls = |n: usize| {
        (0..n)
            .map(|i| format!("https://a.com/{i}"))
            .collect::<Vec<_>>()
    };
    let meta = |n: usize| {
        (0..n)
            .map(|i| (format!("k{i}"), "v".to_owned()))
            .collect::<BTreeMap<_, _>>()
    };
    let cases: Vec<(&str, MonitorCreateParams, &str)> = vec![
        (
            "V2",
            MonitorCreateParams {
                topic: None,
                ..topic()
            },
            "topic",
        ),
        (
            "V3",
            MonitorCreateParams {
                page: None,
                ..page(urls(1))
            },
            "page",
        ),
        ("V4 blank", MonitorCreateParams::topic("  "), "topic.query"),
        (
            "V4 long",
            MonitorCreateParams::topic("é".repeat(501)),
            "topic.query",
        ),
        ("V5 empty", page(vec![]), "page.urls"),
        ("V5 11", page(urls(11)), "page.urls"),
        (
            "V6 scheme",
            page(vec!["ftp://a.com".into()]),
            "page.urls[0]",
        ),
        (
            "V6 bytes",
            page(vec![format!("https://a.com/{}", "é".repeat(1100))]),
            "page.urls[0]",
        ),
        ("V6 host", page(vec!["https://".into()]), "page.urls[0]"),
        (
            "V6 control",
            page(vec!["https://exa\tmple.com/x".into()]),
            "page.urls[0]",
        ),
        // The URL parser repairs an empty authority to example.com, but the raw string is what is sent.
        (
            "V6 empty authority",
            page(vec!["https:///example.com/x".into()]),
            "page.urls[0]",
        ),
        (
            "V6 backslash authority",
            page(vec!["https://\\example.com/x".into()]),
            "page.urls[0]",
        ),
        (
            "V12 empty authority",
            MonitorCreateParams {
                webhook: Some(MonitorWebhookParams {
                    url: "https:///a.com/h".into(),
                }),
                ..topic()
            },
            "webhook.url",
        ),
        (
            "V7 items",
            MonitorCreateParams {
                topic: Some(MonitorTopicOptions {
                    query: "q".into(),
                    output_schema: vec![field("f"); 21],
                    ..Default::default()
                }),
                ..topic()
            },
            "topic.output_schema",
        ),
        (
            "V7 name",
            MonitorCreateParams {
                page: Some(MonitorPageOptions {
                    urls: urls(1),
                    output_schema: vec![field(&"f".repeat(65))],
                }),
                ..page(urls(1))
            },
            "page.output_schema[0].field_name",
        ),
        (
            "V8",
            MonitorCreateParams {
                name: Some("n".repeat(257)),
                ..topic()
            },
            "name",
        ),
        (
            "V9",
            MonitorCreateParams {
                condition: Some("c".repeat(1001)),
                ..topic()
            },
            "condition",
        ),
        (
            "V10 pairs",
            MonitorCreateParams {
                metadata: meta(9),
                ..topic()
            },
            "metadata",
        ),
        (
            "V10 key",
            MonitorCreateParams {
                metadata: BTreeMap::from([("k".repeat(17), "v".into())]),
                ..topic()
            },
            "metadata",
        ),
        (
            "V10 value",
            MonitorCreateParams {
                metadata: BTreeMap::from([("k".into(), "v".repeat(513))]),
                ..topic()
            },
            "metadata",
        ),
        (
            "V11 empty",
            MonitorCreateParams {
                email: Some(MonitorEmailParams { to: vec![] }),
                ..topic()
            },
            "email.to",
        ),
        (
            "V11 6",
            MonitorCreateParams {
                email: Some(MonitorEmailParams {
                    to: vec!["a@b.co".into(); 6],
                }),
                ..topic()
            },
            "email.to",
        ),
        (
            "V12",
            MonitorCreateParams {
                webhook: Some(MonitorWebhookParams {
                    url: "http://a.com/h".into(),
                }),
                ..topic()
            },
            "webhook.url",
        ),
        (
            "V13",
            MonitorCreateParams {
                schedule: Some(MonitorSchedule {
                    interval: Some("1h".into()),
                    cron: Some("0 * * * *".into()),
                    ..Default::default()
                }),
                ..topic()
            },
            "schedule",
        ),
    ];
    for (name, params, want) in cases {
        let (server, c) = stub(200, &fixture("get")).await;
        assert_invalid(&server, c.monitors().create(&params).await, want, name).await;
    }
}

#[tokio::test]
async fn v_other_validation() {
    let (server, c) = stub(200, &fixture("get")).await;
    let m = c.monitors();
    let list = |limit, page_no, cursor: Option<&str>| MonitorListParams {
        limit,
        page_no,
        cursor: cursor.map(Into::into),
        ..Default::default()
    };
    assert_invalid(
        &server,
        m.list(&list(Some(0), None, None)).await,
        "limit",
        "V14 0",
    )
    .await;
    assert_invalid(
        &server,
        m.list(&list(Some(101), None, None)).await,
        "limit",
        "V14 101",
    )
    .await;
    let runs = MonitorListRunsParams {
        limit: Some(101),
        ..Default::default()
    };
    assert_invalid(
        &server,
        m.list_runs("mon_1", &runs).await,
        "limit",
        "V14 runs",
    )
    .await;
    let events = MonitorListEventsParams {
        limit: Some(21),
        ..Default::default()
    };
    assert_invalid(
        &server,
        m.list_events("mon_1", &events).await,
        "limit",
        "V14 events",
    )
    .await;
    assert_invalid(
        &server,
        m.list(&list(None, Some(2), Some("c"))).await,
        "page_no",
        "V15 both",
    )
    .await;
    assert_invalid(
        &server,
        m.list(&list(None, Some(0), None)).await,
        "page_no",
        "V15 0",
    )
    .await;
    assert_invalid(
        &server,
        m.list(&list(None, Some(10_001), None)).await,
        "page_no",
        "V15 10001",
    )
    .await;
    let update = |p: MonitorUpdateParams| p;
    let cases: Vec<(&str, MonitorUpdateParams, &str)> = vec![
        (
            "V16",
            update(MonitorUpdateParams {
                webhook: Patch::Set(MonitorWebhookUpdate {
                    url: Some("http://a.com/h".into()),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            "webhook.url",
        ),
        (
            "update topic.query blank",
            MonitorUpdateParams {
                topic: Some(MonitorTopicUpdate {
                    query: Some(" ".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            "topic.query",
        ),
        (
            "update page.urls empty",
            MonitorUpdateParams {
                page: Some(MonitorPageUpdate {
                    urls: Some(vec![]),
                    ..Default::default()
                }),
                ..Default::default()
            },
            "page.urls",
        ),
        (
            "update schedule without a mode",
            MonitorUpdateParams {
                schedule: Some(MonitorSchedule {
                    timezone: Some("UTC".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            "schedule",
        ),
        (
            "update schedule with a blank mode",
            MonitorUpdateParams {
                schedule: Some(MonitorSchedule {
                    interval: Some(" ".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            "schedule",
        ),
        (
            "update metadata pairs",
            MonitorUpdateParams {
                metadata: Patch::Set((0..9).map(|i| (format!("k{i}"), "v".to_owned())).collect()),
                ..Default::default()
            },
            "metadata",
        ),
        (
            "update condition too long",
            MonitorUpdateParams {
                condition: Patch::Set("c".repeat(1001)),
                ..Default::default()
            },
            "condition",
        ),
    ];
    for (name, params, want) in cases {
        assert_invalid(&server, m.update("mon_1", &params).await, want, name).await;
    }
}

#[tokio::test]
async fn p_path_parameters() {
    let (server, c) = stub(200, &fixture("get")).await;
    let m = c.monitors();
    assert_invalid(&server, m.get("").await, "monitor_id", "P1 empty").await;
    assert_invalid(&server, m.delete("  ").await, "monitor_id", "P1 blank").await;
    assert_invalid(&server, m.get_run("mon_1", "").await, "run_id", "P1 run").await;
    assert_invalid(&server, m.get(".").await, "monitor_id", "dot").await;
    assert_invalid(&server, m.trigger("..").await, "monitor_id", "dotdot").await;
    assert_invalid(
        &server,
        m.get_run("mon_1", "..").await,
        "run_id",
        "dotdot run",
    )
    .await;
    m.get("a/../b?x#y z").await.unwrap();
    assert_eq!(
        seen(&server).await,
        vec![get("GET", "/monitors/a%2F..%2Fb%3Fx%23y%20z")]
    );
}

#[tokio::test]
async fn e1_error_code() {
    let (server, c) = stub(409, &fixture("trigger_409")).await;
    let e = c.monitors().trigger("mon_1").await.unwrap_err();
    let api = e.as_api().expect("an API error");
    assert_eq!(api.status, 409);
    assert_eq!(api.code, Some(409_101.0));
    assert_eq!(
        api.request_id.as_deref(),
        Some("20261130073827906BRWE5WBQCB")
    );
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

// S1: the secret never shows in Debug output, but stays readable and serializable.
#[tokio::test]
async fn s1_webhook_secret_is_masked() {
    let body = fixture("update_add_webhook");
    let (_server, c) = stub(200, &body).await;
    let params = MonitorUpdateParams {
        webhook: Patch::Set(MonitorWebhookUpdate {
            url: Some("https://example.com/h".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let r = c.monitors().update("mon_1", &params).await.unwrap();
    let secret = r
        .data
        .as_ref()
        .unwrap()
        .webhook
        .as_ref()
        .unwrap()
        .secret
        .clone()
        .unwrap();
    assert!(secret.expose().starts_with("octen_whsec_"));
    let tail = &secret.expose()["octen_whsec_".len()..][..16];
    assert!(body.contains(tail), "the fixture carries the secret");
    for printed in [format!("{r:?}"), format!("{r:#?}"), format!("{secret:?}")] {
        assert!(!printed.contains(tail), "secret printed: {printed}");
    }
    assert_eq!(r.raw_json(), body.as_bytes());
    assert!(serde_json::to_string(&r).unwrap().contains(secret.expose()));
}

// Each write passes the non-idempotent flag, and reads keep retrying.
#[tokio::test]
async fn writes_are_not_retried_reads_are() {
    for (name, want) in [
        ("create", 1),
        ("update", 1),
        ("delete", 1),
        ("trigger", 1),
        ("get", 2),
        ("list", 2),
        ("list_runs", 2),
        ("get_run", 2),
        ("list_events", 2),
    ] {
        let server = MockServer::start().await;
        Mock::given(wiremock::matchers::any())
            .respond_with(ResponseTemplate::new(502))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(wiremock::matchers::any())
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(fixture("trigger"), "application/json"),
            )
            .mount(&server)
            .await;
        let c = Client::builder()
            .api_key("test-key")
            .base_url(server.uri())
            .max_retries(1)
            .build()
            .unwrap();
        let m = c.monitors();
        let result = match name {
            "create" => m.create(&topic()).await.map(drop),
            "update" => m
                .update("mon_1", &MonitorUpdateParams::default())
                .await
                .map(drop),
            "delete" => m.delete("mon_1").await.map(drop),
            "trigger" => m.trigger("mon_1").await.map(drop),
            "get" => m.get("mon_1").await.map(drop),
            "list" => m.list(&MonitorListParams::default()).await.map(drop),
            "list_runs" => m
                .list_runs("mon_1", &MonitorListRunsParams::default())
                .await
                .map(drop),
            "get_run" => m.get_run("mon_1", "run_1").await.map(drop),
            _ => m
                .list_events("mon_1", &MonitorListEventsParams::default())
                .await
                .map(drop),
        };
        assert_eq!(result.is_err(), want == 1, "{name}: {result:?}");
        assert_eq!(
            server.received_requests().await.unwrap().len(),
            want,
            "{name}"
        );
    }
}

// A create or update body that does not decode still holds the secret: Error's Debug output must not print it.
#[tokio::test]
async fn decode_error_debug_hides_the_body() {
    let body = fixture("update_add_webhook").replacen(
        r#""notifications_7d":"#,
        r#""notifications_7d":"many","x":"#,
        1,
    );
    assert!(body.contains("many"), "the fixture changed");
    let (_server, c) = stub(200, &body).await;
    let err = c
        .monitors()
        .update("mon_1", &MonitorUpdateParams::default())
        .await
        .unwrap_err();
    let tail = "000G40O40K30E209"; // start of the docs test secret used in the fixtures
    assert!(body.contains(tail));
    for printed in [format!("{err:?}"), format!("{err:#?}"), err.to_string()] {
        assert!(!printed.contains(tail), "secret printed: {printed}");
    }
    match err {
        Error::Decode { body: raw, .. } => assert_eq!(raw, body.as_bytes()),
        other => panic!("{other:?}"),
    }
}

// Other API errors carry the body too: a secret in it must not reach logs either.
#[tokio::test]
async fn api_errors_mask_webhook_secrets() {
    let secret = "octen_whsec_000G40O40K30E209185GO38E1S8124GJ2GAHC5OO34D1M70T3OFG";
    let tail = "000G40O40K30E209";
    let cases = [
        (
            200,
            format!(
                r#"{{"code":5001,"msg":"failed for {secret}","data":{{"webhook":{{"secret":"{secret}"}}}}}}"#
            ),
        ),
        (502, format!("upstream said {secret}")),
    ];
    for (status, body) in cases {
        let (_server, c) = stub(status, &body).await;
        let err = c
            .monitors()
            .update("mon_1", &MonitorUpdateParams::default())
            .await
            .unwrap_err();
        let api = err.as_api().expect("an API error");
        for printed in [
            format!("{err:?}"),
            err.to_string(),
            api.message.clone(),
            String::from_utf8_lossy(&api.body).into_owned(),
        ] {
            assert!(
                !printed.contains(tail),
                "{status}: secret printed: {printed}"
            );
        }
    }
}
