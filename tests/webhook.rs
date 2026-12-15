use pinpayments::{Client, Webhook};
use httptest::{Expectation, matchers::*, responders::*};
use surf::http::auth::BasicAuth;
use time::macros::datetime;

pub mod common;

#[tokio::test]
async fn list_webhook_test() {
    let json = common::get_fixture("tests/fixtures/get-webhooks.json");

    let auth = BasicAuth::new("sk_test_12345", "");

    let server = common::SERVER_POOL.get_server();

    server.expect(
        Expectation::matching(
            all_of![
                request::method_path("GET", "/1/webhooks"),
                request::headers(
                    contains((String::from(auth.name().as_str()), String::from(auth.value().as_str())))
                ),
            ]).
            respond_with(json_encoded(json))
    );

    let client = Client::from_url(server.url_str("/1/").as_str(), "sk_test_12345");

    let webhooks = Webhook::list(&client, None, None).await.unwrap();

    assert_eq!(webhooks.items[0].token, "whr_87H4fafROQsdI5PrtyI");
    assert_eq!(webhooks.items[0].status, "completed");
    assert_eq!(webhooks.items[0].event_token, "evt_12K4fafROQsdI5PdwLkX");
    assert_eq!(webhooks.items[0].webhook_endpoint_token, "whe_4I23afROQsdI5Csjo");
    assert_eq!(webhooks.items[0].accepted_at.unwrap(), datetime!(2023-06-20 03:10:49 UTC));
    assert!(webhooks.items[0].next_run.is_none());
    assert!(webhooks.items[0].errors.is_empty());
}

#[tokio::test]
async fn retrieve_webhook_test() {
    let json = common::get_fixture("tests/fixtures/get-webhook.json");

    let auth = BasicAuth::new("sk_test_12345", "");

    let server = common::SERVER_POOL.get_server();

    server.expect(
        Expectation::matching(
            all_of![
                request::method_path("GET", "/1/webhooks/whr_87H4fafROQsdI5PrtyI"),
                request::headers(
                    contains((String::from(auth.name().as_str()), String::from(auth.value().as_str())))
                ),
            ]).
            respond_with(json_encoded(json))
    );

    let client = Client::from_url(server.url_str("/1/").as_str(), "sk_test_12345");

    let webhook = Webhook::retrieve(&client, &"whr_87H4fafROQsdI5PrtyI".parse().unwrap()).await.unwrap();

    assert_eq!(webhook.status, "retrying");
    assert_eq!(webhook.retries, 1);
    assert_eq!(webhook.next_run.unwrap(), datetime!(2023-06-20 03:11:49 UTC));
    let error = &webhook.errors["2023-06-20 03:10:49 UTC"];
    assert_eq!(error.error, "unexpected_http_code");
    assert_eq!(error.error_description, "Unexpected http code 405");
}

#[tokio::test]
async fn replay_webhook_test() {
    let json = common::get_fixture("tests/fixtures/replay-webhook.json");

    let auth = BasicAuth::new("sk_test_12345", "");

    let server = common::SERVER_POOL.get_server();

    server.expect(
        Expectation::matching(
            all_of![
                request::method_path("PUT", "/1/webhooks/whr_87H4fafROQsdI5PrtyI/replay"),
                request::headers(
                    contains((String::from(auth.name().as_str()), String::from(auth.value().as_str())))
                ),
            ]).
            respond_with(json_encoded(json))
    );

    let client = Client::from_url(server.url_str("/1/").as_str(), "sk_test_12345");

    let webhook = Webhook::replay(&client, &"whr_87H4fafROQsdI5PrtyI".parse().unwrap()).await.unwrap();

    assert_eq!(webhook.status, "pending");
    assert_eq!(webhook.retries, 0);
}
