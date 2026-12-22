//! Calls the production API and is billed. The tests are ignored by default; run them with
//! `OCTEN_LIVE=1 OCTEN_API_KEY=… cargo test --test live -- --ignored --test-threads=1`. Without
//! OCTEN_LIVE=1 and a key they fail rather than pass, so a run cannot succeed without calling the API.
//! Video Search is an invite-only beta: its test also needs OCTEN_LIVE_VIDEO=1 and a key with access.
//! The Search Agent tests also need OCTEN_LIVE_SEARCH_AGENT=1.

use std::time::Instant;

use octen::*;

// Public CC0 media the API could fetch on 2026-11-26.
const IMAGE: &str =
    "https://interactive-examples.mdn.mozilla.net/media/cc0-images/grapefruit-slice-332-332.jpg";
const VIDEO: &str = "https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4";

fn live_client() -> Client {
    let key = std::env::var("OCTEN_API_KEY").unwrap_or_default();
    assert!(
        std::env::var("OCTEN_LIVE").as_deref() == Ok("1") && !key.trim().is_empty(),
        "live tests need OCTEN_LIVE=1 and OCTEN_API_KEY"
    );
    Client::new(key).unwrap()
}

fn require<D, M>(resp: &Response<D, M>) -> &D {
    assert!(!resp.request_id.is_empty(), "empty request_id");
    println!("request_id={}", resp.request_id);
    resp.data.as_ref().expect("response has no data")
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_search() {
    let p = SearchParams {
        count: Some(1),
        ..SearchParams::new("Octen search API")
    };
    let resp = live_client().search().search(&p).await.unwrap();
    assert!(!require(&resp)
        .results
        .as_deref()
        .unwrap_or_default()
        .is_empty());
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_search_premier() {
    let p = SearchParams {
        count: Some(1),
        ..SearchParams::new("Octen search API")
    };
    let resp = live_client().search().search_premier(&p).await.unwrap();
    require(&resp);
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_broad_search() {
    let p = BroadSearchParams {
        max_queries: Some(1),
        ..BroadSearchParams::new("AI search APIs compared")
    };
    let resp = live_client().search().broad_search(&p).await.unwrap();
    assert!(!require(&resp)
        .search_results
        .as_deref()
        .unwrap_or_default()
        .is_empty());
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_news_search() {
    let p = NewsSearchParams {
        count: Some(1),
        ..NewsSearchParams::new("artificial intelligence")
    };
    let resp = live_client().search().news_search(&p).await.unwrap();
    require(&resp);
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_business_search() {
    let p = BusinessSearchParams {
        count: Some(1),
        ..BusinessSearchParams::new("Apple Inc")
    };
    let resp = live_client().search().business_search(&p).await.unwrap();
    require(&resp);
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_pulse_search() {
    let p = PulseSearchParams {
        count: Some(1),
        ..PulseSearchParams::new("Octen search API")
    };
    let resp = live_client().search().pulse_search(&p).await.unwrap();
    require(&resp);
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_place_search() {
    let p = PlaceSearchParams {
        places: Some(PlaceCardOptions {
            count: Some(1),
            ..Default::default()
        }),
        web_search: Some(PlaceWebSearchOptions {
            enable: Some(false),
            ..Default::default()
        }),
        latitude: Some(35.6812),
        longitude: Some(139.7671),
        radius: Some(1000),
        ..PlaceSearchParams::new("coffee")
    };
    let resp = live_client().place_search().search(&p).await.unwrap();
    assert!(!require(&resp)
        .places
        .as_deref()
        .unwrap_or_default()
        .is_empty());
}

/// The distances of coffee shops around the center of Seattle; the calls differ only in `places`.
async fn place_distances(places: PlaceCardOptions) -> Vec<i64> {
    let p = PlaceSearchParams {
        places: Some(places),
        latitude: Some(47.6062),
        longitude: Some(-122.3321),
        ..PlaceSearchParams::new("coffee shop")
    };
    let resp = live_client().place_search().search(&p).await.unwrap();
    let places = require(&resp).places.clone().unwrap_or_default();
    // The API leaves out fields it cannot resolve
    let distances = places.iter().filter_map(|p| p.distance).collect();
    println!("places={} distances={distances:?}", places.len());
    assert!(!places.is_empty());
    distances
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_place_search_sort_distance() {
    let twenty = || PlaceCardOptions {
        count: Some(20),
        ..Default::default()
    };
    let control = place_distances(twenty()).await;
    assert!(
        !control.is_sorted(),
        "inconclusive: the default order is already nearest first"
    );
    let p = PlaceCardOptions {
        sort: Some(PlaceSort::Distance),
        ..twenty()
    };
    let got = place_distances(p).await;
    assert!(got.is_sorted() && got.first() != got.last(), "{got:?}");
}

// The reference does not say how lite results differ, so this shows only that the value is accepted.
#[tokio::test]
#[ignore = "calls the production API"]
async fn live_place_search_mode_lite() {
    let p = PlaceCardOptions {
        count: Some(3),
        mode: Some(PlaceMode::Lite),
        ..Default::default()
    };
    place_distances(p).await;
}

// The SDK leaves this rule to the server, whose 400 names the field.
#[tokio::test]
#[ignore = "calls the production API"]
async fn live_place_search_sort_distance_needs_coordinates() {
    let p = PlaceSearchParams {
        places: Some(PlaceCardOptions {
            sort: Some(PlaceSort::Distance),
            ..Default::default()
        }),
        ..PlaceSearchParams::new("coffee shop")
    };
    let e = live_client().place_search().search(&p).await.unwrap_err();
    let api = e.as_api().unwrap_or_else(|| panic!("{e:?}"));
    println!("request_id={:?} msg={:?}", api.request_id, api.message);
    assert!(
        api.status == 400 && api.message.contains("places.sort"),
        "{api:?}"
    );
}

// Searching by a well-known Commons photo finds that photo again, which a text query need not.
#[tokio::test]
#[ignore = "calls the production API"]
async fn live_image_search_by_url() {
    let p = ImageSearchParams {
        count: Some(2),
        ..ImageSearchParams::image_url(
            "https://upload.wikimedia.org/wikipedia/commons/a/a3/June_odd-eyed-cat.jpg",
        )
    };
    let resp = live_client().image_search().search(&p).await.unwrap();
    let results = require(&resp).results.clone().unwrap_or_default();
    let found = results.iter().any(|r| {
        let text = format!(
            "{} {}",
            r.url.as_deref().unwrap_or(""),
            r.source_page.as_deref().unwrap_or("")
        );
        text.to_lowercase().contains("odd-eyed")
    });
    assert!(found, "no result points at the input photo: {results:?}");
}

#[tokio::test]
#[ignore = "calls the production API; Video Search also needs OCTEN_LIVE_VIDEO=1"]
async fn live_video_search() {
    assert_eq!(
        std::env::var("OCTEN_LIVE_VIDEO").as_deref(),
        Ok("1"),
        "Video Search needs OCTEN_LIVE_VIDEO=1 and a key with beta access"
    );
    let p = VideoSearchParams {
        count: Some(1),
        ..VideoSearchParams::text("how to tie a bowline knot")
    };
    let resp = live_client().video_search().search(&p).await.unwrap();
    require(&resp);
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_design_search() {
    let p = DesignSearchParams {
        images: Some(DesignImageOptions {
            count: Some(2),
            ..Default::default()
        }),
        ..DesignSearchParams::new("pricing page")
    };
    let resp = live_client().design_search().search(&p).await.unwrap();
    assert!(!require(&resp)
        .images
        .as_deref()
        .unwrap_or_default()
        .is_empty());
}

/// One call with `user_location`, returning the request ID. The API validates the field on these
/// four endpoints (checked against production on 2026-12-17), so a 400 naming it proves it was sent.
async fn user_location_call(endpoint: &str, loc: UserLocation) -> Result<String, Error> {
    let c = live_client();
    let q = "best coffee shops";
    Ok(match endpoint {
        "search" => {
            let p = SearchParams {
                count: Some(1),
                user_location: Some(loc),
                ..SearchParams::new(q)
            };
            c.search().search(&p).await?.request_id
        }
        "search_premier" => {
            let p = SearchParams {
                count: Some(1),
                user_location: Some(loc),
                ..SearchParams::new(q)
            };
            c.search().search_premier(&p).await?.request_id
        }
        "broad_search" => {
            let p = BroadSearchParams {
                max_queries: Some(1),
                search_options: Some(WebSearchOptions {
                    count: Some(1),
                    user_location: Some(loc),
                    ..Default::default()
                }),
                ..BroadSearchParams::new(q)
            };
            c.search().broad_search(&p).await?.request_id
        }
        "image_search" => {
            let p = ImageSearchParams {
                count: Some(1),
                user_location: Some(loc),
                ..ImageSearchParams::text("coffee shop interior")
            };
            c.image_search().search(&p).await?.request_id
        }
        other => panic!("unknown endpoint {other}"),
    })
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_user_location() {
    let s = |v: &str| Some(v.to_owned());
    let invalid = [
        (
            UserLocation {
                country: s("asdf"),
                ..Default::default()
            },
            "user_location.country must be an ISO 3166-1 alpha-2 code",
        ),
        (
            UserLocation {
                timezone: s("Mars/Olympus"),
                ..Default::default()
            },
            "user_location.timezone must be an IANA time zone name",
        ),
        (
            UserLocation {
                city: Some("a".repeat(101)),
                ..Default::default()
            },
            "user_location.city must be at most 100 characters",
        ),
    ];
    let valid = UserLocation {
        location_type: Some(UserLocationType::Approximate),
        city: s("San Francisco"),
        region: s("California"),
        country: s("US"),
        timezone: s("America/Los_Angeles"),
    };
    for endpoint in ["search", "search_premier", "broad_search", "image_search"] {
        for (loc, want) in &invalid {
            let e = user_location_call(endpoint, loc.clone()).await.unwrap_err();
            let api = e.as_api().unwrap_or_else(|| panic!("{endpoint}: {e:?}"));
            println!(
                "{endpoint} invalid status={} request_id={:?} msg={:?}",
                api.status, api.request_id, api.message
            );
            assert!(
                api.status == 400 && api.message.contains(want),
                "{endpoint}: {api:?}, want 400 containing {want:?}"
            );
        }
        let start = Instant::now();
        let rid = user_location_call(endpoint, valid.clone()).await.unwrap();
        assert!(!rid.is_empty(), "{endpoint}: empty request_id");
        println!(
            "{endpoint} valid request_id={rid} elapsed_ms={}",
            start.elapsed().as_millis()
        );
    }
}

// One URL that cannot resolve between two that work: the call succeeds and only that URL fails.
#[tokio::test]
#[ignore = "calls the production API"]
async fn live_extract() {
    let (a, broken, b) = (
        "https://en.wikipedia.org/wiki/Web_scraping",
        "https://octen-sdk-live-check.invalid/",
        "https://octen.ai/",
    );
    let resp = live_client()
        .extract()
        .extract(&ExtractParams::new([a, broken, b]))
        .await
        .unwrap();
    let results = require(&resp).results.clone().unwrap_or_default();
    let by_url = |u: &str| {
        results
            .iter()
            .find(|r| r.url.as_deref() == Some(u))
            .unwrap_or_else(|| panic!("no result for {u}"))
    };
    for u in [a, b] {
        let r = by_url(u);
        assert_eq!(r.status.as_deref(), Some("success"), "{u}: {r:?}");
        assert!(
            r.full_content.as_deref().unwrap_or("").len() > 200,
            "{u}: short content"
        );
    }
    let r = by_url(broken);
    assert_eq!(r.status.as_deref(), Some("failed"));
    assert!(!r.error_message.as_deref().unwrap_or("").is_empty());
    let usage = resp
        .meta
        .as_ref()
        .and_then(|m| m.usage.as_ref())
        .expect("usage");
    assert_eq!(
        (usage.total_urls, usage.successful_urls),
        (Some(3), Some(2))
    );
}

/// Extracts one URL that must succeed, and returns its result and `meta.warning`.
async fn extract_one(url: &str, p: ExtractParams) -> (ExtractResult, String) {
    let p = ExtractParams {
        urls: vec![url.to_owned()],
        timeout: Some(60),
        ..p
    };
    let resp = live_client().extract().extract(&p).await.unwrap();
    let r = require(&resp).results.clone().unwrap_or_default().remove(0);
    assert_eq!(r.status.as_deref(), Some("success"), "{r:?}");
    let warning = resp.meta.and_then(|m| m.warning).unwrap_or_default();
    println!("warning={warning:?}");
    (r, warning)
}

/// The script tags a browser runs in lowercase HTML: no type, a script type or a module. Data blocks
/// such as application/ld+json do not count.
fn executable_scripts(html: &str) -> usize {
    let runs = |rest: &str| {
        let tag = rest.split('>').next().unwrap_or("");
        // With the space, so that data-type= does not count as the type
        let kind = tag.split_once(" type=").map_or("", |(_, v)| {
            let v = v.trim_start_matches(['"', '\'']);
            v.split(['"', '\'', ' ']).next().unwrap_or("")
        });
        kind.is_empty() || kind == "module" || kind.contains("script")
    };
    html.split("<script").skip(1).filter(|r| runs(r)).count()
}

/// The bytes of text inside `<p>` elements of lowercase HTML.
fn paragraph_text(html: &str) -> usize {
    html.split("<p")
        .skip(1)
        .filter(|p| p.starts_with(['>', ' ']))
        .filter_map(|p| p.split("</p>").next())
        .flat_map(|p| p.split('>').skip(1))
        .filter_map(|after_tag| after_tag.split('<').next())
        .map(|text| text.trim().len())
        .sum()
}

// raw has the scripts of the page, sanitized has none and keeps the article, and the control has no html.
#[tokio::test]
#[ignore = "calls the production API"]
async fn live_extract_html() {
    let url = "https://en.wikipedia.org/wiki/Web_scraping";
    let (control, _) = extract_one(url, ExtractParams::default()).await;
    assert!(control.html.is_none(), "control has html");
    let mut scripts = Vec::new();
    for kind in [ExtractHtmlType::Raw, ExtractHtmlType::Sanitized] {
        let p = ExtractParams {
            include_html: Some(ExtractHtmlOptions { kind: Some(kind) }),
            ..Default::default()
        };
        let (r, _) = extract_one(url, p).await;
        let html = r.html.and_then(|h| h.content).expect("no html");
        let html = html.to_lowercase();
        let (n, text) = (executable_scripts(&html), paragraph_text(&html));
        println!(
            "{kind}: {} bytes, {text} of paragraph text, {n} executable scripts",
            html.len()
        );
        // The article has about 17 KB of paragraph text; a page that lost it is not a sanitized page
        assert!(html.contains("<html") && html.contains("</html>") && text > 5000);
        scripts.push(n);
    }
    assert!(scripts[0] > 0, "raw cannot tell sanitized from raw");
    assert_eq!(scripts[1], 0, "sanitized has executable scripts");
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_extract_brand() {
    let brand = || ExtractParams {
        include_brand: Some(ExtractBrandOptions::default()),
        ..Default::default()
    };
    let url = "https://octen.ai/";
    let (control, _) = extract_one(url, ExtractParams::default()).await;
    assert!(control.brand.is_none(), "control has a brand");
    let b = extract_one(url, brand()).await.0.brand.expect("no brand");
    println!("brand={b:?}");
    assert!(b.name.is_some_and(|n| !n.is_empty()));
    let overall = b.confidence.and_then(|c| c.overall).unwrap_or_default();
    assert!(["high", "medium", "low"].contains(&overall.as_str()));
    let c = b.colors.expect("no colors");
    let colors = [
        c.primary,
        c.secondary,
        c.accent,
        c.background,
        c.text,
        c.link,
    ];
    let set: Vec<_> = colors.iter().flatten().collect();
    let hex = |s: &str| {
        s.len() == 7
            && s.starts_with('#')
            && s[1..]
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
    };
    assert!(!set.is_empty() && set.iter().all(|s| hex(s)), "{set:?}");

    // Plain text has no brand: only the call that asks for one gets the URL named in the warning
    let url = "https://www.rfc-editor.org/rfc/rfc2606.txt";
    let (_, warning) = extract_one(url, ExtractParams::default()).await;
    assert!(!warning.contains(url), "the control names the URL");
    let (r, warning) = extract_one(url, brand()).await;
    assert!(r.brand.is_none() && warning.contains(url), "{r:?}");
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_embedding_basic() {
    let p = EmbeddingParams {
        model: Some(EmbeddingModel::OctenEmbedding0_6B),
        dimension: Some(8),
        input_type: Some(InputType::Query),
        ..EmbeddingParams::new(["What is vector search?"])
    };
    let resp = live_client().embedding().create(&p).await.unwrap();
    let data = require(&resp);
    let results = data.results.as_deref().unwrap_or_default();
    assert_eq!(results.len(), 1);
    assert_eq!(
        results[0].embedding.as_deref().unwrap_or_default().len(),
        8,
        "dimension applied"
    );
    assert_eq!(
        data.model.as_deref(),
        Some("octen-embedding-0.6b"),
        "model applied"
    );
    let tokens = resp
        .meta
        .as_ref()
        .and_then(|m| m.usage.as_ref())
        .and_then(|u| u.input_tokens);
    assert!(tokens.unwrap_or(0) > 0);
}

fn cosine(a: &[f64], b: &[f64]) -> f64 {
    let dot: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    dot / (norm(a) * norm(b))
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_embedding_batch_order() {
    let c = live_client();
    let texts = ["red apple", "blue ocean", "green forest"];
    let params = |input: Vec<&str>| EmbeddingParams {
        model: Some(EmbeddingModel::OctenEmbedding0_6B),
        dimension: Some(8),
        ..EmbeddingParams::new(input)
    };
    let batch = c.embedding().create(&params(texts.to_vec())).await.unwrap();
    // Callers match by index, not by position: every input index exactly once
    let mut by_index = vec![None; texts.len()];
    for r in require(&batch).results.as_deref().unwrap_or_default() {
        let i = usize::try_from(r.index.expect("index")).unwrap();
        assert!(by_index[i].is_none(), "index {i} twice");
        by_index[i] = r.embedding.clone();
    }
    // Control: each text alone. Batched values differ by about 1e-4 (seen 2026-11-27), so the vector
    // for index i must be the one closest to text i alone, not equal to it.
    let mut alone = Vec::new();
    for t in texts {
        let single = c.embedding().create(&params(vec![t])).await.unwrap();
        alone.push(
            require(&single).results.as_deref().unwrap_or_default()[0]
                .embedding
                .clone()
                .unwrap_or_default(),
        );
    }
    for (i, b) in by_index.iter().enumerate() {
        let b = b
            .as_deref()
            .unwrap_or_else(|| panic!("no vector for index {i}"));
        assert_eq!(b.len(), 8);
        let sims: Vec<f64> = alone.iter().map(|a| cosine(a, b)).collect();
        println!("cos(batch[{i}], alone) = {sims:?}");
        assert!(sims.iter().all(|s| s.is_finite()));
        assert!(
            sims[i] > 0.99,
            "batch[{i}] is not close to {:?} alone",
            texts[i]
        );
        assert!(sims.iter().enumerate().all(|(j, s)| j == i || *s < sims[i]));
    }
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_embedding_dimension_over_max() {
    let p = EmbeddingParams {
        model: Some(EmbeddingModel::OctenEmbedding0_6B),
        dimension: Some(4096),
        ..EmbeddingParams::new(["a"])
    };
    let e = live_client().embedding().create(&p).await.unwrap_err();
    assert!(e.as_api().is_some_and(ApiError::is_bad_request), "{e:?}");
}

fn text_and_image() -> Vec<VlEmbeddingContent> {
    vec![
        VlEmbeddingContent::Text("grapefruit".into()),
        VlEmbeddingContent::Image(IMAGE.into()),
    ]
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_vl_embedding_independent() {
    let p = VlEmbeddingParams {
        dimension: Some(8),
        ..VlEmbeddingParams::new(VlEmbeddingModel::OctenVlEmbedding, text_and_image())
    };
    let resp = live_client().vl_embedding().create(&p).await.unwrap();
    let results = require(&resp).results.clone().unwrap_or_default();
    let types: Vec<_> = results.iter().map(|r| r.result_type.as_deref()).collect();
    assert_eq!(types, [Some("vl"), Some("vl")]);
    assert_eq!(results[1].embedding.as_deref().unwrap_or_default().len(), 8);
    let images = resp
        .meta
        .as_ref()
        .and_then(|m| m.usage.as_ref())
        .and_then(|u| u.image_count);
    assert_eq!(images, Some(1));
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_vl_embedding_fusion() {
    let p = VlEmbeddingParams {
        dimension: Some(8),
        enable_fusion: Some(true),
        ..VlEmbeddingParams::new(VlEmbeddingModel::OctenVlEmbedding, text_and_image())
    };
    let resp = live_client().vl_embedding().create(&p).await.unwrap();
    let results = require(&resp).results.clone().unwrap_or_default();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].result_type.as_deref(), Some("fusion"));
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_vl_embedding_video() {
    let p = VlEmbeddingParams {
        dimension: Some(8),
        fps: Some(0.5),
        ..VlEmbeddingParams::new(
            VlEmbeddingModel::OctenVlEmbedding,
            vec![VlEmbeddingContent::Video(VIDEO.into())],
        )
    };
    let started = Instant::now();
    let resp = live_client().vl_embedding().create(&p).await.unwrap();
    println!("took {:?}", started.elapsed());
    assert_eq!(
        require(&resp).results.as_deref().unwrap_or_default().len(),
        1
    );
    let duration = resp
        .meta
        .as_ref()
        .and_then(|m| m.usage.as_ref())
        .and_then(|u| u.duration);
    assert!(duration.unwrap_or(0) > 0);
}

// A 400 must not be retried: build the client with retries on and check the server saw one request
// through the error (a 400 is final whatever max_retries is).
#[tokio::test]
#[ignore = "calls the production API"]
async fn live_vl_embedding_unreachable_media() {
    let p = VlEmbeddingParams::new(
        VlEmbeddingModel::OctenVlEmbedding,
        vec![VlEmbeddingContent::Image(
            "https://example.invalid/a.jpg".into(),
        )],
    );
    let started = Instant::now();
    let e = live_client().vl_embedding().create(&p).await.unwrap_err();
    let api = e
        .as_api()
        .unwrap_or_else(|| panic!("expected an API error, got {e:?}"));
    assert!(api.is_bad_request(), "{api:?}");
    // A retried call would have waited at least one second of backoff
    assert!(
        started.elapsed().as_secs_f64() < 1.0 + 5.0,
        "took {:?}",
        started.elapsed()
    );
    println!("message={:?} request_id={:?}", api.message, api.request_id);
}

// The Monitor lifecycle creates billed, persistent monitors, so it also needs OCTEN_LIVE_MONITOR=1.
// The account may be shared: names carry a unique stamp, at most two monitors exist at a time, and
// only the monitors created here are deleted.
fn require_monitor_flag() {
    assert!(
        std::env::var("OCTEN_LIVE_MONITOR").as_deref() == Ok("1"),
        "the Monitor live test also needs OCTEN_LIVE_MONITOR=1"
    );
}

macro_rules! ensure {
    ($cond:expr, $($msg:tt)+) => {
        if !$cond {
            return Err(format!($($msg)+));
        }
    };
}

async fn count_monitors(c: &Client) -> Result<usize, String> {
    let mut n = 0;
    let mut cursor = None;
    loop {
        let params = MonitorListParams {
            limit: Some(100),
            cursor: cursor.take(),
            ..Default::default()
        };
        let page = c
            .monitors()
            .list(&params)
            .await
            .map_err(|e| e.to_string())?;
        let data = page.data.unwrap_or_default();
        n += data.monitors.unwrap_or_default().len();
        match data.next_cursor.filter(|c| !c.is_empty()) {
            Some(next) => cursor = Some(next),
            None => return Ok(n),
        }
    }
}

async fn monitor_lifecycle(
    c: &Client,
    names: &[String; 2],
    stamp: &str,
    created: &mut Vec<String>,
) -> Result<(), String> {
    let e = |e: Error| e.to_string();
    let n = count_monitors(c).await?;
    ensure!(
        n < 28,
        "{n} monitors on the account; run the cleanup script first"
    );

    let m = c
        .monitors()
        .create(&MonitorCreateParams {
            name: Some(names[0].clone()),
            schedule: Some(MonitorSchedule {
                interval: Some("30d".into()),
                ..Default::default()
            }),
            metadata: [("suite".to_owned(), "sdk-live".to_owned())].into(),
            ..MonitorCreateParams::topic("solid-state battery breakthroughs")
        })
        .await
        .map_err(e)?;
    let data = m.data.clone().unwrap_or_default();
    let id = data.monitor_id.clone().unwrap_or_default();
    let first_run = data.first_run_id.clone().unwrap_or_default();
    created.push(id.clone());
    println!(
        "create: {id} (request {}), first run {first_run}",
        m.request_id
    );

    let got = c
        .monitors()
        .get(&id)
        .await
        .map_err(e)?
        .data
        .unwrap_or_default();
    ensure!(
        got.name.as_deref() == Some(names[0].as_str()),
        "get: name {:?}",
        got.name
    );
    ensure!(
        got.status.as_deref() == Some("active"),
        "get: status {:?}",
        got.status
    );
    let by_name = MonitorListParams {
        name: Some(stamp.into()),
        limit: Some(5),
        ..Default::default()
    };
    let listed = c.monitors().list(&by_name).await.map_err(e)?;
    let ids: Vec<_> = listed
        .data
        .unwrap_or_default()
        .monitors
        .unwrap_or_default()
        .into_iter()
        .filter_map(|m| m.monitor_id)
        .collect();
    ensure!(ids == vec![id.clone()], "list by name: {ids:?}");

    let deadline = Instant::now() + std::time::Duration::from_secs(300);
    let status = loop {
        let run = c.monitors().get_run(&id, &first_run).await.map_err(e)?;
        let status = run.data.and_then(|d| d.status).unwrap_or_default();
        if ["completed", "skipped", "failed"].contains(&status.as_str())
            || Instant::now() > deadline
        {
            println!("first run: {status} (request {})", run.request_id);
            break status;
        }
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    };
    ensure!(
        ["completed", "skipped", "failed"].contains(&status.as_str()),
        "first run still {status:?} after 5 minutes"
    );
    let runs = c
        .monitors()
        .list_runs(
            &id,
            &MonitorListRunsParams {
                limit: Some(5),
                ..Default::default()
            },
        )
        .await
        .map_err(e)?;
    ensure!(
        !runs
            .data
            .unwrap_or_default()
            .runs
            .unwrap_or_default()
            .is_empty(),
        "list_runs returned no runs"
    );
    c.monitors()
        .list_events(
            &id,
            &MonitorListEventsParams {
                limit: Some(5),
                ..Default::default()
            },
        )
        .await
        .map_err(e)?;

    let upd = c
        .monitors()
        .update(
            &id,
            &MonitorUpdateParams {
                condition: Patch::Set("major new results".into()),
                metadata: Patch::Set(
                    [("suite", "sdk-live"), ("step", "update")]
                        .map(|(k, v)| (k.to_owned(), v.to_owned()))
                        .into(),
                ),
                ..Default::default()
            },
        )
        .await
        .map_err(e)?;
    let condition = upd.data.unwrap_or_default().condition;
    ensure!(
        condition.as_deref() == Some("major new results"),
        "update condition: {condition:?}"
    );
    for s in [MonitorStatus::Paused, MonitorStatus::Active] {
        let r = c
            .monitors()
            .update(
                &id,
                &MonitorUpdateParams {
                    status: Some(s),
                    ..Default::default()
                },
            )
            .await
            .map_err(e)?;
        let got = r.data.unwrap_or_default().status;
        ensure!(
            got.as_deref() == Some(s.as_str()),
            "update status {s}: {got:?}"
        );
    }

    // Booleans only: a failing check must not print a real signing secret.
    let webhook = |w: MonitorWebhookUpdate| MonitorUpdateParams {
        webhook: Patch::Set(w),
        ..Default::default()
    };
    let secret_of = |r: MonitorUpdateResponse| {
        r.data
            .and_then(|d| d.webhook)
            .and_then(|w| w.secret)
            .map(|s| s.expose().to_owned())
            .unwrap_or_default()
    };
    let added = c
        .monitors()
        .update(
            &id,
            &webhook(MonitorWebhookUpdate {
                url: Some("https://example.com/octen-sdk-live".into()),
                ..Default::default()
            }),
        )
        .await
        .map_err(e)?;
    let first = secret_of(added);
    ensure!(
        first.starts_with("octen_whsec_"),
        "adding a webhook did not return a secret"
    );
    let rotated = c
        .monitors()
        .update(
            &id,
            &webhook(MonitorWebhookUpdate {
                rotate_secret: Some(true),
                ..Default::default()
            }),
        )
        .await
        .map_err(e)?;
    let second = secret_of(rotated);
    ensure!(
        second.starts_with("octen_whsec_") && second != first,
        "rotation did not return a new secret"
    );
    let removed = c
        .monitors()
        .update(
            &id,
            &MonitorUpdateParams {
                webhook: Patch::Null,
                condition: Patch::Null,
                ..Default::default()
            },
        )
        .await
        .map_err(e)?
        .data
        .ok_or("the update returned no data")?;
    ensure!(
        removed.monitor_id.as_deref() == Some(id.as_str())
            && removed.webhook.is_none()
            && removed.condition.is_none(),
        "webhook and condition not removed"
    );
    // Read back, so an update that answered without applying the change can't pass.
    let after = c
        .monitors()
        .get(&id)
        .await
        .map_err(e)?
        .data
        .ok_or("get returned no data")?;
    ensure!(
        after.monitor_id.as_deref() == Some(id.as_str())
            && after.webhook.is_none()
            && after.condition.is_none(),
        "get does not show this monitor without a webhook and condition"
    );

    let manual_run = match c.monitors().trigger(&id).await {
        Ok(r) => {
            let run = r.data.and_then(|d| d.run_id).unwrap_or_default();
            ensure!(!run.is_empty(), "trigger returned no run id");
            println!("trigger: {run} (request {})", r.request_id);
            Some(run)
        }
        Err(err) if err.as_api().and_then(|a| a.code) == Some(409_101.0) => {
            println!("trigger: 409101 (run in progress)");
            None
        }
        Err(err) => return Err(format!("trigger: {err}")),
    };

    // A second trigger within 3 seconds is refused with 429101; a client without retries sees it.
    let no_retry = Client::builder()
        .api_key(std::env::var("OCTEN_API_KEY").unwrap_or_default())
        .max_retries(0)
        .build()
        .map_err(e)?;
    let refused = |r: Result<MonitorTriggerResponse, Error>, status: u16, code: f64| match r {
        Err(err) => err
            .as_api()
            .is_some_and(|a| a.status == status && a.code == Some(code)),
        Ok(_) => false,
    };
    if let Some(run) = manual_run {
        ensure!(
            refused(no_retry.monitors().trigger(&id).await, 429, 429_101.0),
            "a second trigger was not refused with 429101"
        );
        println!("trigger again: 429101");
        let until = Instant::now() + std::time::Duration::from_secs(120);
        while Instant::now() < until {
            let status = c
                .monitors()
                .get_run(&id, &run)
                .await
                .map_err(e)?
                .data
                .and_then(|d| d.status)
                .unwrap_or_default();
            if ["completed", "skipped", "failed"].contains(&status.as_str()) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        }
    } else {
        println!("trigger again: skipped, the first trigger found a run in progress");
    }
    // A paused monitor can't be triggered: 409103.
    let pause = MonitorUpdateParams {
        status: Some(MonitorStatus::Paused),
        ..Default::default()
    };
    let paused = c.monitors().update(&id, &pause).await.map_err(e)?;
    ensure!(
        paused.data.and_then(|d| d.status).as_deref() == Some("paused"),
        "pause before trigger failed"
    );
    ensure!(
        refused(no_retry.monitors().trigger(&id).await, 409, 409_103.0),
        "a trigger while paused was not refused with 409103"
    );
    println!("trigger paused: 409103");

    let page = c
        .monitors()
        .create(&MonitorCreateParams {
            name: Some(names[1].clone()),
            schedule: Some(MonitorSchedule {
                interval: Some("30d".into()),
                ..Default::default()
            }),
            ..MonitorCreateParams::page(["https://example.com/"])
        })
        .await
        .map_err(e)?;
    let pid = page.data.and_then(|d| d.monitor_id).unwrap_or_default();
    created.push(pid.clone());
    let kind = c
        .monitors()
        .get(&pid)
        .await
        .map_err(e)?
        .data
        .and_then(|d| d.r#type);
    ensure!(
        kind.as_deref() == Some("page"),
        "page monitor type {kind:?}"
    );
    let d = c
        .monitors()
        .delete(&pid)
        .await
        .map_err(e)?
        .data
        .and_then(|d| d.status);
    ensure!(
        d.as_deref() == Some("deleted"),
        "delete page monitor: {d:?}"
    );
    created.retain(|x| *x != pid);

    let d = c
        .monitors()
        .delete(&id)
        .await
        .map_err(e)?
        .data
        .and_then(|d| d.status);
    ensure!(d.as_deref() == Some("deleted"), "delete: {d:?}");
    created.retain(|x| *x != id);
    match c.monitors().get(&id).await {
        Err(err) => {
            let api = err.as_api();
            ensure!(
                api.is_some_and(|a| a.status == 404 && a.code == Some(404_101.0)),
                "get after delete: {err}"
            );
        }
        Ok(_) => return Err("get after delete succeeded".into()),
    }
    Ok(())
}

#[tokio::test]
#[ignore = "calls the production API and creates monitors; also needs OCTEN_LIVE_MONITOR=1"]
async fn live_monitors_lifecycle() {
    let c = live_client();
    require_monitor_flag();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let stamp = format!("{}-{}", now.as_secs(), now.subsec_micros());
    let names = [
        format!("[sdk-live] rust {stamp}"),
        format!("[sdk-live] rust page {stamp}"),
    ];
    let mut created = Vec::new();
    let outcome = monitor_lifecycle(&c, &names, &stamp, &mut created).await;

    // Cleanup runs whatever happened: the ids created here, then exact-name matches in case a create
    // ran but lost its response.
    let mut failed = Vec::new();
    for id in &created {
        if let Err(err) = c.monitors().delete(id).await {
            failed.push(format!("{id}: {err}"));
        }
    }
    for name in &names {
        let params = MonitorListParams {
            name: Some(name.clone()),
            limit: Some(100),
            ..Default::default()
        };
        match c.monitors().list(&params).await {
            Ok(page) => {
                for m in page.data.unwrap_or_default().monitors.unwrap_or_default() {
                    if m.name.as_deref() == Some(name.as_str()) {
                        if let Some(id) = m.monitor_id {
                            if let Err(err) = c.monitors().delete(&id).await {
                                failed.push(format!("{id}: {err}"));
                            }
                        }
                    }
                }
            }
            Err(err) => failed.push(format!("{name}: {err}")),
        }
    }
    println!(
        "monitors after: {:?}; cleanup failures: {failed:?}",
        count_monitors(&c).await
    );
    outcome.unwrap();
    assert!(failed.is_empty(), "cleanup failed: {failed:?}");
}

// Search Agent tasks are billed per task, so they also need OCTEN_LIVE_SEARCH_AGENT=1.
fn search_agent_client() -> Client {
    let c = live_client();
    assert!(
        std::env::var("OCTEN_LIVE_SEARCH_AGENT").as_deref() == Ok("1"),
        "the Search Agent live tests also need OCTEN_LIVE_SEARCH_AGENT=1"
    );
    c
}

fn nobel_question() -> SearchAgentCreateParams {
    SearchAgentCreateParams {
        tier: Some(SearchAgentTier::Low),
        ..SearchAgentCreateParams::new(vec![SearchAgentMessage::new(
            SearchAgentRole::User,
            "Who won the 2025 Nobel Prize in Physics?",
        )])
    }
}

async fn wait_for_task(c: &Client, task_id: &str) -> SearchAgentTask {
    let deadline = Instant::now() + std::time::Duration::from_secs(300);
    loop {
        let task = c.search_agent().get(task_id).await.unwrap();
        if !matches!(task.status.as_deref(), Some("queued" | "running"))
            || Instant::now() > deadline
        {
            return task;
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}

fn answer(task: &SearchAgentTask) -> &SearchAgentAnswer {
    assert_eq!(
        task.status.as_deref(),
        Some("succeeded"),
        "{:?}",
        task.error
    );
    task.choices.as_deref().unwrap_or_default()[0]
        .message
        .as_ref()
        .expect("no message")
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_search_agent_answers_with_citations() {
    let c = search_agent_client();
    let created = c.search_agent().create(&nobel_question()).await.unwrap();
    assert_eq!(created.status.as_deref(), Some("queued"));
    println!("request_id={}", created.request_id);
    let task = wait_for_task(&c, created.task_id.as_deref().unwrap()).await;
    let message = answer(&task);
    assert!(!message.content.as_deref().unwrap_or_default().is_empty());
    assert!(!message
        .annotations
        .as_deref()
        .unwrap_or_default()
        .is_empty());
    assert_eq!(
        task.meta.as_ref().and_then(|m| m.billed_tier.as_deref()),
        Some("low")
    );
    let err = c
        .search_agent()
        .get("agent-00000000000000000000000000000000")
        .await
        .unwrap_err();
    assert_eq!(err.as_api().map(|a| a.status), Some(404));
}

#[tokio::test]
#[ignore = "calls the production API"]
async fn live_search_agent_answers_as_json() {
    let c = search_agent_client();
    let schema = serde_json::json!({
        "type": "object",
        "properties": {"laureates": {"type": "array", "items": {"type": "string"}}},
        "required": ["laureates"]
    });
    let params = SearchAgentCreateParams {
        response_format: Some(SearchAgentResponseFormat::JsonSchema {
            schema: schema.as_object().unwrap().clone(),
        }),
        ..nobel_question()
    };
    let created = c.search_agent().create(&params).await.unwrap();
    let task = wait_for_task(&c, created.task_id.as_deref().unwrap()).await;
    let content = answer(&task).content.clone().unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert!(v["laureates"].is_array(), "{content}");
}
