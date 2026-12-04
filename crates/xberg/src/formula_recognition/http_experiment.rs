//! Experiment switch: formula recognition through an OpenAI-compatible vision endpoint.
//!
//! `XBERG_FORMULA_HTTP=<base url>` (for example `http://127.0.0.1:8098`) sends every formula
//! crop as a PNG data URI to `{base}/v1/chat/completions` and takes
//! `choices[0].message.content` as the LaTeX, trimmed and stripped of a surrounding code
//! fence or `$`/`$$` delimiters. `XBERG_FORMULA_PROMPT` overrides the text prompt and
//! `XBERG_FORMULA_HTTP_TIMEOUT_SECS` the per-request timeout (default 120 s). While the switch
//! is set the pooled RapidLaTeXOCR recognizer is never built, so its model download never
//! happens. Not part of the public configuration.

use std::time::Duration;

use base64::Engine as _;
use image::RgbImage;

const DEFAULT_PROMPT: &str = "Formula Recognition:";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
/// One request plus two retries on a 5xx answer or a transport error.
const ATTEMPTS: u32 = 3;
const RETRY_DELAY: Duration = Duration::from_millis(500);

/// The configured base URL without a trailing slash, when the switch is set.
pub(super) fn endpoint() -> Option<String> {
    endpoint_from(std::env::var("XBERG_FORMULA_HTTP").ok().as_deref())
}

/// The switch predicate: a non-blank value turns the HTTP route on.
fn endpoint_from(raw: Option<&str>) -> Option<String> {
    let base = raw?.trim().trim_end_matches('/');
    (!base.is_empty()).then(|| base.to_owned())
}

/// A positive whole number of seconds, else the default.
fn timeout_from(raw: Option<&str>) -> Duration {
    raw.and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|&secs| secs > 0)
        .map_or(DEFAULT_TIMEOUT, Duration::from_secs)
}

/// Diagnostics: `XBERG_FORMULA_DUMP_DIR=<dir>` keeps every crop handed to any recognizer as PNG.
pub(super) fn dump_crop(crop: &RgbImage) {
    let Some(dir) = std::env::var_os("XBERG_FORMULA_DUMP_DIR") else {
        return;
    };
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::path::Path::new(&dir).join(format!("formula_crop_{n:04}.png"));
    let _ = crop.save_with_format(&path, image::ImageFormat::Png);
}

/// Everything one recognition call needs besides the crop.
struct Request<'a> {
    base: &'a str,
    prompt: &'a str,
    timeout: Duration,
    retry_delay: Duration,
}

/// Recognize one crop at `{base}/v1/chat/completions`. `Ok(None)` is an empty answer; a 4xx,
/// invalid JSON, or a 5xx/transport error on every attempt is an `Err`.
pub(super) fn recognize_crop(crop: &RgbImage, base: &str) -> Result<Option<String>, String> {
    let prompt = std::env::var("XBERG_FORMULA_PROMPT").unwrap_or_else(|_| DEFAULT_PROMPT.to_owned());
    let timeout = timeout_from(std::env::var("XBERG_FORMULA_HTTP_TIMEOUT_SECS").ok().as_deref());
    recognize_crop_with(
        crop,
        &Request {
            base,
            prompt: &prompt,
            timeout,
            retry_delay: RETRY_DELAY,
        },
    )
}

fn recognize_crop_with(crop: &RgbImage, request: &Request<'_>) -> Result<Option<String>, String> {
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(crop.clone())
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| format!("formula crop png encode failed: {e}"))?;
    let data_uri = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&png)
    );
    let body = serde_json::json!({
        "messages": [{
            "role": "user",
            "content": [
                {"type": "image_url", "image_url": {"url": data_uri}},
                {"type": "text", "text": request.prompt}
            ]
        }],
        "temperature": 0,
        "max_tokens": 2048
    });
    let url = format!("{}/v1/chat/completions", request.base);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(request.timeout))
        .http_status_as_error(false)
        .build()
        .into();

    let mut last_error = String::new();
    for attempt in 1..=ATTEMPTS {
        match agent.post(&url).send_json(&body) {
            Ok(mut response) => {
                let status = response.status().as_u16();
                if (500..600).contains(&status) {
                    last_error = format!("{url}: HTTP {status}");
                } else if status != 200 {
                    return Err(format!("formula endpoint {url}: HTTP {status}"));
                } else {
                    let json: serde_json::Value = response
                        .body_mut()
                        .read_json()
                        .map_err(|e| format!("formula endpoint {url}: invalid JSON: {e}"))?;
                    let text = strip_wrapping(json["choices"][0]["message"]["content"].as_str().unwrap_or(""));
                    return Ok((!text.is_empty()).then(|| text.to_owned()));
                }
            }
            Err(e) => last_error = format!("{url}: {e}"),
        }
        if attempt < ATTEMPTS {
            std::thread::sleep(request.retry_delay * attempt);
        }
    }
    Err(format!(
        "formula endpoint failed after {ATTEMPTS} attempts: {last_error}"
    ))
}

/// The answer without surrounding whitespace, a Markdown code fence (```` ``` ```` or
/// ```` ```latex ````), or one pair of `$$…$$` / `$…$` delimiters around the whole formula.
fn strip_wrapping(answer: &str) -> &str {
    let mut text = answer.trim();
    if let Some(rest) = text.strip_prefix("```")
        && let Some(inner) = rest.strip_suffix("```")
    {
        // The info string (`latex`, `tex`, ...) runs to the end of the opening line.
        let inner = match inner.split_once('\n') {
            Some((info, body)) if !info.trim().contains(char::is_whitespace) => body,
            _ => inner,
        };
        text = inner.trim();
    }
    if let Some(inner) = text.strip_prefix("$$").and_then(|r| r.strip_suffix("$$"))
        && !inner.contains("$$")
    {
        return inner.trim();
    }
    if let Some(inner) = text.strip_prefix('$').and_then(|r| r.strip_suffix('$'))
        && !inner.contains('$')
    {
        return inner.trim();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const PROMPT: &str = "Test prompt: LaTeX please";

    fn crop() -> RgbImage {
        RgbImage::from_pixel(8, 4, image::Rgb([255, 255, 255]))
    }

    /// Runs the blocking client off the runtime that serves the mock.
    async fn recognize(base: String) -> Result<Option<String>, String> {
        tokio::task::spawn_blocking(move || {
            recognize_crop_with(
                &crop(),
                &Request {
                    base: &base,
                    prompt: PROMPT,
                    timeout: Duration::from_secs(10),
                    retry_delay: Duration::ZERO,
                },
            )
        })
        .await
        .expect("recognition must not panic")
    }

    #[tokio::test]
    async fn a_chat_completion_answer_is_returned_as_trimmed_latex() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "choices": [{"message": {"role": "assistant", "content": "  \\frac{a}{b}\n"}}]
            })))
            .expect(1)
            .mount(&server)
            .await;

        let latex = recognize(server.uri()).await;
        assert_eq!(latex, Ok(Some("\\frac{a}{b}".to_owned())));

        let requests = server.received_requests().await.expect("request recording is on");
        let body = String::from_utf8_lossy(&requests[0].body);
        assert!(body.contains("\"image_url\""), "{body}");
        assert!(body.contains("data:image/png;base64,"), "{body}");
        assert!(body.contains(PROMPT), "{body}");
    }

    #[tokio::test]
    async fn an_empty_answer_is_none() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"choices": [{"message": {"content": " "}}]})),
            )
            .mount(&server)
            .await;
        assert_eq!(recognize(server.uri()).await, Ok(None));
    }

    #[tokio::test]
    async fn a_server_error_on_every_attempt_is_an_error_after_the_retries() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(500))
            .expect(u64::from(ATTEMPTS))
            .mount(&server)
            .await;
        let error = recognize(server.uri()).await.expect_err("HTTP 500 must fail");
        assert!(error.contains("HTTP 500"), "{error}");
    }

    #[tokio::test]
    async fn a_client_error_fails_without_retrying() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(404))
            .expect(1)
            .mount(&server)
            .await;
        let error = recognize(server.uri()).await.expect_err("HTTP 404 must fail");
        assert!(error.contains("HTTP 404"), "{error}");
    }

    #[tokio::test]
    async fn malformed_json_is_an_error() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_string("{not json"))
            .mount(&server)
            .await;
        let error = recognize(server.uri()).await.expect_err("malformed JSON must fail");
        assert!(error.contains("invalid JSON"), "{error}");
    }

    #[test]
    fn the_switch_is_off_unless_a_non_blank_url_is_set() {
        assert_eq!(endpoint_from(None), None);
        assert_eq!(endpoint_from(Some("")), None);
        assert_eq!(endpoint_from(Some("  /")), None);
        assert_eq!(
            endpoint_from(Some(" http://127.0.0.1:8098/ ")),
            Some("http://127.0.0.1:8098".to_owned())
        );
    }

    #[test]
    fn the_timeout_defaults_unless_a_positive_number_of_seconds_is_set() {
        assert_eq!(timeout_from(None), DEFAULT_TIMEOUT);
        assert_eq!(timeout_from(Some("0")), DEFAULT_TIMEOUT);
        assert_eq!(timeout_from(Some("abc")), DEFAULT_TIMEOUT);
        assert_eq!(timeout_from(Some(" 30 ")), Duration::from_secs(30));
    }

    #[test]
    fn code_fences_and_math_delimiters_around_the_answer_are_stripped() {
        assert_eq!(strip_wrapping("  x^2 \n"), "x^2");
        assert_eq!(strip_wrapping("```latex\n\\frac{a}{b}\n```"), "\\frac{a}{b}");
        assert_eq!(strip_wrapping("```\nx^2\n```"), "x^2");
        assert_eq!(strip_wrapping("```x^2```"), "x^2");
        assert_eq!(strip_wrapping("$$ E = mc^2 $$"), "E = mc^2");
        assert_eq!(strip_wrapping("$x_1$"), "x_1");
        assert_eq!(strip_wrapping("```latex\n$$a+b$$\n```"), "a+b");
        // Delimiters that do not wrap the whole answer stay.
        assert_eq!(strip_wrapping("$a$ + $b$"), "$a$ + $b$");
        assert_eq!(strip_wrapping("$$a$$ = $$b$$"), "$$a$$ = $$b$$");
        assert_eq!(strip_wrapping("\\$5"), "\\$5");
    }
}
