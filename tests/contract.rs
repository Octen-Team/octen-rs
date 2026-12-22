//! The request and response types against the OpenAPI spec: testdata/openapi.json, or the file in
//! OCTEN_SPEC_PATH (the weekly drift check points it at the live spec).

use std::collections::{BTreeMap, BTreeSet};

use octen::*;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};

fn spec() -> Value {
    let path = std::env::var("OCTEN_SPEC_PATH").unwrap_or_else(|_| "testdata/openapi.json".into());
    serde_json::from_str(
        &std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}")),
    )
    .unwrap()
}

/// The differences known_diffs.json excuses: a field only the SDK has, or with `"only_in": "spec"`,
/// a spec field the SDK leaves out on purpose.
fn known_diffs() -> BTreeSet<String> {
    let v: Vec<Value> = serde_json::from_str(include_str!("../testdata/known_diffs.json")).unwrap();
    v.iter()
        .map(|d| {
            let path = d["path"].as_str().unwrap();
            match d["only_in"].as_str() {
                Some("spec") => format!("{path}: in spec but not set by the SDK"),
                _ => format!("{path}: in SDK but not in spec"),
            }
        })
        .collect()
}

/// A schema with `$ref` followed and `allOf` members merged.
fn resolve(spec: &Value, schema: &Value) -> Value {
    if let Some(r) = schema.get("$ref").and_then(Value::as_str) {
        let name = r.trim_start_matches("#/components/schemas/");
        return resolve(spec, &spec["components"]["schemas"][name]);
    }
    if let Some(all) = schema.get("allOf").and_then(Value::as_array) {
        // The schema's own properties count too, alongside its allOf members
        let mut merged = json!({"type": "object", "properties": schema.get("properties").cloned().unwrap_or(json!({}))});
        for member in all {
            let m = resolve(spec, member);
            if let Some(props) = m.get("properties").and_then(Value::as_object) {
                for (k, v) in props {
                    merged["properties"][k] = v.clone();
                }
            }
        }
        return merged;
    }
    schema.clone()
}

fn ref_name(schema: &Value) -> String {
    schema["$ref"]
        .as_str()
        .unwrap()
        .trim_start_matches("#/components/schemas/")
        .to_owned()
}

/// An operation: a path for POST, or "METHOD path" for the others (`PATCH /monitors/{id}`).
fn op(operation: &str) -> (String, &str) {
    match operation.split_once(' ') {
        Some((method, path)) => (method.to_ascii_lowercase(), path),
        None => ("post".to_owned(), operation),
    }
}

fn operation<'a>(spec: &'a Value, operation: &str) -> &'a Value {
    let (method, path) = op(operation);
    &spec["paths"][path][method.as_str()]
}

fn request_schema(spec: &Value, operation_name: &str) -> Value {
    operation(spec, operation_name)["requestBody"]["content"]["application/json"]["schema"].clone()
}

fn has_request_body(spec: &Value, operation_name: &str) -> bool {
    operation(spec, operation_name).get("requestBody").is_some()
}

/// Compares the keys of `value` with the schema's properties, level by level; `at` names the
/// position like the entries of known_diffs.json.
/// What a comparison reports: the kinds of the values and the fields the spec lacks, the spec's
/// fields the SDK does not set, or both.
#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Values,
    Coverage,
    Both,
}

fn compare(spec: &Value, schema: &Value, value: &Value, at: &str, diffs: &mut Vec<String>) {
    compare_with(spec, schema, value, at, Scope::Both, diffs);
}

fn compare_with(
    spec: &Value,
    schema: &Value,
    value: &Value,
    at: &str,
    check: Scope,
    diffs: &mut Vec<String>,
) {
    let schema = resolve(spec, schema);
    // `type` is a name or, for a nullable field, a list of names
    let want: Vec<&str> = match schema.get("type") {
        Some(Value::String(t)) => vec![t.as_str()],
        Some(Value::Array(ts)) => ts.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    // The kind of value first: an array where the spec has a string (or the reverse) is drift too
    let ok = want.is_empty()
        || want.iter().any(|t| match *t {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "integer" => value.is_i64() || value.is_u64(),
            "number" => value.is_number(),
            "boolean" => value.is_boolean(),
            "null" => value.is_null(),
            _ => true,
        });
    if !ok {
        let want = want.join(" or ");
        if check != Scope::Coverage {
            diffs.push(format!("{at}: the spec says {want}, the SDK sends {value}"));
        }
        return;
    }
    match value {
        Value::Object(obj) => {
            let Some(props) = schema.get("properties").and_then(Value::as_object) else {
                return;
            };
            let sdk: BTreeSet<&String> = obj.keys().collect();
            let spec_keys: BTreeSet<&String> = props.keys().collect();
            if check != Scope::Coverage {
                for k in sdk.difference(&spec_keys) {
                    diffs.push(format!("{at}.{k}: in SDK but not in spec"));
                }
            }
            if check != Scope::Values {
                for k in spec_keys.difference(&sdk) {
                    diffs.push(format!("{at}.{k}: in spec but not set by the SDK"));
                }
            }
            for (k, v) in obj {
                if let Some(p) = props.get(k) {
                    compare_with(spec, p, v, &format!("{at}.{k}"), check, diffs);
                }
            }
        }
        Value::Array(items) => {
            // Every element on its own for the kinds of its values; the union of the object elements
            // for coverage, so variants with different keys together cover the item schema.
            let mut union = serde_json::Map::new();
            for (i, item) in items.iter().enumerate() {
                if check != Scope::Coverage {
                    compare_with(
                        spec,
                        &schema["items"],
                        item,
                        &format!("{at}[{i}]"),
                        Scope::Values,
                        diffs,
                    );
                }
                if let Value::Object(o) = item {
                    union.extend(o.clone());
                }
            }
            if check != Scope::Values && !union.is_empty() {
                compare_with(
                    spec,
                    &schema["items"],
                    &Value::Object(union),
                    at,
                    Scope::Coverage,
                    diffs,
                );
            }
        }
        _ => {}
    }
}

/// The differences not excused by known_diffs.json; an entry excuses only the difference it
/// records, never a later mismatch at the same path.
fn unexpected<'a>(diffs: &'a [String], known: &BTreeSet<String>) -> Vec<&'a str> {
    diffs
        .iter()
        .filter(|d| !known.contains(*d))
        .map(String::as_str)
        .collect()
}

/// Every request field set, so each property of the spec must appear in the serialized body.
fn full_requests() -> Vec<(&'static str, Value)> {
    let s = |v: &str| Some(v.to_owned());
    let strings = |v: &str| vec![v.to_owned()];
    let highlight = Some(HighlightOptions {
        enable: Some(true),
        max_tokens: Some(100),
    });
    let full_content = Some(FullContentOptions {
        enable: Some(true),
        max_tokens: Some(200),
    });
    let web = SearchParams {
        query: "q".into(),
        result_type: Some(ResultType::Dynamic),
        count: Some(5),
        include_domains: strings("a.com"),
        exclude_domains: strings("b.com"),
        include_text: strings("x"),
        exclude_text: strings("y"),
        time_basis: Some(TimeBasis::Published),
        time_range: Some(TimeRange::Week),
        start_time: s("2026-01-01"),
        end_time: s("2026-02-01"),
        language: vec![Language::En],
        highlight: highlight.clone(),
        full_content: full_content.clone(),
        format: Some(Format::Text),
        safesearch: Some(Safesearch::Strict),
        include_images: Some(true),
        user_location: Some(UserLocation {
            location_type: Some(UserLocationType::Approximate),
            city: s("Paris"),
            region: s("Ile-de-France"),
            country: s("FR"),
            timezone: s("Europe/Paris"),
        }),
    };
    let broad = BroadSearchParams {
        query: "q".into(),
        max_queries: Some(3),
        search_options: Some(WebSearchOptions {
            result_type: Some(ResultType::Standard),
            count: Some(5),
            include_domains: strings("a.com"),
            exclude_domains: strings("b.com"),
            include_text: strings("x"),
            exclude_text: strings("y"),
            time_basis: Some(TimeBasis::Auto),
            time_range: Some(TimeRange::Day),
            start_time: s("2026-01-01"),
            end_time: s("2026-02-01"),
            language: vec![Language::De],
            highlight: highlight.clone(),
            full_content: full_content.clone(),
            format: Some(Format::Markdown),
            safesearch: Some(Safesearch::Off),
            include_images: Some(false),
            user_location: Some(UserLocation {
                location_type: Some(UserLocationType::Approximate),
                city: s("Paris"),
                region: s("Ile-de-France"),
                country: s("FR"),
                timezone: s("Europe/Paris"),
            }),
        }),
    };
    let news = NewsSearchParams {
        query: "q".into(),
        count: Some(5),
        include_domains: strings("a.com"),
        exclude_domains: strings("b.com"),
        time_basis: Some(TimeBasis::Crawled),
        time_range: Some(TimeRange::M),
        start_time: s("2026-01-01"),
        end_time: s("2026-02-01"),
        language: vec![Language::Ja],
        highlight: highlight.clone(),
        full_content: full_content.clone(),
        subjects: Some(NewsSubjectOptions {
            enable: Some(true),
            count: Some(3),
            max_sub_news: Some(2),
        }),
    };
    let business = BusinessSearchParams {
        query: "q".into(),
        count: Some(5),
        include_domains: strings("a.com"),
        exclude_domains: strings("b.com"),
        time_basis: Some(TimeBasis::Published),
        time_range: Some(TimeRange::Year),
        start_time: s("2026-01-01"),
        end_time: s("2026-02-01"),
        language: vec![Language::Zh],
        highlight: highlight.clone(),
        full_content: full_content.clone(),
        entities: Some(BusinessEntityOptions {
            enable: Some(true),
            count: Some(2),
            max_activities: Some(3),
            max_news: Some(4),
        }),
        records: Some(BusinessRecordOptions {
            enable: Some(true),
            count: Some(2),
            sources: vec![BusinessRecordSource::Edgar],
        }),
    };
    let pulse = PulseSearchParams {
        query: "q".into(),
        mode: Some(PulseMode::Lite),
        count: Some(5),
        highlight: highlight.clone(),
        full_content: full_content.clone(),
        safesearch: Some(Safesearch::Strict),
        include_images: Some(true),
    };
    let place = PlaceSearchParams {
        query: "q".into(),
        places: Some(PlaceCardOptions {
            count: Some(3),
            mode: Some(PlaceMode::Lite),
            sort: Some(PlaceSort::Distance),
        }),
        web_search: Some(PlaceWebSearchOptions {
            enable: Some(true),
            count: Some(3),
            highlight: highlight.clone(),
            full_content: full_content.clone(),
            include_domains: strings("a.com"),
            exclude_domains: strings("b.com"),
            language: vec![Language::Fr],
            time_basis: Some(TimeBasis::Auto),
            time_range: Some(TimeRange::W),
            start_time: s("2026-01-01"),
            end_time: s("2026-02-01"),
        }),
        user_location: Some(PlaceUserLocation {
            location_type: Some(UserLocationType::Approximate),
            city: s("Paris"),
            region: s("IDF"),
            country: s("FR"),
            timezone: s("Europe/Paris"),
        }),
        latitude: Some(48.85),
        longitude: Some(2.35),
        radius: Some(1000),
    };
    let image = ImageSearchParams {
        // A text input and an image input, so the keys of both variants are compared
        inputs: vec![
            ImageSearchInput::Text("q".into()),
            ImageSearchInput::ImageUrl("https://e.com/a.jpg".into()),
        ],
        count: Some(5),
        include_domains: strings("a.com"),
        exclude_domains: strings("b.com"),
        safesearch: Some(Safesearch::Off),
        user_location: Some(UserLocation {
            location_type: Some(UserLocationType::Approximate),
            city: s("Paris"),
            region: s("Ile-de-France"),
            country: s("FR"),
            timezone: s("Europe/Paris"),
        }),
    };
    let video = VideoSearchParams {
        count: Some(5),
        time_range: Some(TimeRange::Month),
        start_time: s("2026-01-01"),
        end_time: s("2026-02-01"),
        safesearch: Some(Safesearch::Strict),
        ..VideoSearchParams::text("q")
    };
    let design = DesignSearchParams {
        query: s("pricing page"),
        images: Some(DesignImageOptions {
            enable: Some(true),
            count: Some(4),
            design_facts: Some(true),
            snippet: Some(DesignSnippetOptions {
                enable: Some(true),
                max_tokens: Some(300),
            }),
            group_id: s("g1"),
        }),
        web_search: Some(DesignWebSearchOptions {
            enable: Some(true),
            count: Some(3),
            highlight: highlight.clone(),
            full_content: full_content.clone(),
            include_domains: strings("a.com"),
            exclude_domains: strings("b.com"),
            language: vec![Language::Es],
            time_basis: Some(TimeBasis::Published),
            time_range: Some(TimeRange::Y),
            start_time: s("2026-01-01"),
            end_time: s("2026-02-01"),
        }),
    };
    let extract = ExtractParams {
        mode: Some(ExtractMode::Advanced),
        query: s("pricing"),
        max_age_seconds: Some(300),
        format: Some(Format::Markdown),
        timeout: Some(30),
        include_images: Some(true),
        include_videos: Some(true),
        include_audio: Some(true),
        include_links: Some(ExtractLinksOptions {
            scope: Some(ExtractLinkScope::PreferInternal),
            max_links: Some(10),
        }),
        include_html: Some(ExtractHtmlOptions {
            kind: Some(ExtractHtmlType::Raw),
        }),
        include_brand: Some(ExtractBrandOptions::default()),
        ..ExtractParams::new(["https://a.com"])
    };
    let embedding = EmbeddingParams {
        model: Some(EmbeddingModel::OctenEmbedding4B),
        dimension: Some(8),
        input_type: Some(InputType::Document),
        ..EmbeddingParams::new(["a"])
    };
    let vl = VlEmbeddingParams {
        enable_fusion: Some(true),
        dimension: Some(8),
        fps: Some(0.5),
        instruct: s("Represent the image"),
        ..VlEmbeddingParams::new(
            VlEmbeddingModel::OctenVlEmbedding,
            vec![
                VlEmbeddingContent::Text("a".into()),
                VlEmbeddingContent::Image("https://e.com/a.jpg".into()),
                VlEmbeddingContent::Video("https://e.com/v.mp4".into()),
            ],
        )
    };
    let fields = vec![MonitorOutputSchemaField {
        field_desc: s("d"),
        ..MonitorOutputSchemaField::new("f", MonitorFieldType::Number)
    }];
    // Topic and page both set, so every property shows; the server takes the one `type` names.
    let monitor = MonitorCreateParams {
        topic: Some(MonitorTopicOptions {
            query: "q".into(),
            include_domains: strings("a.com"),
            exclude_domains: strings("b.com"),
            highlight: highlight.clone(),
            full_content: full_content.clone(),
            include_images: Some(true),
            output_schema: fields.clone(),
        }),
        page: Some(MonitorPageOptions {
            urls: strings("https://a.com"),
            output_schema: fields.clone(),
        }),
        name: s("n"),
        condition: s("c"),
        schedule: Some(MonitorSchedule {
            interval: s("1d"),
            cron: s("0 * * * *"),
            timezone: s("UTC"),
        }),
        webhook: Some(MonitorWebhookParams {
            url: "https://a.com/h".into(),
        }),
        email: Some(MonitorEmailParams {
            to: strings("a@b.co"),
        }),
        metadata: [("k".to_owned(), "v".to_owned())].into(),
        ..MonitorCreateParams::topic("q")
    };
    let monitor_update = MonitorUpdateParams {
        status: Some(MonitorStatus::Paused),
        name: Patch::Set("n".into()),
        kind: Some(MonitorType::Topic),
        condition: Patch::Set("c".into()),
        topic: Some(MonitorTopicUpdate {
            query: s("q"),
            include_domains: Patch::Set(strings("a.com")),
            exclude_domains: Patch::Set(strings("b.com")),
            highlight: Patch::Set(highlight.clone().unwrap()),
            full_content: Patch::Set(full_content.clone().unwrap()),
            include_images: Patch::Set(true),
            output_schema: Patch::Set(fields.clone()),
        }),
        page: Some(MonitorPageUpdate {
            urls: Some(strings("https://a.com")),
            output_schema: Patch::Set(fields),
        }),
        schedule: Some(MonitorSchedule {
            interval: s("1d"),
            cron: s("0 * * * *"),
            timezone: s("UTC"),
        }),
        webhook: Patch::Set(MonitorWebhookUpdate {
            url: s("https://a.com/h"),
            rotate_secret: Some(true),
        }),
        email: Patch::Set(MonitorEmailParams {
            to: strings("a@b.co"),
        }),
        metadata: Patch::Set([("k".to_owned(), "v".to_owned())].into()),
    };
    let agent = SearchAgentCreateParams {
        messages: vec![
            SearchAgentMessage::new(SearchAgentRole::System, "Answer briefly."),
            SearchAgentMessage::new(
                SearchAgentRole::User,
                vec![SearchAgentTextContentBlock::new("q")],
            ),
        ],
        previous_task_id: s("agent-1"),
        tier: Some(SearchAgentTier::Low),
        response_format: Some(SearchAgentResponseFormat::JsonSchema {
            schema: json!({"type": "object"}).as_object().unwrap().clone(),
        }),
    };
    let v = |p: &dyn erased::Ser| p.to_value();
    vec![
        ("/monitors", v(&monitor)),
        ("PATCH /monitors/{id}", v(&monitor_update)),
        ("/search", v(&web)),
        ("/search-premier", v(&web)),
        ("/broad-search", v(&broad)),
        ("/news-search", v(&news)),
        ("/business-search", v(&business)),
        ("/pulse-search", v(&pulse)),
        ("/place-search", v(&place)),
        ("/image-search", v(&image)),
        ("/video-search", v(&video)),
        ("/design-search", v(&design)),
        ("/extract", v(&extract)),
        ("/embedding", v(&embedding)),
        ("/vl-embedding", v(&vl)),
        ("/v1/agent", v(&agent)),
    ]
}

mod erased {
    pub trait Ser {
        fn to_value(&self) -> serde_json::Value;
    }
    impl<T: serde::Serialize> Ser for T {
        fn to_value(&self) -> serde_json::Value {
            serde_json::to_value(self).unwrap()
        }
    }
}

#[test]
fn request_fields_match_spec() {
    let spec = spec();
    let known = known_diffs();
    let mut diffs = Vec::new();
    for (path, body) in full_requests() {
        let schema = request_schema(&spec, path);
        compare(&spec, &schema, &body, &ref_name(&schema), &mut diffs);
    }
    let unexpected = unexpected(&diffs, &known);
    assert!(
        unexpected.is_empty(),
        "request fields differ from the spec:\n{unexpected:#?}"
    );
}

// Patch::Null must be a value the spec allows, or clearing a field gets a 400.
#[test]
fn null_patch_fields_match_spec() {
    let spec = spec();
    let body = serde_json::to_value(MonitorUpdateParams {
        name: Patch::Null,
        condition: Patch::Null,
        webhook: Patch::Null,
        email: Patch::Null,
        metadata: Patch::Null,
        ..Default::default()
    })
    .unwrap();
    let schema = request_schema(&spec, "PATCH /monitors/{id}");
    let mut diffs = Vec::new();
    compare_with(
        &spec,
        &schema,
        &body,
        "MonitorUpdateRequest",
        Scope::Values,
        &mut diffs,
    );
    assert!(diffs.is_empty(), "null is not allowed:\n{diffs:#?}");
}

/// The values of the property at `path` (dots between levels) of a request schema, from `enum` or `items.enum`.
fn spec_enum(spec: &Value, schema: &str, path: &str) -> Vec<String> {
    let mut node = resolve(spec, &spec["components"]["schemas"][schema]);
    for key in path.split('.') {
        node = resolve(spec, &node["properties"][key]);
        if node.get("type") == Some(&json!("array")) {
            node = resolve(spec, &node["items"]);
        }
    }
    let values = node["enum"]
        .as_array()
        .unwrap_or_else(|| panic!("{schema}.{path} has no enum"));
    values
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect()
}

fn strs<T: std::fmt::Display>(all: &[T]) -> Vec<String> {
    all.iter().map(ToString::to_string).collect()
}

#[test]
fn enum_values_match_spec() {
    let spec = spec();
    let cases: Vec<(&str, &str, Vec<String>)> = vec![
        ("SearchRequest", "result_type", strs(ResultType::ALL)),
        ("SearchRequest", "time_basis", strs(TimeBasis::ALL)),
        ("SearchRequest", "time_range", strs(TimeRange::ALL)),
        ("SearchRequest", "language", strs(Language::ALL)),
        ("SearchRequest", "format", strs(Format::ALL)),
        ("SearchRequest", "safesearch", strs(Safesearch::ALL)),
        (
            "BroadSearchRequest",
            "search_options.result_type",
            strs(ResultType::ALL),
        ),
        (
            "BroadSearchRequest",
            "search_options.time_basis",
            strs(TimeBasis::ALL),
        ),
        (
            "BroadSearchRequest",
            "search_options.time_range",
            strs(TimeRange::ALL),
        ),
        (
            "BroadSearchRequest",
            "search_options.language",
            strs(Language::ALL),
        ),
        (
            "BroadSearchRequest",
            "search_options.format",
            strs(Format::ALL),
        ),
        (
            "BroadSearchRequest",
            "search_options.safesearch",
            strs(Safesearch::ALL),
        ),
        ("NewsSearchRequest", "time_basis", strs(TimeBasis::ALL)),
        ("NewsSearchRequest", "time_range", strs(TimeRange::ALL)),
        ("NewsSearchRequest", "language", strs(Language::ALL)),
        ("BusinessSearchRequest", "time_basis", strs(TimeBasis::ALL)),
        ("BusinessSearchRequest", "time_range", strs(TimeRange::ALL)),
        ("BusinessSearchRequest", "language", strs(Language::ALL)),
        (
            "BusinessSearchRequest",
            "records.sources",
            strs(BusinessRecordSource::ALL),
        ),
        ("PulseSearchRequest", "mode", strs(PulseMode::ALL)),
        ("PulseSearchRequest", "safesearch", strs(Safesearch::ALL)),
        (
            "PlaceSearchRequest",
            "web_search.language",
            strs(Language::ALL),
        ),
        (
            "PlaceSearchRequest",
            "web_search.time_basis",
            strs(TimeBasis::ALL),
        ),
        (
            "PlaceSearchRequest",
            "web_search.time_range",
            strs(TimeRange::ALL),
        ),
        (
            "PlaceSearchRequest",
            "user_location.type",
            strs(UserLocationType::ALL),
        ),
        (
            "ImageSearchRequest",
            "inputs.type",
            vec!["text".into(), "image".into()],
        ),
        ("ImageSearchRequest", "safesearch", strs(Safesearch::ALL)),
        ("VideoSearchRequest", "inputs.type", vec!["text".into()]),
        ("VideoSearchRequest", "time_range", strs(TimeRange::ALL)),
        ("VideoSearchRequest", "safesearch", strs(Safesearch::ALL)),
        ("PlaceSearchRequest", "places.mode", strs(PlaceMode::ALL)),
        ("PlaceSearchRequest", "places.sort", strs(PlaceSort::ALL)),
        (
            "DesignSearchRequest",
            "web_search.language",
            strs(Language::ALL),
        ),
        (
            "DesignSearchRequest",
            "web_search.time_basis",
            strs(TimeBasis::ALL),
        ),
        (
            "DesignSearchRequest",
            "web_search.time_range",
            strs(TimeRange::ALL),
        ),
        ("ExtractRequest", "mode", strs(ExtractMode::ALL)),
        ("ExtractRequest", "format", strs(Format::ALL)),
        (
            "ExtractRequest",
            "include_links.scope",
            strs(ExtractLinkScope::ALL),
        ),
        (
            "ExtractRequest",
            "include_html.type",
            strs(ExtractHtmlType::ALL),
        ),
        ("EmbeddingRequest", "model", strs(EmbeddingModel::ALL)),
        ("EmbeddingRequest", "input_type", strs(InputType::ALL)),
        ("VLEmbeddingRequest", "model", strs(VlEmbeddingModel::ALL)),
        ("MonitorCreateRequest", "type", strs(MonitorType::ALL)),
        (
            "MonitorCreateRequest",
            "topic.output_schema.field_type",
            strs(MonitorFieldType::ALL),
        ),
        (
            "MonitorCreateRequest",
            "page.output_schema.field_type",
            strs(MonitorFieldType::ALL),
        ),
        ("MonitorUpdateRequest", "status", strs(MonitorStatus::ALL)),
        (
            "MonitorUpdateRequest",
            "topic.output_schema.field_type",
            strs(MonitorFieldType::ALL),
        ),
        ("SearchAgentRequest", "tier", strs(SearchAgentTier::ALL)),
        (
            "SearchAgentRequest",
            "messages.role",
            strs(SearchAgentRole::ALL),
        ),
        (
            "SearchAgentTextContentBlock",
            "type",
            strs(SearchAgentContentType::ALL),
        ),
        (
            "SearchAgentRequest",
            "response_format.type",
            [
                SearchAgentResponseFormat::Text,
                SearchAgentResponseFormat::JsonSchema {
                    schema: Default::default(),
                },
            ]
            .iter()
            .map(|f| {
                serde_json::to_value(f).unwrap()["type"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect(),
        ),
    ];
    let mut diffs = Vec::new();
    for (schema, path, sdk) in cases {
        let spec_values = spec_enum(&spec, schema, path);
        if spec_values != sdk {
            diffs.push(format!(
                "{schema}.{path}: spec {spec_values:?}, SDK {sdk:?}"
            ));
        }
    }
    assert!(
        diffs.is_empty(),
        "enum values differ from the spec:\n{diffs:#?}"
    );
}

/// Decodes the example into `T` and encodes it back: an error, or the example's keys the type dropped.
fn roundtrip<T: DeserializeOwned + Serialize>(example: &Value) -> Result<Vec<String>, String> {
    let decoded: T = serde_json::from_value(example.clone()).map_err(|e| e.to_string())?;
    let encoded = serde_json::to_value(&decoded).unwrap();
    let mut lost = Vec::new();
    lost_keys(example, &encoded, "", &mut lost);
    Ok(lost)
}

fn lost_keys(example: &Value, encoded: &Value, at: &str, lost: &mut Vec<String>) {
    match (example, encoded) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in a {
                if v.is_null() {
                    continue;
                }
                match b.get(k) {
                    None => lost.push(format!("{at}.{k}")),
                    Some(w) => lost_keys(v, w, &format!("{at}.{k}"), lost),
                }
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            for (i, (v, w)) in a.iter().zip(b).enumerate() {
                lost_keys(v, w, &format!("{at}[{i}]"), lost);
            }
        }
        _ => {}
    }
}

type Check = fn(&Value) -> Result<Vec<String>, String>;

/// Every public method: its path and the check of its response examples.
fn contract_table() -> BTreeMap<&'static str, (&'static str, Check)> {
    BTreeMap::from([
        (
            "search().search",
            ("/search", roundtrip::<SearchResponse> as Check),
        ),
        (
            "search().search_premier",
            ("/search-premier", roundtrip::<SearchResponse>),
        ),
        (
            "search().broad_search",
            ("/broad-search", roundtrip::<BroadSearchResponse>),
        ),
        (
            "search().news_search",
            ("/news-search", roundtrip::<NewsSearchResponse>),
        ),
        (
            "search().business_search",
            ("/business-search", roundtrip::<BusinessSearchResponse>),
        ),
        (
            "search().pulse_search",
            ("/pulse-search", roundtrip::<PulseSearchResponse>),
        ),
        (
            "place_search().search",
            ("/place-search", roundtrip::<PlaceSearchResponse>),
        ),
        (
            "image_search().search",
            ("/image-search", roundtrip::<ImageSearchResponse>),
        ),
        (
            "video_search().search",
            ("/video-search", roundtrip::<VideoSearchResponse>),
        ),
        (
            "design_search().search",
            ("/design-search", roundtrip::<DesignSearchResponse>),
        ),
        (
            "extract().extract",
            ("/extract", roundtrip::<ExtractResponse>),
        ),
        (
            "embedding().create",
            ("/embedding", roundtrip::<EmbeddingResponse>),
        ),
        (
            "vl_embedding().create",
            ("/vl-embedding", roundtrip::<VlEmbeddingResponse>),
        ),
        (
            "monitors().create",
            ("/monitors", roundtrip::<MonitorCreateResponse>),
        ),
        (
            "monitors().list",
            ("GET /monitors", roundtrip::<MonitorListResponse>),
        ),
        (
            "monitors().get",
            ("GET /monitors/{id}", roundtrip::<MonitorGetResponse>),
        ),
        (
            "monitors().update",
            ("PATCH /monitors/{id}", roundtrip::<MonitorUpdateResponse>),
        ),
        (
            "monitors().delete",
            ("DELETE /monitors/{id}", roundtrip::<MonitorDeleteResponse>),
        ),
        (
            "monitors().trigger",
            (
                "/monitors/{id}/trigger",
                roundtrip::<MonitorTriggerResponse>,
            ),
        ),
        (
            "monitors().list_runs",
            (
                "GET /monitors/{id}/runs",
                roundtrip::<MonitorRunListResponse>,
            ),
        ),
        (
            "monitors().get_run",
            (
                "GET /monitors/{id}/runs/{run_id}",
                roundtrip::<MonitorRunResponse>,
            ),
        ),
        (
            "monitors().list_events",
            (
                "GET /monitors/{id}/events",
                roundtrip::<MonitorEventListResponse>,
            ),
        ),
        (
            "search_agent().create",
            ("/v1/agent", roundtrip::<SearchAgentResponse>),
        ),
        (
            "search_agent().get",
            ("GET /v1/agent/{task_id}", roundtrip::<SearchAgentTask>),
        ),
    ])
}

fn examples(spec: &Value, path: &str) -> Vec<(String, Value)> {
    let content = &operation(spec, path)["responses"]["200"]["content"]["application/json"];
    let mut out = Vec::new();
    if let Some(ex) = content.get("example") {
        out.push(("example".to_owned(), ex.clone()));
    }
    if let Some(map) = content.get("examples").and_then(Value::as_object) {
        for (name, ex) in map {
            // The SDK does not stream: POST /v1/agent's stream chunk examples are another schema
            if path == "/v1/agent" && name.starts_with("stream") {
                continue;
            }
            out.push((name.clone(), ex["value"].clone()));
        }
    }
    out
}

/// A response with every property of the schema set, built from the schema rather than from its
/// examples, so a changed type or a new field shows even when the examples stay the same. An array
/// whose items are a `oneOf` gets one element per variant.
fn synthesize(spec: &Value, schema: &Value, depth: usize) -> Value {
    assert!(depth < 16, "schema nests too deeply");
    let schema = resolve(spec, schema);
    if let Some(values) = schema.get("enum").and_then(Value::as_array) {
        return values[0].clone();
    }
    if let Some(variants) = schema.get("oneOf").and_then(Value::as_array) {
        return synthesize(spec, &variants[0], depth + 1);
    }
    // OpenAPI 3.1 type lists: the first type that is not null (Monitor field changes list several).
    let kind = match schema.get("type") {
        Some(Value::Array(types)) => types
            .iter()
            .filter_map(Value::as_str)
            .find(|t| *t != "null"),
        other => other.and_then(Value::as_str),
    };
    match kind {
        Some("string") => json!("x"),
        Some("integer") => json!(1),
        Some("number") => json!(1.5),
        Some("boolean") => json!(true),
        Some("array") => {
            let items = resolve(spec, &schema["items"]);
            match items.get("oneOf").and_then(Value::as_array) {
                Some(variants) => Value::Array(
                    variants
                        .iter()
                        .map(|v| synthesize(spec, v, depth + 1))
                        .collect(),
                ),
                None => json!([synthesize(spec, &items, depth + 1)]),
            }
        }
        _ => {
            let mut obj = serde_json::Map::new();
            if let Some(props) = schema.get("properties").and_then(Value::as_object) {
                for (k, v) in props {
                    obj.insert(k.clone(), synthesize(spec, v, depth + 1));
                }
            } else if let Some(extra) = schema.get("additionalProperties").filter(|v| v.is_object())
            {
                obj.insert("k".into(), synthesize(spec, extra, depth + 1));
            }
            Value::Object(obj)
        }
    }
}

#[test]
fn spec_response_schemas_decode() {
    let spec = spec();
    let mut problems = Vec::new();
    for (method, (path, check)) in contract_table() {
        let mut schema =
            &operation(&spec, path)["responses"]["200"]["content"]["application/json"]["schema"];
        // POST /v1/agent answers with a task or, when streaming, a chunk: pick the task by name
        if let Some(variants) = schema
            .get("oneOf")
            .and_then(Value::as_array)
            .filter(|_| path == "/v1/agent")
        {
            let task = variants
                .iter()
                .find(|v| v["$ref"].as_str() == Some("#/components/schemas/SearchAgentResponse"));
            match task {
                Some(v) => schema = v,
                None => {
                    problems.push(format!(
                        "{method} ({path}): no SearchAgentResponse in the oneOf"
                    ));
                    continue;
                }
            }
        }
        let sample = synthesize(&spec, schema, 0);
        match check(&sample) {
            Err(e) => problems.push(format!(
                "{method} ({path}): a response built from the schema does not decode: {e}"
            )),
            Ok(lost) if !lost.is_empty() => problems.push(format!(
                "{method} ({path}): schema fields not modelled: {lost:?}"
            )),
            Ok(_) => {}
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn spec_examples_decode() {
    let spec = spec();
    let mut problems = Vec::new();
    for (method, (path, check)) in contract_table() {
        let exs = examples(&spec, path);
        if exs.is_empty() {
            problems.push(format!("{method} ({path}): the spec has no 200 example"));
        }
        for (name, ex) in exs {
            match check(&ex) {
                Err(e) => problems.push(format!("{path} example {name}: does not decode: {e}")),
                Ok(lost) if !lost.is_empty() => problems.push(format!(
                    "{path} example {name}: fields not modelled: {lost:?}"
                )),
                Ok(_) => {}
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

// A new method must be added to the contract table (and so to these checks); the list below is
// the public surface, kept by hand like Go's TestContractCoversEverySDKMethod.
#[test]
fn contract_table_covers_every_method() {
    let methods = [
        "search().search",
        "search().search_premier",
        "search().broad_search",
        "search().news_search",
        "search().business_search",
        "search().pulse_search",
        "place_search().search",
        "image_search().search",
        "video_search().search",
        "design_search().search",
        "extract().extract",
        "embedding().create",
        "vl_embedding().create",
        "monitors().create",
        "monitors().list",
        "monitors().get",
        "monitors().update",
        "monitors().delete",
        "monitors().trigger",
        "monitors().list_runs",
        "monitors().get_run",
        "monitors().list_events",
        "search_agent().create",
        "search_agent().get",
    ];
    let spec = spec();
    let table = contract_table();
    let listed: BTreeSet<&str> = methods.into_iter().collect();
    let covered: BTreeSet<&str> = table.keys().copied().collect();
    assert_eq!(listed, covered);
    // Operations without a request body (GET, DELETE, trigger) have nothing to send.
    let paths: BTreeSet<&str> = table
        .values()
        .map(|(p, _)| *p)
        .filter(|p| has_request_body(&spec, p))
        .collect();
    let requests: BTreeSet<&str> = full_requests().into_iter().map(|(p, _)| p).collect();
    assert_eq!(
        paths, requests,
        "every method needs a full request in request_fields_match_spec"
    );
}

// The comparator itself: a wrong kind in any array element is reported, even when a later element
// has the same property with the right kind.
#[test]
fn compare_checks_every_array_element() {
    let spec = json!({});
    let schema = json!({"type": "array", "items": {"type": "object", "properties": {"type": {"type": "string"}, "url": {"type": "string"}}}});
    let value = json!([{"type": ["text"]}, {"type": "image", "url": "u"}]);
    let mut diffs = Vec::new();
    compare(&spec, &schema, &value, "X", &mut diffs);
    assert!(
        diffs
            .iter()
            .any(|d| d.starts_with("X[0].type: the spec says string")),
        "{diffs:?}"
    );
    // Coverage still uses every element: url comes from the second one
    assert!(!diffs.iter().any(|d| d.contains("url")), "{diffs:?}");
}

// A known difference excuses only what it records, a field missing from the spec, not later type drift.
#[test]
fn known_diffs_excuse_only_missing_fields() {
    let known = BTreeSet::from([
        "A.b: in SDK but not in spec".to_owned(),
        "A.s: in spec but not set by the SDK".to_owned(),
    ]);
    let diffs = vec![
        "A.b: in SDK but not in spec".to_owned(),
        "A.b: the spec says string, the SDK sends 1".to_owned(),
        "A.c: in SDK but not in spec".to_owned(),
        "A.s: in spec but not set by the SDK".to_owned(),
        "A.t: in spec but not set by the SDK".to_owned(),
    ];
    assert_eq!(
        unexpected(&diffs, &known),
        vec![
            "A.b: the spec says string, the SDK sends 1",
            "A.c: in SDK but not in spec",
            "A.t: in spec but not set by the SDK"
        ]
    );
}

/// The required properties of a schema, its allOf members' included.
fn required(spec: &Value, schema: &Value) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut stack = vec![schema.clone()];
    while let Some(s) = stack.pop() {
        if let Some(r) = s.get("$ref").and_then(Value::as_str) {
            stack.push(
                spec["components"]["schemas"][r.trim_start_matches("#/components/schemas/")]
                    .clone(),
            );
            continue;
        }
        for name in s
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            out.insert(name.as_str().unwrap().to_owned());
        }
        stack.extend(
            s.get("allOf")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
        );
    }
    out
}

/// The smallest request each method can send: its constructor alone.
fn minimal_requests() -> Vec<(&'static str, Value)> {
    let v = |p: &dyn erased::Ser| p.to_value();
    vec![
        ("/search", v(&SearchParams::new("q"))),
        ("/search-premier", v(&SearchParams::new("q"))),
        ("/broad-search", v(&BroadSearchParams::new("q"))),
        ("/news-search", v(&NewsSearchParams::new("q"))),
        ("/business-search", v(&BusinessSearchParams::new("q"))),
        ("/pulse-search", v(&PulseSearchParams::new("q"))),
        ("/place-search", v(&PlaceSearchParams::new("q"))),
        ("/image-search", v(&ImageSearchParams::text("q"))),
        ("/video-search", v(&VideoSearchParams::text("q"))),
        ("/design-search", v(&DesignSearchParams::new("q"))),
        ("/extract", v(&ExtractParams::new(["https://a.com"]))),
        ("/embedding", v(&EmbeddingParams::new(["a"]))),
        (
            "/vl-embedding",
            v(&VlEmbeddingParams::new(
                VlEmbeddingModel::OctenVlEmbedding,
                vec![VlEmbeddingContent::Text("a".into())],
            )),
        ),
        ("/monitors", v(&MonitorCreateParams::topic("q"))),
        (
            "/monitors",
            v(&MonitorCreateParams::page(["https://a.com"])),
        ),
        ("PATCH /monitors/{id}", v(&MonitorUpdateParams::default())),
        (
            "/v1/agent",
            v(&SearchAgentCreateParams::new(vec![
                SearchAgentMessage::new(SearchAgentRole::User, "q"),
            ])),
        ),
    ]
}

/// The required properties `value` lacks, level by level through nested objects and arrays.
fn missing_required(spec: &Value, schema: &Value, value: &Value, at: &str, out: &mut Vec<String>) {
    let resolved = resolve(spec, schema);
    match value {
        Value::Object(obj) => {
            for name in required(spec, schema) {
                if !obj.contains_key(&name) {
                    out.push(format!(
                        "{at}.{name} is required by the spec but not sent by default"
                    ));
                }
            }
            if let Some(props) = resolved.get("properties").and_then(Value::as_object) {
                for (k, v) in obj {
                    if let Some(p) = props.get(k) {
                        missing_required(spec, p, v, &format!("{at}.{k}"), out);
                    }
                }
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                missing_required(spec, &resolved["items"], item, &format!("{at}[{i}]"), out);
            }
        }
        _ => {}
    }
}

/// Each nested option object as `Default` sends it (usually `{}`), so a field the spec makes required
/// inside it shows too.
fn minimal_nested_requests() -> Vec<(&'static str, Value)> {
    let v = |p: &dyn erased::Ser| p.to_value();
    vec![
        (
            "/search",
            v(&SearchParams {
                highlight: Some(HighlightOptions::default()),
                full_content: Some(FullContentOptions::default()),
                ..SearchParams::new("q")
            }),
        ),
        (
            "/broad-search",
            v(&BroadSearchParams {
                search_options: Some(WebSearchOptions::default()),
                ..BroadSearchParams::new("q")
            }),
        ),
        (
            "/news-search",
            v(&NewsSearchParams {
                subjects: Some(NewsSubjectOptions::default()),
                ..NewsSearchParams::new("q")
            }),
        ),
        (
            "/business-search",
            v(&BusinessSearchParams {
                entities: Some(BusinessEntityOptions::default()),
                ..BusinessSearchParams::new("q")
            }),
        ),
        (
            "/place-search",
            v(&PlaceSearchParams {
                places: Some(PlaceCardOptions::default()),
                web_search: Some(PlaceWebSearchOptions::default()),
                user_location: Some(PlaceUserLocation::default()),
                ..PlaceSearchParams::new("q")
            }),
        ),
        (
            "/design-search",
            v(&DesignSearchParams {
                images: Some(DesignImageOptions {
                    snippet: Some(DesignSnippetOptions::default()),
                    ..Default::default()
                }),
                web_search: Some(DesignWebSearchOptions::default()),
                ..DesignSearchParams::new("q")
            }),
        ),
        (
            "/extract",
            v(&ExtractParams {
                include_links: Some(ExtractLinksOptions::default()),
                include_html: Some(ExtractHtmlOptions::default()),
                include_brand: Some(ExtractBrandOptions::default()),
                ..ExtractParams::new(["https://a.com"])
            }),
        ),
        (
            "/monitors",
            v(&MonitorCreateParams {
                topic: Some(MonitorTopicOptions {
                    highlight: Some(HighlightOptions::default()),
                    full_content: Some(FullContentOptions::default()),
                    output_schema: vec![MonitorOutputSchemaField::new(
                        "f",
                        MonitorFieldType::String,
                    )],
                    ..Default::default()
                }),
                schedule: Some(MonitorSchedule::default()),
                webhook: Some(MonitorWebhookParams::default()),
                email: Some(MonitorEmailParams::default()),
                ..MonitorCreateParams::topic("q")
            }),
        ),
        // The update webhook is left out: the spec requires its url, but the server also takes
        // rotate_secret alone (see testdata/known_diffs.json).
        (
            "PATCH /monitors/{id}",
            v(&MonitorUpdateParams {
                topic: Some(MonitorTopicUpdate::default()),
                page: Some(MonitorPageUpdate::default()),
                schedule: Some(MonitorSchedule::default()),
                email: Patch::Set(MonitorEmailParams::default()),
                ..Default::default()
            }),
        ),
    ]
}

// A field the spec makes required must be sent by the smallest request too, at every level, or every
// such call gets a 400.
#[test]
fn minimal_requests_send_required_fields() {
    let spec = spec();
    let mut missing = Vec::new();
    for (path, body) in minimal_requests()
        .into_iter()
        .chain(minimal_nested_requests())
    {
        let schema = request_schema(&spec, path);
        missing_required(&spec, &schema, &body, path, &mut missing);
    }
    assert!(missing.is_empty(), "{missing:#?}");
    let paths: BTreeSet<&str> = minimal_requests().into_iter().map(|(p, _)| p).collect();
    let all: BTreeSet<&str> = contract_table()
        .values()
        .map(|(p, _)| *p)
        .filter(|p| has_request_body(&spec, p))
        .collect();
    assert_eq!(paths, all, "every method needs a minimal request");
}

// create() refuses a json_schema whose schema is not an object; the spec states that rule only in prose.
#[test]
fn json_schema_object_rule_matches_spec() {
    let spec = spec();
    let desc = spec["components"]["schemas"]["SearchAgentResponseFormat"]["properties"]["schema"]
        ["description"]
        .as_str()
        .unwrap_or_default();
    assert!(
        desc.contains("top-level `type` must be `object`"),
        "the rule changed: {desc:?}"
    );
}

// compare() does not follow a oneOf, so each content shape create() sends must fit one branch.
#[test]
fn search_agent_content_matches_spec() {
    let spec = spec();
    let content = &spec["components"]["schemas"]["SearchAgentMessage"]["properties"]["content"];
    let branches = content["oneOf"].as_array().cloned().unwrap_or_default();
    let samples = [
        serde_json::to_value(SearchAgentContent::from("q")).unwrap(),
        serde_json::to_value(SearchAgentContent::from(vec![
            SearchAgentTextContentBlock::new("q"),
        ]))
        .unwrap(),
        serde_json::to_value(SearchAgentContent::from(vec![
            SearchAgentTextContentBlock {
                text: None,
                ..SearchAgentTextContentBlock::new("")
            },
        ]))
        .unwrap(),
    ];
    let misfits: Vec<&Value> = samples
        .iter()
        .filter(|sample| {
            !branches.iter().any(|b| {
                let mut diffs = Vec::new();
                compare_with(&spec, b, sample, "content", Scope::Values, &mut diffs);
                missing_required(&spec, b, sample, "content", &mut diffs);
                diffs.is_empty()
            })
        })
        .collect();
    assert!(
        misfits.is_empty(),
        "no branch of SearchAgentMessage.content takes {misfits:?}"
    );
}

// create() leaves out `stream` and relies on the API default being false (a queued task, not a stream).
#[test]
fn search_agent_stream_defaults_to_false() {
    let spec = spec();
    let stream = &spec["components"]["schemas"]["SearchAgentRequest"]["properties"]["stream"];
    assert_eq!(
        stream["default"],
        json!(false),
        "the stream default changed: {stream}"
    );
}
