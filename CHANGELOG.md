# Changelog

## 0.7.0

Request and response types now match the public API reference of 2026-12-22; `testdata/openapi.json` is that spec.

### Breaking

- `ExtractParams` has a new public field, `include_brand`, and `PlaceCardOptions` has two, `mode` and `sort`. Code that builds one of them by listing every field no longer compiles; add `..ExtractParams::new(urls)` or `..Default::default()`.

### Added

- Extract `include_brand`: `ExtractBrandOptions::default()`, sent as `{}`, returns the brand information detected on each successful page in `results[].brand`: name, color scheme, logo, colors, fonts and the detection confidence. Detection can take longer, so raise `timeout` accordingly. A successful result without a brand has no `brand`, and `meta.warning` names the URL. New types: `ExtractBrandOptions`, `ExtractBrand`, `ExtractBrandLogo`, `ExtractBrandColors`, `ExtractBrandFont` and `ExtractBrandConfidence`.
- Extract `ExtractHtmlType::Sanitized`: the page's HTML without scripts and script-related content such as inline event handlers.
- Place Search `PlaceCardOptions::mode` (`PlaceMode::Standard` or `PlaceMode::Lite`) and `PlaceCardOptions::sort` (`PlaceSort::Relevance` or `PlaceSort::Distance`, nearest first, which requires `latitude` and `longitude`).

## 0.6.0

### Breaking

- `SearchParams`, `WebSearchOptions` and `ImageSearchParams` have a new public field, `user_location`. Code that builds one of them by listing every field no longer compiles; add `..SearchParams::new(query)`, `..ImageSearchParams::text(query)` (or another constructor) or `..Default::default()`.

### Added

- `user_location` (the approximate location of the user) on Web Search, Web Search Premier, Broad Search (`search_options`) and Image Search: a `UserLocation` with `location_type` (sent as `type`; the only value is `UserLocationType::Approximate`), `city`, `region`, `country` (a two-letter ISO 3166-1 alpha-2 code or a country name) and `timezone`. `UserLocation` is an alias of `PlaceUserLocation`, so a value built for Place Search can be reused as is. Request bodies without it do not change.

## 0.5.0

### Breaking

- `ExtractParams` has a new public field, `include_html`. Code that builds `ExtractParams` by listing every field no longer compiles; add `..ExtractParams::new(urls)` or `..Default::default()`.

### Added

- Extract `include_html`: `ExtractHtmlOptions { kind: Some(ExtractHtmlType::Raw) }` (or `ExtractHtmlOptions::default()`, sent as `{}`, which means the same) returns each successful page's full HTML as fetched in `results[].html.content`. Up to 10 MiB per URL is returned and a request returns at most 50 MiB; a page with no HTML has no `html` and the reason in `meta.warning`. New types: `ExtractHtmlOptions`, `ExtractHtmlType` and `ExtractHtml`.

### Changed

- The client now sends `Accept-Encoding: gzip` on every request and decodes gzip responses (the `gzip` feature of `reqwest`, which adds `async-compression` and `flate2` to the dependency tree). Responses were sent uncompressed before; Extract responses with HTML are the largest gain.

## 0.4.0

### Added

- `client.search_agent()`, the Search Agent API: `create` (`POST /v1/agent`) submits a task with `messages`, `tier`, `response_format` and `previous_task_id`, and `get` (`GET /v1/agent/{task_id}`) reads it. `create` is retried only on HTTP 429 or a failure to connect, since each call starts a new task. `create` checks locally that there is at least one message and that a `json_schema` schema has a top-level `type` of `object`. New types: `SearchAgentCreateParams`, `SearchAgentMessage`, `SearchAgentContent`, `SearchAgentTextContentBlock`, `SearchAgentResponseFormat`, `SearchAgentRole`, `SearchAgentTier`, `SearchAgentResponse` and `SearchAgentTask`.

## 0.3.0

Request and response types now match the public API reference of 2026-12-07; `testdata/openapi.json` is that spec.

### Breaking

- `PlaceCardOptions::max_reviews` is removed: the API reference does not document it.
- `MonitorListRunsParams::only_changes` is replaced by `only_changed` (runs with changes, `items_changed` greater than 0) and `only_notified` (runs that generated events, `items_notified` greater than 0). Until 2026-12-03 the server applied `only_changes` as `only_notified` does now; since then it treats it as `only_changed`.
- `MonitorUpdateParams::name` is a `Patch<String>`: write `Patch::Set(name)` where you wrote `Some(name)`. `Patch::Null` or an empty string regenerates the name.

### Added

- Business Search `records`: `BusinessRecordOptions` (`enable`, `count` from 1 to 20, `sources`) on the request, and `data.records` (`BusinessRecord`, `BusinessRecordEntity`, `BusinessRecordIdentifiers`) on the response.
- `MonitorUpdateParams::kind`, sent as `type`. The type can't be changed: the current type has no effect and a different one returns `400100`.
- `MonitorListItem::pause_reason` and `MonitorRunItemRule::unknown`.

## 0.2.0

- New: `client.monitors()`, the Monitor API, with all nine operations: `create` (`POST /monitors`), `list` (`GET /monitors`), `get`, `update` (`PATCH`), `delete`, `trigger` (`POST /monitors/{id}/trigger`), `list_runs`, `get_run` and `list_events`. Request and response types are checked against the public OpenAPI spec, and the list query parameters too.
- `Patch<T>` gives `update` three states per field: `Unchanged` (not sent, the default), `Null` (clears the field) and `Set`.
- Local checks for Monitor requests (topic and page settings, URL format and length, counts and lengths from the spec, `limit` and `page_no` ranges, ids that are not blank, `.` or `..`) return `Error::Validation` before sending. Ids are escaped as path segments.
- New: `webhook::verify` (and `verify_at`) checks Monitor webhook signatures (HMAC-SHA256, constant-time comparison, `DEFAULT_TOLERANCE` of 300 seconds); failures are a `WebhookError`, which never carries the secret. `MonitorWebhookPayload` types the payload. New dependencies: `hmac` and `sha2`.
- Monitor writes (`create`, `update`, `delete`, `trigger`) are retried only on HTTP 429 or a failure to connect, because the API has no idempotency key. The other endpoints keep their retry policy.
- A webhook secret is a `WebhookSecret` whose `Debug` output is masked, and the `Debug` output of every `Response`, and of `Error::Decode`, now shows the size of the raw body instead of its bytes; the bytes stay in `raw_json()` and in the `body` field.
- GET and DELETE requests, and a POST without a body, are sent without a body or `Content-Type`.
- `ApiError` masks webhook signing secrets (`octen_whsec_…`) in its `message` and `body`, so an error built from a create or update response that could not be used does not carry the secret into logs.
- A URL with an empty host part, such as `https:///example.com` or `https://\example.com`, is rejected locally: the URL parser would repair it, but the string sent is the one given.
- The weekly drift check also covers the Monitor operations and their query parameters. `testdata/openapi.json` is the live spec of 2026-11-30.

## 0.1.0

First release: an asynchronous client for Web Search, Web Search Premier, Broad Search, News Search, Business Search, Pulse Search, Place Search, Image Search, Video Search, Design Search, Extract, Embedding and VL Embedding, with typed requests and responses checked against the public OpenAPI spec, local checks of the required inputs, and the same retry and timeout rules as the Python, TypeScript and Go SDKs.
