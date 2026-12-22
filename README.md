# octen

Official Rust SDK for the [Octen](https://docs.octen.ai) API. It is asynchronous (Tokio), and needs Rust 1.85 or newer.

It covers thirteen endpoints: Web Search, Web Search Premier, Broad Search, News Search, Business Search, Pulse Search, Place Search, Image Search, Video Search (invite-only beta), Design Search, Extract, Embedding and VL Embedding, plus the [Search Agent API](#search-agent-api), the nine operations of the [Monitor API](#monitor-api) and webhook signature verification.

- [Install](#install)
- [Quick start](#quick-start)
- [Methods](#methods)
- [Search Agent API](#search-agent-api)
- [Monitor API](#monitor-api)
- [Client options](#client-options)
- [Local validation](#local-validation)
- [Errors](#errors)
- [Retries and timeouts](#retries-and-timeouts)
- [Differences from the other SDKs](#differences-from-the-other-sdks)
- [Versioning](#versioning)
- [Development](#development)

## Install

```sh
cargo add octen
cargo add tokio --features macros,rt-multi-thread
```

## Quick start

```rust,no_run
use octen::{Client, SearchParams};

#[tokio::main]
async fn main() -> Result<(), octen::Error> {
    let client = Client::from_env()?; // reads OCTEN_API_KEY; or Client::new("sk-...")
    let resp = client.search().search(&SearchParams::new("rust async runtimes")).await?;
    for r in resp.data.and_then(|d| d.results).unwrap_or_default() {
        println!("{} {}", r.title.unwrap_or_default(), r.url.unwrap_or_default());
    }
    Ok(())
}
```

Request structs have public fields, `Default`, and a constructor for the required input; set the rest with struct update syntax. Every response field is an `Option`: the server may leave a field out, and new fields never break decoding. `raw_json()` returns the body exactly as received, including fields this SDK does not model, and `request_id` identifies the call when you contact support.

## Methods

| Method | Endpoint |
|---|---|
| `client.search().search(&SearchParams)` | `POST /search` |
| `client.search().search_premier(&SearchParams)` | `POST /search-premier` |
| `client.search().broad_search(&BroadSearchParams)` | `POST /broad-search` |
| `client.search().news_search(&NewsSearchParams)` | `POST /news-search` |
| `client.search().business_search(&BusinessSearchParams)` | `POST /business-search` |
| `client.search().pulse_search(&PulseSearchParams)` | `POST /pulse-search` |
| `client.place_search().search(&PlaceSearchParams)` | `POST /place-search` |
| `client.image_search().search(&ImageSearchParams)` | `POST /image-search` |
| `client.video_search().search(&VideoSearchParams)` | `POST /video-search` |
| `client.design_search().search(&DesignSearchParams)` | `POST /design-search` |
| `client.extract().extract(&ExtractParams)` | `POST /extract` |
| `client.embedding().create(&EmbeddingParams)` | `POST /embedding` |
| `client.vl_embedding().create(&VlEmbeddingParams)` | `POST /vl-embedding` |
| `client.monitors().create(&MonitorCreateParams)` | `POST /monitors` |
| `client.monitors().list(&MonitorListParams)` | `GET /monitors` |
| `client.monitors().get(monitor_id)` | `GET /monitors/{id}` |
| `client.monitors().update(monitor_id, &MonitorUpdateParams)` | `PATCH /monitors/{id}` |
| `client.monitors().delete(monitor_id)` | `DELETE /monitors/{id}` |
| `client.monitors().trigger(monitor_id)` | `POST /monitors/{id}/trigger` |
| `client.monitors().list_runs(monitor_id, &MonitorListRunsParams)` | `GET /monitors/{id}/runs` |
| `client.monitors().get_run(monitor_id, run_id)` | `GET /monitors/{id}/runs/{run_id}` |
| `client.monitors().list_events(monitor_id, &MonitorListEventsParams)` | `GET /monitors/{id}/events` |

```rust,no_run
use octen::*;

# async fn run(client: Client) -> Result<(), Error> {
// Web Search, with filters
let web = client.search().search(&SearchParams {
    count: Some(5),
    result_type: Some(ResultType::Dynamic), // only relevant results, up to count
    time_range: Some(TimeRange::Month),
    include_domains: vec!["docs.rs".into()],
    language: vec![Language::En],
    ..SearchParams::new("tokio select macro")
}).await?;

// Broad Search: the query expands into several searches (default timeout 120 s)
let broad = client.search().broad_search(&BroadSearchParams {
    max_queries: Some(3),
    search_options: Some(WebSearchOptions { count: Some(5), ..Default::default() }),
    ..BroadSearchParams::new("vector database benchmarks")
}).await?;

// News, Business and Pulse Search take a query in the same way
let news = client.search().news_search(&NewsSearchParams::new("chip export rules")).await?;
let business = client.search().business_search(&BusinessSearchParams::new("Octen")).await?;
for entity in business.data.and_then(|d| d.entities).unwrap_or_default() {
    match entity {
        BusinessEntity::Company(c) => println!("company {:?}", c.name),
        BusinessEntity::Person(p) => println!("person {:?}", p.name),
        other => println!("another kind of entity: {other:?}"), // keep a fallback arm
    }
}

// Place Search around a point
let places = client.place_search().search(&PlaceSearchParams {
    places: Some(PlaceCardOptions { sort: Some(PlaceSort::Distance), ..Default::default() }), // nearest first
    latitude: Some(35.6812),
    longitude: Some(139.7671),
    radius: Some(1000),
    ..PlaceSearchParams::new("coffee")
}).await?;

// Image Search by text, by an image URL or by base64 image data
let images = client.image_search().search(&ImageSearchParams::image_url("https://example.com/cat.jpg")).await?;

// Video Search (invite-only beta) and Design Search
let videos = client.video_search().search(&VideoSearchParams::text("how to tie a bowline knot")).await?;
let designs = client.design_search().search(&DesignSearchParams::new("SaaS pricing page")).await?;
let deck = client.design_search().search(&DesignSearchParams::group("a group_id from a result")).await?;

// Extract: one result per URL; match results to your input by url
let pages = client.extract().extract(&ExtractParams {
    format: Some(Format::Markdown),
    include_links: Some(ExtractLinksOptions::default()), // sent as {}: links with the server defaults
    include_html: Some(ExtractHtmlOptions { kind: Some(ExtractHtmlType::Raw) }), // each page's HTML in item.html
    include_brand: Some(ExtractBrandOptions::default()), // sent as {}: each page's brand in item.brand
    ..ExtractParams::new(["https://octen.ai/", "https://docs.octen.ai/"])
}).await?;
for item in pages.data.and_then(|d| d.results).unwrap_or_default() {
    match item.status.as_deref() {
        Some("success") => println!("{:?}: {} chars", item.url, item.full_content.unwrap_or_default().len()),
        _ => println!("{:?} failed: {:?}", item.url, item.error_message), // not billed
    }
}

// Embedding: one vector per text, matched by index
let emb = client.embedding().create(&EmbeddingParams {
    model: Some(EmbeddingModel::OctenEmbedding4B),
    dimension: Some(1024),
    input_type: Some(InputType::Query), // Document, or unset, for the texts you index
    ..EmbeddingParams::new(["What is vector search?"])
}).await?;

// VL Embedding: text, images and video in one vector space
let vl = client.vl_embedding().create(&VlEmbeddingParams {
    enable_fusion: Some(true), // one fused vector instead of one per item
    ..VlEmbeddingParams::new(
        VlEmbeddingModel::OctenVlEmbedding,
        vec![
            VlEmbeddingContent::Text("Outdoor tent, 3-4 person".into()),
            VlEmbeddingContent::Image("https://example.com/tent.jpg".into()), // a public URL or base64 data
        ],
    )
}).await?;
# let _ = (web, broad, news, places, images, videos, designs, deck, emb, vl);
# Ok(()) }
```

Notes on individual endpoints:

- **Result type.** `result_type` on Web Search and Web Search Premier, and inside Broad Search's `search_options`, is `Standard` (the default) or `Dynamic`, which returns only relevant results up to `count` and adjusts the highlight length per result. Web Search echoes the type used in `meta.result_type`.
- **User location.** `user_location` on Web Search, Web Search Premier, Image Search and inside Broad Search's `search_options` is the approximate location of the user: a `UserLocation` (the same type as `PlaceUserLocation`) with `location_type`, `city`, `region`, `country` (a two-letter ISO 3166-1 alpha-2 code or a country name) and `timezone`, all optional. An unrecognized `country`, a `timezone` that is not an IANA name, or a `city`, `region` or `country` over 100 characters comes back as a 400.
- **Place Search.** `PlaceCardOptions::mode` is `Standard` (the default) or `Lite`, and `sort` is `Relevance` (the default) or `Distance`, which sorts from nearest to farthest and requires `latitude` and `longitude`.
- **Video Search** is an invite-only beta; a key without access gets a 403.
- **Design Search** needs a query unless `images.group_id` is set. `DesignSearchParams::group` returns the images of a page or deck in order, but only as many as `images.count` (5 by default, at most 100): set it from the `group.total` of a result to get the whole group. `design_facts` and `group.master` are maps decided by the server.
- **Business Search** entities decode by `type` into `Company` or `Person`; any other or missing type decodes as `Other` with the entity's JSON, so new types never break decoding. `records` returns passages from SEC filings that match the query (on by default on the server; set `records: Some(BusinessRecordOptions { enable: Some(false), ..Default::default() })` to turn them off). Each record's `facts` is a map whose fields vary by form type. `include_domains`, `exclude_domains` and `language` filter `results` only, not entity cards or records.
- **Extract.** A call can succeed while some URLs fail (`status` is `failed` with an `error_message`); failed URLs are not billed. With `query`, each result carries `highlights` instead of `full_content`. `mode` is `Standard` (the default), `Advanced` (slower, more expensive, for pages that are hard to reach) or `Auto`; `resolved_mode` is the mode a URL is billed at, and `meta.usage.successful_by_mode` counts them. The body's `timeout` (1 to 60 s, 30 by default) bounds each URL on the server; it is not the HTTP timeout, which the SDK derives from it (see [Retries and timeouts](#retries-and-timeouts)). `include_html` returns each successful page's HTML in `html.content`. `ExtractHtmlType::Raw` (the default; `ExtractHtmlOptions::default()` is sent as `{}`, which means the same) returns the HTML as fetched; `Sanitized` removes scripts and script-related content such as inline event handlers and keeps everything else. Up to 10 MiB is returned per URL, cut from the end beyond that, and a request returns at most 50 MiB of HTML, after which the remaining URLs come back without it; a result without HTML has no `html`, and `meta.warning` names the URL and the reason. `include_brand` is sent as `{}` and returns the brand information detected on each successful page in `brand`: name, color scheme, logo, colors, fonts and the detection confidence. Detection can take longer, so raise `timeout` accordingly. A successful result without a brand has no `brand`, and `meta.warning` names the URL. HTML and brand information are not billed separately. The client asks for gzip and decodes it; the decoded body is held in memory whole, and `raw_json()` keeps a copy, so a batch with HTML can hold about twice its size.
- **Embedding.** `results[i].index` is the position in `input`. Texts longer than 10,000 characters are cut by the server, which says so in `meta.warning`.
- **VL Embedding.** The server must be able to fetch an image or video URL; when it cannot, it answers with a 400 (`Invalid params.` or `Video is not reachable`). A long video can take longer than the default 30 s: set a timeout for that call. Each result's `result_type` is `vl` or `fusion`, returned as sent.

## Search Agent API

The Search Agent answers a question with cited sources, as Markdown or as JSON that matches your schema. `create` submits a task and returns its `task_id` right away; `get` reads the task until `status` is `succeeded`, `failed` or `cancelled`.

```rust,no_run
use octen::*;

# async fn run(client: Client) -> Result<(), Error> {
let question = SearchAgentMessage::new(SearchAgentRole::User, "Who won the 2025 Nobel Prize in Physics?");
let task = client
    .search_agent()
    .create(&SearchAgentCreateParams {
        tier: Some(SearchAgentTier::Low),
        ..SearchAgentCreateParams::new(vec![question])
    })
    .await?;
let id = task.task_id.unwrap_or_default();
let mut result = client.search_agent().get(&id).await?;
while matches!(result.status.as_deref(), Some("queued" | "running")) {
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    result = client.search_agent().get(&id).await?;
}
let answer = result.choices.as_deref().unwrap_or_default().first().and_then(|c| c.message.as_ref());
match answer {
    Some(message) => {
        println!("{}", message.content.as_deref().unwrap_or_default());
        for a in message.annotations.as_deref().unwrap_or_default() {
            println!("{:?}", a.url_citation.as_ref().and_then(|c| c.url.as_deref()));
        }
    }
    None => println!("{:?} {:?}", result.status, result.error),
}
# Ok(()) }
```

- `tier`: `Auto` (the API default, billed by actual usage), `Low`, `Medium` or `High` (more search depth, cost and time in that order).
- `response_format: Some(SearchAgentResponseFormat::JsonSchema { schema })` returns the answer as JSON text in `message.content`; `schema` must have a top-level `"type": "object"`.
- `previous_task_id: Some(id)` asks a follow-up in the same conversation.
- A message's content is a string or a `Vec<SearchAgentTextContentBlock>`.
- `create` is retried only on HTTP 429 or a failure to connect, since each call starts a new task. An unknown or expired task id is an `Error::Api` with status 404.

| Method | Endpoint |
|---|---|
| `search_agent().create(&params)` | `POST /v1/agent` |
| `search_agent().get(task_id)` | `GET /v1/agent/{task_id}` |

## Monitor API

A monitor watches a **topic** (new results for a search query) or up to 10 **pages** (changes to their content) on a schedule, and records an event when something worth knowing changes. Events reach you by webhook, by email, or by reading them with `list_events`. Each account can have up to 30 monitors.

```rust,no_run
use octen::*;

# async fn run(client: Client) -> Result<(), Error> {
let m = client
    .monitors()
    .create(&MonitorCreateParams {
        condition: Some("a substantive new development".into()),
        schedule: Some(MonitorSchedule { interval: Some("1d".into()), ..Default::default() }),
        ..MonitorCreateParams::topic("solid-state battery breakthroughs")
    })
    .await?;
let id = m.data.and_then(|d| d.monitor_id).unwrap_or_default();

let events = client
    .monitors()
    .list_events(&id, &MonitorListEventsParams { limit: Some(20), ..Default::default() })
    .await?;
for e in events.data.and_then(|d| d.events).unwrap_or_default() {
    println!("{:?} {:?} {:?}", e.change_status, e.title, e.url);
}

let pause = MonitorUpdateParams { status: Some(MonitorStatus::Paused), ..Default::default() };
client.monitors().update(&id, &pause).await?; // stop scheduled runs
let resume = MonitorUpdateParams { status: Some(MonitorStatus::Active), ..Default::default() };
client.monitors().update(&id, &resume).await?; // resume them
client.monitors().delete(&id).await?; // can't be undone
# Ok(()) }
```

A page monitor starts from `MonitorCreateParams::page(["https://example.com/"])` instead.

`list_runs` filters with `only_changed` (runs with changes) and `only_notified` (runs that generated events). List methods return `data.next_cursor`; pass it as `cursor` for the next page, and an empty value means the last page. `list` can page by number instead: with `page_no`, `next_cursor` is always empty and `data.total` counts the matching monitors.

**`update` sends only what you set.** `Option` fields left `None` are not sent. `name`, `condition`, `webhook`, `email`, `metadata`, every `topic` field except `query`, and `page.output_schema` are `Patch` values with three states: `Patch::Unchanged` (the default) leaves the field as it is, `Patch::Null` sends `null` to clear it (a `topic` field goes back to its default), and `Patch::Set(v)` sets it. For `name`, `Patch::Null` or an empty string regenerates the name from the updated settings. The type can't be changed: `kind` set to the current type has no effect, and a different one returns `400100`. `webhook: Patch::Set(MonitorWebhookUpdate { rotate_secret: Some(true), ..Default::default() })` rotates the signing secret without changing the URL; changing only the URL of an existing webhook keeps its secret and returns none. A replacement `schedule` needs `interval` or `cron`.

**Writes are not retried after they may have been sent.** `create`, `update`, `delete` and `trigger` are retried only on HTTP 429 or a failure to connect: the API has no idempotency key, so a retried `create` could leave two monitors. After a timeout or a 5xx on one of them, check with `get` or `list` before trying again.

**Local checks** (`Error::Validation` before sending, with `field` naming the path): a topic monitor has `topic` and a page monitor `page`; `topic.query` is not blank and is at most 500 characters; `page.urls` has 1 to 10 http(s) URLs of at most 2048 bytes, each with a host and no control characters; an output schema has at most 20 fields with names up to 64 characters; `name` is at most 256 and `condition` at most 1000 characters; `metadata` has at most 8 pairs, keys up to 16 and values up to 512 characters; `email.to` has 1 to 5 addresses; a webhook URL is https; `schedule` has `interval` or `cron`, not both; `limit` is 1 to 100 (1 to 20 for events); `page_no` is 1 to 10000 and not combined with `cursor`; ids are not blank, `.` or `..`, and are escaped in the path.

**Common error codes** (`ApiError::code`): `409101` a run is still in progress (`trigger`), `409103` the monitor is paused (`trigger`; resume it first), `409102` a concurrent update conflicted (safe to retry yourself), `429101` less than 3 seconds since the last manual trigger, `404101` the monitor does not exist.

**Verifying webhooks.** With a webhook, `create` (or `update` adding one, or rotating the secret) returns `data.webhook.secret` once. Store it and verify each delivery against the raw request body:

```rust,no_run
use octen::webhook::{self, HeaderMap};

fn handle(body: &[u8], headers: &HeaderMap, secret: &str) -> u16 {
    if webhook::verify(body, headers, secret, webhook::DEFAULT_TOLERANCE).is_err() {
        return 401; // do not process it
    }
    let Ok(payload) = serde_json::from_slice::<octen::MonitorWebhookPayload>(body) else {
        return 400;
    };
    // One delivery per run: deduplicate on (monitor_id, run_id).
    println!("{:?} {:?}", payload.monitor_id, payload.run_id);
    204
}
```

`webhook::verify` checks `X-Octen-Signature` (HMAC-SHA256, compared in constant time) and rejects an `X-Octen-Timestamp` further than the tolerance from now (`DEFAULT_TOLERANCE` is the documented 300 seconds). It needs no client or API key. `HeaderMap` is the `http` 1.x type that reqwest re-exports, so the headers of a hyper or axum request can be passed as they are; with a framework that has its own header type, such as Actix Web, copy `X-Octen-Signature` and `X-Octen-Timestamp` into a `HeaderMap` first. The secret is a `WebhookSecret`, whose `Debug` output is masked so it does not end up in logs; read it with `expose()`. A response's `Debug` output shows the size of its raw body, not the body. In run items and events, `changed` maps each output schema field to its change; `previous` and `current` are `serde_json::Value` because they can be a JSON string, number or boolean.

## Client options

```rust,no_run
use std::time::Duration;
use octen::{Client, RequestOptions, SearchParams};

# async fn run() -> Result<(), octen::Error> {
let client = Client::builder()
    .api_key("sk-...")                   // default: $OCTEN_API_KEY; build fails if neither is set
    .base_url("https://api.octen.ai")    // default shown
    .timeout(Duration::from_secs(60))    // per attempt; applies to every endpoint once set
    .max_retries(3)                      // default 3 (at most 4 requests)
    .header("x-trace-id", "abc")         // sent with every request; must not be x-api-key
    .build()?;

// Per call: a timeout or headers for the calls made through this handle
let opts = RequestOptions::new().timeout(Duration::from_secs(120)).header("x-trace-id", "def");
client.search().with_options(opts).search(&SearchParams::new("hello")).await?;
# Ok(()) }
```

- `Client` is cheap to clone; clones share one connection pool.
- The API key is trimmed and sent only in the `x-api-key` header. The `User-Agent` is `octen-rust-sdk/<version>`.
- Redirects are not followed, so the key cannot be forwarded to another host; a redirect is reported as an `Error::Api` saying so.
- Proxies come from the `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY` and `NO_PROXY` environment variables. Operating-system proxy settings are not read.
- `http_client_builder(reqwest::ClientBuilder)` builds the HTTP client from your builder, for custom TLS, proxies or pooling. The SDK sets it to follow no redirects; a timeout you set on it applies on top of the SDK's and is never retried.
- Invalid options (no key, a base URL that is not an absolute http(s) URL or that has credentials, a query or a fragment, a zero timeout, an invalid header name, a header value or key with a control character other than tab) make `build()` return an `Error::Validation` whose `field` names the option. A bad per-call option is returned by the call the same way.

## Local validation

Before sending anything the SDK checks only the required inputs, and reports a problem as `Error::Validation` with the offending `field`:

- `query` must not be blank on the endpoints that take one; Design Search needs a non-blank `query` or `images.group_id`.
- Image Search and Video Search need exactly one input in `inputs` (`inputs`), and its value must not be blank (`inputs[0].data`, or `inputs[0]` for an image).
- Extract needs 1 to 20 URLs (`urls`), each non-blank and at most 2048 characters, counted as Unicode code points (`urls[1]` names the offending one).
- Embedding needs 1 to 1000 texts (`input`), none blank (`input[2]`), because the server accepts and bills a blank text.
- VL Embedding needs 1 to 20 items (`input.contents`), none blank (`input.contents[0]`).
- `latitude`, `longitude` and `fps` must be finite: JSON has no NaN or infinity.
- Monitor requests have more checks, taken from the spec: see [Monitor API](#monitor-api).

Value ranges (such as `count`, `dimension` or the number of images) are left to the server, which answers most out-of-range values with a 400. Extract is the exception for two fields: the server moves an out-of-range `timeout` or `max_age_seconds` to the nearest bound instead: `timeout` to 1 to 60 s, and `max_age_seconds` to at least 300, so a smaller value can still return a cached copy. Enum fields are typed, so only documented values can be sent.

## Errors

| Situation | Error |
|---|---|
| A non-2xx response, or a 2xx whose body is not a usable result | `Error::Api(ApiError)` |
| An attempt exceeded its timeout | `Error::Timeout { timeout }` |
| A network failure, or a timeout set on a custom HTTP client (`source` is the `reqwest::Error`, whose `is_timeout()` is true) | `Error::Connection { source }` |
| Rejected before sending | `Error::Validation { field, message }` |
| A successful response that does not fit the typed response | `Error::Decode { source, body, request_id }`: the call was billed, do not retry it; the data is in `body` |

`ApiError` has `status`, `code` (the body's numeric `code`), `message`, `request_id`, `retry_after` and `body` (the raw bytes), and `is_authentication()` (401), `is_permission_denied()` (403), `is_bad_request()` (400, 422), `is_rate_limited()` (429) and `is_server_error()` (500 and above).

A 2xx response counts as a failure when its body is not a non-empty JSON object, or when it carries a numeric `code` other than 0. `message` is the body's `msg`, `message`, `detail` or `error` (the first non-empty string; when `error` is an object, the same keys inside it), else the first 500 UTF-16 code units of the body, else `HTTP <status>`. `request_id` comes from the `x-request-id` header, else the body. `retry_after` is set for 429 responses with a valid `Retry-After`, rounded up to whole seconds.

```rust,no_run
# async fn run(client: octen::Client) {
match client.search().search(&octen::SearchParams::new("hello")).await {
    Ok(resp) => println!("{}", resp.request_id),
    Err(octen::Error::Api(e)) if e.is_rate_limited() => println!("slow down: {:?}", e.retry_after),
    Err(octen::Error::Api(e)) => println!("{} {} ({:?})", e.status, e.message, e.request_id),
    Err(octen::Error::Timeout { timeout }) => println!("timed out after {timeout:?}"),
    Err(e) => println!("{e}"),
}
# }
```

## Retries and timeouts

**Retried automatically** (up to `max_retries` times, 3 by default): HTTP 408, 429, 500, 502, 503 and 504, and errors while establishing the connection, which never reached the server. Waits are `1 s * 2^(n-1)` before retry `n`, plus up to 25% jitter, at most 60 s; a `Retry-After` (seconds or an HTTP date) is honoured on 429 and 503, and if it asks for more than 60 s the call stops with the error. Every retry sends the same request body.

**Not retried:** an SDK timeout (the server may have finished and billed the request), a timeout of the HTTP client itself, a connection that failed after the request was sent, and any other status. Monitor writes (`create`, `update`, `delete`, `trigger`) are not retried on 408 or 5xx either: only on 429 or a failure to connect (see [Monitor API](#monitor-api)). Dropping the future cancels the call. The SDK makes every retry itself: the HTTP client's own retries are turned off, also on a builder passed to `http_client_builder`.

**Timeouts** cover each attempt, from connecting to reading the whole body. The call's `RequestOptions` timeout wins, then the client's `timeout`, then the endpoint default: 30 s; 120 s for Broad Search; for Extract, the per-URL `timeout` clamped to 1 to 60 s (30 s when unset) plus 90 s, so 120 s by default and 150 s with `timeout: Some(60)`. A client timeout shorter than that also applies to Extract and can stop it while the server is still working; set a per-call timeout in that case.

**Double billing.** The API has no idempotency keys yet. A gateway that answers 408, 502, 503 or 504 after the backend succeeded makes the retry bill again, and a connection that drops while the response is written leaves a billed call that looks failed. For billing-sensitive jobs use `max_retries(0)` and retry yourself.

## Differences from the other SDKs

Behaviour matches the Python (`octen-py` 0.13.1), TypeScript and Go SDKs, with these differences:

| Area | Python | TypeScript / Go | Rust |
|---|---|---|---|
| Local checks | Also value ranges (such as `count`) and enum values | Required inputs only | Required inputs only; enum fields are typed |
| Image and Video Search input | `query=` or `image_url=` keywords | Raw `inputs` | Raw `inputs`, built with `ImageSearchParams::text`, `image_url` or `image_data` |
| Embedding | Also sends `truncation` when passed, which the server ignores; helpers such as `embed_query` | The request body as in the API reference | The request body as in the API reference |
| Retried network errors | All, by default | Failures before the request is sent | Failures while establishing the connection |
| Proxies | Environment | Environment (Go), runtime defaults (TypeScript) | Environment variables only |
| Cancellation | — | `AbortSignal` / `context.Context` | Drop the future |
| Blocking client | Yes | — | No; asynchronous only |
| Clearing a field in a Monitor update | `None` (leave it out with the `NOT_GIVEN` default) | `null` / `octen.Null[T]()` | `Patch::Null` (`Patch::Unchanged` by default) |
| Search Agent call | `client.search_agent.create(messages, tier=..., ...)` with keyword arguments | The request body as in the API reference | The request body as in the API reference; `role`, `tier` and `response_format` are typed |

## Versioning

The crate follows semantic versioning; before 1.0 a minor release may contain incompatible changes, listed in [CHANGELOG.md](CHANGELOG.md). The minimum supported Rust version is 1.85 and is checked in CI; raising it is a minor-version change.

## Development

```sh
cargo test                                   # unit, contract and mock-server tests
OCTEN_LIVE=1 OCTEN_LIVE_VIDEO=1 OCTEN_LIVE_MONITOR=1 OCTEN_LIVE_SEARCH_AGENT=1 OCTEN_API_KEY=... \
  cargo test --test live -- --ignored --test-threads=1   # production API, billed; creates and deletes monitors
```

`testdata/openapi.json` is a snapshot of the public OpenAPI spec that `tests/contract.rs` checks the request fields, enum values and response examples against. A weekly workflow runs the same tests against the live spec (`OCTEN_SPEC_PATH`) and fails when it has drifted; it never rewrites the snapshot.

Releases are tagged `vX.Y.Z` on `main`; the release workflow checks the tag against `Cargo.toml` and publishes to crates.io.

## License

MIT
