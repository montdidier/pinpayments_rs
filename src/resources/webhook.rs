use std::collections::HashMap;
use time::{OffsetDateTime};
use serde::{Deserialize};
use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::client::{Client, Response};
use crate::error::PinError;
use crate::ids::{EventId, WebhookEndpointId, WebhookId};
use crate::params::{unpack_contained, Page, Paginator, paginate};
use crate::resources::Event;
use crate::build_map;

/// The default maximum age, in seconds, of a webhook signature timestamp accepted by
/// [`Webhook::construct_event`].
pub const DEFAULT_SIGNATURE_TOLERANCE: i64 = 300;

/// An error recorded by Pin Payments when delivering a webhook request.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct WebhookDeliveryError {
    pub error: String,
    pub error_description: String,
}

/// A record of a webhook request sent (or to be sent) to a [`WebhookEndpoint`](crate::WebhookEndpoint)
/// for an [`Event`].
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Webhook {
    pub token: WebhookId,
    pub status: String,
    pub url: String,
    pub event_token: EventId,
    pub webhook_endpoint_token: WebhookEndpointId,

    #[serde(with = "time::serde::iso8601::option")]
    pub created_at: Option<OffsetDateTime>,

    #[serde(with = "time::serde::iso8601::option")]
    pub accepted_at: Option<OffsetDateTime>,

    #[serde(with = "time::serde::iso8601::option")]
    pub next_run: Option<OffsetDateTime>,

    pub retries: u32,

    /// Delivery errors keyed by the time they occurred (e.g. `2023-06-20 03:10:49 UTC`).
    pub errors: HashMap<String, WebhookDeliveryError>,
}

/// An error verifying or parsing an incoming webhook request.
#[derive(Debug, thiserror::Error)]
pub enum WebhookError {
    #[error("the Pin-Signature header is malformed")]
    BadHeader,
    #[error("the webhook signature does not match the payload")]
    BadSignature,
    #[error("the webhook signature timestamp {0} is outside the allowed tolerance")]
    BadTimestamp(i64),
    #[error("error parsing the webhook payload: {0}")]
    BadParse(#[from] serde_json::Error),
}

impl Webhook {
    pub fn list(client: &Client, page: Option<u32>, per_page: Option<u32>) -> Response<Page<Webhook>> {
        let page = page.map(|s| s.to_string());
        let per_page = per_page.map(|s| s.to_string());
        let params = build_map([
            ("page", page.as_deref()),
            ("per_page", per_page.as_deref())
        ]);
        client.get_query("/webhooks", &params)
    }

    pub fn list_with_paginator(client: &Client, per_page: Option<u32>) -> Paginator<'_, Result<Webhook, PinError>> {
        paginate(
            move |page, per_page| {
                Webhook::list(client, Some(page), Some(per_page))
            },
            per_page.unwrap_or(25)
        )
    }

    pub fn retrieve(client: &Client, token: &WebhookId) -> Response<Webhook> {
        unpack_contained(client.get(&format!("/webhooks/{}", token)))
    }

    /// Requests the webhook URL again. Other webhook requests for the same event are not repeated.
    pub fn replay(client: &Client, token: &WebhookId) -> Response<Webhook> {
        unpack_contained(client.put(&format!("/webhooks/{}/replay", token)))
    }

    /// Verifies the `Pin-Signature` header of an incoming webhook request and parses its body
    /// into an [`Event`].
    ///
    /// `payload` must be the raw, unmodified request body and `key` the signing key of the
    /// [`WebhookEndpoint`](crate::WebhookEndpoint) the request was sent to. Signatures with a
    /// timestamp more than [`DEFAULT_SIGNATURE_TOLERANCE`] seconds from now are rejected.
    ///
    /// # Errors
    ///
    /// Returns a [`WebhookError`] if the header is malformed, the signature is invalid or too
    /// old, or the payload is not a valid event.
    pub fn construct_event(payload: &str, signature: &str, key: &str) -> Result<Event, WebhookError> {
        Self::construct_event_with_tolerance(payload, signature, key, DEFAULT_SIGNATURE_TOLERANCE)
    }

    /// As [`Webhook::construct_event`], with a custom timestamp tolerance in seconds.
    ///
    /// # Errors
    ///
    /// See [`Webhook::construct_event`].
    pub fn construct_event_with_tolerance(
        payload: &str,
        signature: &str,
        key: &str,
        tolerance: i64,
    ) -> Result<Event, WebhookError> {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        verify_signature(payload, signature, key, now, tolerance)?;
        parse_event(payload)
    }
}

/// Verifies a `Pin-Signature` header of the form `t=<unix timestamp>,v1=<hex HMAC-SHA256>`, where
/// the MAC is computed over `"<t>.<payload>"` using the endpoint's signing key.
fn verify_signature(payload: &str, header: &str, key: &str, now: i64, tolerance: i64) -> Result<(), WebhookError> {
    let mut timestamp = None;
    let mut signatures = Vec::new();
    for part in header.split(',') {
        match part.trim().split_once('=') {
            Some(("t", t)) => timestamp = Some(t.parse::<i64>().map_err(|_| WebhookError::BadHeader)?),
            Some(("v1", v1)) => signatures.push(v1),
            _ => {}
        }
    }
    let timestamp = timestamp.ok_or(WebhookError::BadHeader)?;
    if signatures.is_empty() {
        return Err(WebhookError::BadHeader);
    }

    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).map_err(|_| WebhookError::BadSignature)?;
    mac.update(timestamp.to_string().as_bytes());
    mac.update(b".");
    mac.update(payload.as_bytes());

    let valid = signatures.iter().any(|signature| {
        hex::decode(signature)
            .map(|bytes| mac.clone().verify_slice(&bytes).is_ok())
            .unwrap_or(false)
    });
    if !valid {
        return Err(WebhookError::BadSignature);
    }

    if (now - timestamp).abs() > tolerance {
        return Err(WebhookError::BadTimestamp(timestamp));
    }

    Ok(())
}

/// Parses a webhook body into an [`Event`]. The body format isn't documented, so both a bare
/// event object and one wrapped in `{"response": ...}` (as the events API returns) are accepted.
fn parse_event(payload: &str) -> Result<Event, WebhookError> {
    let mut value: serde_json::Value = serde_json::from_str(payload)?;
    if value.get("token").is_none() {
        if let Some(inner) = value.get_mut("response") {
            value = inner.take();
        }
    }
    Ok(serde_json::from_value(value)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EventObject, EventType};

    const KEY: &str = "vSeHhoa0amv38tF3pXDtPA";
    const PAYLOAD: &str = r#"{"token":"evt_12K4fafROQsdI5PdwLkX","type":"deposit.created","data":{"token":"dpo_123"},"created_at":"2023-06-20T03:10:49Z"}"#;

    fn sign(timestamp: i64, payload: &str, key: &str) -> String {
        let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("hmac accepts any key length");
        mac.update(format!("{}.{}", timestamp, payload).as_bytes());
        format!("t={},v1={}", timestamp, hex::encode(mac.finalize().into_bytes()))
    }

    #[test]
    fn verifies_valid_signature() {
        let header = sign(1500452255, PAYLOAD, KEY);
        assert!(verify_signature(PAYLOAD, &header, KEY, 1500452255, 300).is_ok());
    }

    #[test]
    fn rejects_wrong_key() {
        let header = sign(1500452255, PAYLOAD, "another_key");
        assert!(matches!(verify_signature(PAYLOAD, &header, KEY, 1500452255, 300), Err(WebhookError::BadSignature)));
    }

    #[test]
    fn rejects_tampered_payload() {
        let header = sign(1500452255, PAYLOAD, KEY);
        let tampered = PAYLOAD.replace("deposit.created", "charge.captured");
        assert!(matches!(verify_signature(&tampered, &header, KEY, 1500452255, 300), Err(WebhookError::BadSignature)));
    }

    #[test]
    fn rejects_old_timestamp() {
        let header = sign(1500452255, PAYLOAD, KEY);
        assert!(matches!(
            verify_signature(PAYLOAD, &header, KEY, 1500452255 + 301, 300),
            Err(WebhookError::BadTimestamp(1500452255))
        ));
    }

    #[test]
    fn rejects_malformed_header() {
        for header in ["", "v1=abcd", "t=1500452255", "t=abc,v1=abcd"] {
            assert!(matches!(verify_signature(PAYLOAD, header, KEY, 1500452255, 300), Err(WebhookError::BadHeader)), "{}", header);
        }
    }

    #[test]
    fn accepts_any_matching_v1() {
        let header = sign(1500452255, PAYLOAD, KEY).replace("v1=", "v1=deadbeef,v1=");
        assert!(verify_signature(PAYLOAD, &header, KEY, 1500452255, 300).is_ok());
    }

    #[test]
    fn construct_event_parses_payload() {
        let header = sign(OffsetDateTime::now_utc().unix_timestamp(), PAYLOAD, KEY);
        let event = Webhook::construct_event(PAYLOAD, &header, KEY).unwrap();
        assert_eq!(event.token, "evt_12K4fafROQsdI5PdwLkX");
        assert_eq!(event.event_type, EventType::DepositCreated);
        assert!(matches!(event.data, EventObject::Other(_)));
    }

    #[test]
    fn parse_event_accepts_wrapped_payload() {
        let event = parse_event(&format!(r#"{{"response":{}}}"#, PAYLOAD)).unwrap();
        assert_eq!(event.token, "evt_12K4fafROQsdI5PdwLkX");
    }
}
