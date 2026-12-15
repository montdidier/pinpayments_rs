use pinpayments::{Client, Event, EventObject, EventType};
use httptest::{Expectation, matchers::*, responders::*};
use surf::http::auth::BasicAuth;
use time::macros::datetime;

pub mod common;

#[tokio::test]
async fn list_event_test() {
    let json = common::get_fixture("tests/fixtures/get-events.json");

    let auth = BasicAuth::new("sk_test_12345", "");

    let server = common::SERVER_POOL.get_server();

    server.expect(
        Expectation::matching(
            all_of![
                request::method_path("GET", "/1/events"),
                request::headers(
                    contains((String::from(auth.name().as_str()), String::from(auth.value().as_str())))
                ),
            ]).
            respond_with(json_encoded(json))
    );

    let client = Client::from_url(server.url_str("/1/").as_str(), "sk_test_12345");

    let events = Event::list(&client, None, None).await.unwrap();

    assert_eq!(events.items.len(), 2);
    assert_eq!(events.items[0].token, "evt_12K4fafROQsdI5PdwLkX");
    assert_eq!(events.items[0].event_type, EventType::ChargeCaptured);
    match &events.items[0].data {
        EventObject::Charge(charge) => assert_eq!(charge.token, "ch_lfUYEBK14zotCTykezJkfg"),
        other => panic!("expected a charge, got {:?}", other),
    }

    assert_eq!(events.items[1].event_type, EventType::DepositCreated);
    assert!(matches!(events.items[1].data, EventObject::Other(_)));
}

#[tokio::test]
async fn retrieve_event_test() {
    let json = common::get_fixture("tests/fixtures/get-event.json");

    let auth = BasicAuth::new("sk_test_12345", "");

    let server = common::SERVER_POOL.get_server();

    server.expect(
        Expectation::matching(
            all_of![
                request::method_path("GET", "/1/events/evt_12K4fafROQsdI5PdwLkX"),
                request::headers(
                    contains((String::from(auth.name().as_str()), String::from(auth.value().as_str())))
                ),
            ]).
            respond_with(json_encoded(json))
    );

    let client = Client::from_url(server.url_str("/1/").as_str(), "sk_test_12345");

    let event = Event::retrieve(&client, &"evt_12K4fafROQsdI5PdwLkX".parse().unwrap()).await.unwrap();

    assert_eq!(event.token, "evt_12K4fafROQsdI5PdwLkX");
    assert_eq!(event.event_type, EventType::ChargeCaptured);
    assert_eq!(event.created_at.unwrap(), datetime!(2023-06-20 03:10:49 UTC));
    match event.data {
        EventObject::Charge(charge) => {
            assert_eq!(charge.amount, 400);
            assert!(charge.captured);
        }
        other => panic!("expected a charge, got {:?}", other),
    }
}
