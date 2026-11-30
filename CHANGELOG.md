# Changelog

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
