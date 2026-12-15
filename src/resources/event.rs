use time::{OffsetDateTime};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::client::{Client, Response};
use crate::error::PinError;
use crate::ids::{EventId};
use crate::params::{unpack_contained, Page, Paginator, paginate};
use crate::resources::{Charge, Customer, Dispute, Plan, Recipient, Refund, Subscription, Transfer};
use crate::build_map;

macro_rules! event_types {
    ($( $variant:ident => $name:literal ),* $(,)?) => {
        /// The type of an [`Event`], e.g. `charge.captured`.
        ///
        /// Pin Payments may add new event types over time; these deserialize as
        /// [`EventType::Unknown`] holding the raw type string.
        #[derive(Clone, Debug, Eq, PartialEq, Hash)]
        #[non_exhaustive]
        pub enum EventType {
            $( $variant, )*
            Unknown(String),
        }

        impl EventType {
            pub fn as_str(&self) -> &str {
                match self {
                    $( EventType::$variant => $name, )*
                    EventType::Unknown(name) => name.as_str(),
                }
            }
        }

        impl From<&str> for EventType {
            fn from(s: &str) -> Self {
                match s {
                    $( $name => EventType::$variant, )*
                    other => EventType::Unknown(other.to_string()),
                }
            }
        }
    };
}

event_types! {
    ChargeAuthorised => "charge.authorised",
    ChargeVoided => "charge.voided",
    ChargeCaptured => "charge.captured",
    ChargeFailed => "charge.failed",
    CustomerCreated => "customer.created",
    CustomerUpdated => "customer.updated",
    CustomerDeleted => "customer.deleted",
    RecipientCreated => "recipient.created",
    RecipientUpdated => "recipient.updated",
    RecipientDeleted => "recipient.deleted",
    RefundCreated => "refund.created",
    RefundSucceeded => "refund.succeeded",
    RefundFailed => "refund.failed",
    TransferCreated => "transfer.created",
    TransferFailed => "transfer.failed",
    DepositCreated => "deposit.created",
    SubMerchantApplicationSubmitted => "sub_merchant_application.submitted",
    SubMerchantApplicationActivated => "sub_merchant_application.activated",
    SubMerchantApplicationDeclined => "sub_merchant_application.declined",
    SubMerchantApplicationOnHold => "sub_merchant_application.on_hold",
    PlanCreated => "plan.created",
    PlanDeleted => "plan.deleted",
    SubscriptionCreated => "subscription.created",
    SubscriptionUnsubscribed => "subscription.unsubscribed",
    SubscriptionCancelled => "subscription.cancelled",
    SubscriptionExpired => "subscription.expired",
    SubscriptionRenewed => "subscription.renewed",
    SubscriptionRenewalFailed => "subscription.renewal_failed",
    DisputeEvidenceRequired => "dispute.evidence_required",
    DisputeResolved => "dispute.resolved",
    DisputeCancelled => "dispute.cancelled",
    DisputeEvidenceUnderReview => "dispute.evidence_under_review",
    DisputeLost => "dispute.lost",
    DisputeWon => "dispute.won",
    DisputeExpired => "dispute.expired",
    DisputeAccepted => "dispute.accepted",
    DisputeArbitrationUnderReview => "dispute.arbitration_under_review",
    DisputeArbitrationWon => "dispute.arbitration_won",
    DisputeArbitrationLost => "dispute.arbitration_lost",
}

impl std::fmt::Display for EventType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for EventType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for EventType {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s: String = Deserialize::deserialize(deserializer)?;
        Ok(EventType::from(s.as_str()))
    }
}

/// The object an [`Event`] relates to, determined by the resource prefix of the event type.
///
/// Objects without a corresponding resource in this library (deposits, sub-merchant
/// applications) and unknown event types are kept as raw JSON in [`EventObject::Other`].
#[derive(Debug)]
pub enum EventObject {
    Charge(Box<Charge>),
    Customer(Box<Customer>),
    Recipient(Box<Recipient>),
    Refund(Box<Refund>),
    Transfer(Box<Transfer>),
    Plan(Box<Plan>),
    Subscription(Box<Subscription>),
    Dispute(Box<Dispute>),
    Other(serde_json::Value),
}

impl EventObject {
    fn from_value(event_type: &EventType, data: serde_json::Value) -> Result<Self, serde_json::Error> {
        let resource = event_type.as_str().split('.').next().unwrap_or_default();
        Ok(match resource {
            "charge" => EventObject::Charge(serde_json::from_value(data)?),
            "customer" => EventObject::Customer(serde_json::from_value(data)?),
            "recipient" => EventObject::Recipient(serde_json::from_value(data)?),
            "refund" => EventObject::Refund(serde_json::from_value(data)?),
            "transfer" => EventObject::Transfer(serde_json::from_value(data)?),
            "plan" => EventObject::Plan(serde_json::from_value(data)?),
            "subscription" => EventObject::Subscription(serde_json::from_value(data)?),
            "dispute" => EventObject::Dispute(serde_json::from_value(data)?),
            _ => EventObject::Other(data),
        })
    }
}

#[derive(Debug)]
pub struct Event {
    pub token: EventId,
    pub event_type: EventType,
    pub data: EventObject,
    pub created_at: Option<OffsetDateTime>,
}

impl<'de> Deserialize<'de> for Event {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct RawEvent {
            token: EventId,
            #[serde(rename = "type")]
            event_type: EventType,
            data: serde_json::Value,
            #[serde(with = "time::serde::iso8601::option")]
            created_at: Option<OffsetDateTime>,
        }

        let raw = RawEvent::deserialize(deserializer)?;
        let data = EventObject::from_value(&raw.event_type, raw.data)
            .map_err(|e| serde::de::Error::custom(format!("invalid data for {} event: {}", raw.event_type, e)))?;

        Ok(Event {
            token: raw.token,
            event_type: raw.event_type,
            data,
            created_at: raw.created_at,
        })
    }
}

impl Event {
    pub fn list(client: &Client, page: Option<u32>, per_page: Option<u32>) -> Response<Page<Event>> {
        let page = page.map(|s| s.to_string());
        let per_page = per_page.map(|s| s.to_string());
        let params = build_map([
            ("page", page.as_deref()),
            ("per_page", per_page.as_deref())
        ]);
        client.get_query("/events", &params)
    }

    pub fn list_with_paginator(client: &Client, per_page: Option<u32>) -> Paginator<'_, Result<Event, PinError>> {
        paginate(
            move |page, per_page| {
                Event::list(client, Some(page), Some(per_page))
            },
            per_page.unwrap_or(25)
        )
    }

    pub fn retrieve(client: &Client, token: &EventId) -> Response<Event> {
        unpack_contained(client.get(&format!("/events/{}", token)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(path: &str) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(path).expect("fixture should exist")).expect("fixture should be JSON")
    }

    #[test]
    fn deserializes_events_page() {
        let page: Page<Event> = serde_json::from_value(fixture("tests/fixtures/get-events.json")).unwrap();
        assert_eq!(page.items[0].event_type, EventType::ChargeCaptured);
        assert!(matches!(&page.items[0].data, EventObject::Charge(charge) if charge.token == "ch_lfUYEBK14zotCTykezJkfg"));
        assert_eq!(page.items[1].event_type, EventType::DepositCreated);
        assert!(matches!(page.items[1].data, EventObject::Other(_)));
    }

    #[test]
    fn unknown_event_type_is_preserved() {
        let event: Event = serde_json::from_str(
            r#"{"token":"evt_1","type":"widget.created","data":{"a":1},"created_at":"2023-06-20T03:10:49Z"}"#
        ).unwrap();
        assert_eq!(event.event_type, EventType::Unknown("widget.created".to_string()));
        assert_eq!(event.event_type.to_string(), "widget.created");
        assert!(matches!(event.data, EventObject::Other(_)));
    }

    #[test]
    fn invalid_data_for_known_type_is_an_error() {
        let result: Result<Event, _> = serde_json::from_str(
            r#"{"token":"evt_1","type":"charge.captured","data":{"a":1},"created_at":"2023-06-20T03:10:49Z"}"#
        );
        assert!(result.unwrap_err().to_string().contains("invalid data for charge.captured event"));
    }
}
