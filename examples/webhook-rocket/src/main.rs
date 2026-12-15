//! Receives Pin Payments webhooks with Rocket.
//!
//! Create a webhook endpoint pointing at `https://<your host>/pinpayments_webhooks` (e.g. with
//! `WebhookEndpoint::create`) and run with its signing key:
//!
//! ```sh
//! PINPAYMENTS_WEBHOOK_KEY=<endpoint key> cargo run
//! ```
#[macro_use]
extern crate rocket;
use pinpayments::{Charge, Dispute, EventObject, EventType, Webhook};
use rocket::State;
use rocket::data::{self, Data, FromData, ToByteUnit};
use rocket::http::Status;
use rocket::outcome::Outcome;
use rocket::request::{FromRequest, Request};

pub struct WebhookKey(String);

pub struct PinpaymentsSignature<'a> {
    pub signature: &'a str,
}

/// The raw request body. Signature verification needs the body exactly as it was sent.
pub struct Payload {
    pub contents: String,
}

#[launch]
async fn rocket() -> _ {
    let key = std::env::var("PINPAYMENTS_WEBHOOK_KEY").expect("PINPAYMENTS_WEBHOOK_KEY must be set");
    rocket::build()
        .manage(WebhookKey(key))
        .mount("/", routes![pinpayments_webhooks])
}

#[post("/pinpayments_webhooks", data = "<payload>")]
pub async fn pinpayments_webhooks(
    key: &State<WebhookKey>,
    pinpayments_signature: PinpaymentsSignature<'_>,
    payload: Payload,
) -> Status {
    let event = match Webhook::construct_event(&payload.contents, pinpayments_signature.signature, &key.0) {
        Ok(event) => event,
        Err(e) => {
            println!("Rejected webhook: {}", e);
            return Status::BadRequest;
        }
    };

    println!("Received {} ({})", event.event_type, event.token);

    // Any non-2xx response makes Pin Payments retry the webhook.
    let result = match (event.event_type, event.data) {
        (EventType::ChargeCaptured, EventObject::Charge(charge)) => charge_captured(*charge),
        (EventType::DisputeEvidenceRequired, EventObject::Dispute(dispute)) => dispute_evidence_required(*dispute),
        _ => Ok(()),
    };

    match result {
        Ok(_) => Status::Ok,
        Err(_) => Status::InternalServerError,
    }
}

fn charge_captured<'a>(charge: Charge) -> Result<(), &'a str> {
    println!("Charge {} captured for {} {}", charge.token, charge.amount, charge.currency);
    Ok(())
}

fn dispute_evidence_required<'a>(dispute: Dispute) -> Result<(), &'a str> {
    println!("Dispute {} requires evidence by {:?}", dispute.token, dispute.evidence_required_by);
    Ok(())
}

#[derive(Debug)]
pub enum Error {
    TooLarge,
    Io(std::io::Error),
}

#[rocket::async_trait]
impl<'r> FromData<'r> for Payload {
    type Error = Error;

    async fn from_data(req: &'r Request<'_>, data: Data<'r>) -> data::Outcome<'r, Self> {
        let limit = req.limits().get("json").unwrap_or_else(|| 1.mebibytes());

        let contents = match data.open(limit).into_string().await {
            Ok(string) if string.is_complete() => string.into_inner(),
            Ok(_) => return Outcome::Error((Status::PayloadTooLarge, Error::TooLarge)),
            Err(e) => return Outcome::Error((Status::InternalServerError, Error::Io(e))),
        };
        Outcome::Success(Payload { contents })
    }
}

#[rocket::async_trait]
impl<'r> FromRequest<'r> for PinpaymentsSignature<'r> {
    type Error = &'r str;

    async fn from_request(req: &'r Request<'_>) -> rocket::request::Outcome<Self, Self::Error> {
        match req.headers().get_one("Pin-Signature") {
            None => Outcome::Error((Status::BadRequest, "No signature provided")),
            Some(signature) => Outcome::Success(PinpaymentsSignature { signature }),
        }
    }
}
