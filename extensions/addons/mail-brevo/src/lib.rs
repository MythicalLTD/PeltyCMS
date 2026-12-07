//! Brevo (Sendinblue) HTTP mail transport addon (SMTP email API + bounce webhooks).
//! The whole provider lives in [`brevo`]; this file only exports it to the host.
pub mod brevo;

#[cfg(all(target_family = "wasm", feature = "export"))]
mod export {
    use super::brevo;
    use pelty_addon_sdk::serde_json::{json, Value};
    use pelty_notifications::mailer::{Email, Mailer};
    use pelty_payments::http::{HttpRequestSpec, HttpTransport};
    use std::collections::HashMap;
    use std::sync::Arc;

    struct HostTransport;
    impl HttpTransport for HostTransport {
        fn send(
            &self,
            req: HttpRequestSpec,
        ) -> pelty_payments::BoxFuture<'_, Result<(u16, String), String>> {
            Box::pin(
                async move { pelty_addon_sdk::fetch(req.method, &req.url, req.headers, req.body) },
            )
        }
    }

    fn mailer_from_settings() -> Result<brevo::BrevoMailer, String> {
        let api_key = pelty_addon_sdk::host::secret("api_key").ok_or("missing api_key")?;
        let from_email = pelty_addon_sdk::setting("from_email")
            .and_then(|v| v.as_str().map(str::to_string))
            .filter(|s| !s.is_empty())
            .ok_or("missing from_email")?;
        let from_name = pelty_addon_sdk::setting("from_name")
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        let mut m =
            brevo::BrevoMailer::new(api_key, from_email, from_name, Arc::new(HostTransport));
        if let Some(base) = pelty_addon_sdk::setting("api_base")
            .and_then(|v| v.as_str().map(str::to_string))
            .filter(|s| !s.is_empty())
        {
            m = m.with_base(base);
        }
        Ok(m)
    }

    struct PeltyAddon;
    impl pelty_addon_sdk::Addon for PeltyAddon {
        fn describe() -> Value {
            json!({
                "id": "brevo",
                "name": "Brevo",
                "capabilities": { "send": true, "bounces": true },
                "secrets": ["api_key", "webhook_secret"],
            })
        }

        fn op(name: &str, input: Value) -> Result<Value, String> {
            match name {
                "send" => {
                    let e = Email {
                        to: input["to"].as_str().unwrap_or_default().into(),
                        subject: input["subject"].as_str().unwrap_or_default().into(),
                        text: input["text"].as_str().unwrap_or_default().into(),
                        html: input["html"].as_str().unwrap_or_default().into(),
                        list_unsubscribe: input["list_unsubscribe"].as_str().map(str::to_string),
                    };
                    let m = mailer_from_settings()?;
                    pelty_addon_sdk::block_on(m.send(&e))??;
                    Ok(json!({ "ok": true, "mailer": "brevo" }))
                }
                "parse_bounce" => {
                    let key = pelty_addon_sdk::host::secret("webhook_secret").unwrap_or_default();
                    let body_b64 = input["body_b64"].as_str().unwrap_or_default();
                    use base64::Engine;
                    let body = base64::engine::general_purpose::STANDARD
                        .decode(body_b64)
                        .map_err(|e| e.to_string())?;
                    let headers: HashMap<String, String> =
                        serde_json::from_value(input["headers"].clone()).unwrap_or_default();
                    let ev = brevo::parse_bounce(&headers, &body, &key)?;
                    Ok(serde_json::to_value(ev).unwrap_or(Value::Null))
                }
                _ => Err(format!("unknown op {name}")),
            }
        }

        fn http(r: &pelty_addon_sdk::op::Http) -> Result<Value, String> {
            if r.method != "POST" || r.path != "/bounce" {
                return Ok(pelty_addon_sdk::reply::http(404, Value::Null));
            }
            let key = pelty_addon_sdk::host::secret("webhook_secret").unwrap_or_default();
            let mut headers = HashMap::new();
            if let Some(o) = r.raw.get("headers").and_then(|h| h.as_object()) {
                for (k, v) in o {
                    if let Some(s) = v.as_str() {
                        headers.insert(k.to_ascii_lowercase(), s.to_string());
                    }
                }
            }
            let raw = match &r.body {
                Value::String(s) => s.as_bytes().to_vec(),
                other => other.to_string().into_bytes(),
            };
            match brevo::parse_bounce(&headers, &raw, &key) {
                Ok(ev) => Ok(pelty_addon_sdk::reply::http(
                    200,
                    serde_json::to_value(ev).unwrap_or(Value::Null),
                )),
                Err(e) if e.contains("signature") => {
                    Ok(pelty_addon_sdk::reply::http(401, json!({ "error": e })))
                }
                Err(e) => Ok(pelty_addon_sdk::reply::http(400, json!({ "error": e }))),
            }
        }
    }

    pelty_addon_sdk::integration_addon!(PeltyAddon);
}
