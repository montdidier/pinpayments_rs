use pinpayments::{Client, CreateWebhookEndpoint, WebhookEndpoint};
use httptest::{Expectation, matchers::*, responders::*};
use surf::http::auth::BasicAuth;
use time::macros::datetime;
use http::StatusCode;

pub mod common;

#[tokio::test]
async fn create_webhook_endpoint_test() {
    let json = common::get_fixture("tests/fixtures/create-webhook-endpoint.json");

    let auth = BasicAuth::new("sk_test_12345", "");

    let server = common::SERVER_POOL.get_server();

    server.expect(
        Expectation::matching(
            all_of![
                request::method_path("POST", "/1/webhook_endpoints"),
                request::body(url_decoded(contains(("url", "https://example.org/webhooks/")))),
                request::headers(
                    contains((String::from(auth.name().as_str()), String::from(auth.value().as_str())))
                ),
            ]).
            respond_with(status_code(201).body(json.to_string()))
    );

    let client = Client::from_url(server.url_str("/1/").as_str(), "sk_test_12345");

    let endpoint = WebhookEndpoint::create(
        &client,
        CreateWebhookEndpoint { url: "https://example.org/webhooks/" }
    )
    .await
    .unwrap();

    assert_eq!(endpoint.token, "whe_4I23afROQsdI5Csjo");
    assert_eq!(endpoint.key, "vSeHhoa0amv38tF3pXDtPA");
    assert_eq!(endpoint.url, "https://example.org/webhooks/");
    assert_eq!(endpoint.created_at.unwrap(), datetime!(2023-06-20 03:10:49 UTC));
}

#[tokio::test]
async fn list_webhook_endpoint_test() {
    let json = common::get_fixture("tests/fixtures/get-webhook-endpoints.json");

    let auth = BasicAuth::new("sk_test_12345", "");

    let server = common::SERVER_POOL.get_server();

    server.expect(
        Expectation::matching(
            all_of![
                request::method_path("GET", "/1/webhook_endpoints"),
                request::headers(
                    contains((String::from(auth.name().as_str()), String::from(auth.value().as_str())))
                ),
            ]).
            respond_with(json_encoded(json))
    );

    let client = Client::from_url(server.url_str("/1/").as_str(), "sk_test_12345");

    let endpoints = WebhookEndpoint::list(&client, None, None).await.unwrap();

    assert_eq!(endpoints.items[0].token, "whe_4I23afROQsdI5Csjo");
    assert_eq!(endpoints.pagination.count, 1);
}

#[tokio::test]
async fn retrieve_webhook_endpoint_test() {
    let json = common::get_fixture("tests/fixtures/get-webhook-endpoint.json");

    let auth = BasicAuth::new("sk_test_12345", "");

    let server = common::SERVER_POOL.get_server();

    server.expect(
        Expectation::matching(
            all_of![
                request::method_path("GET", "/1/webhook_endpoints/whe_4I23afROQsdI5Csjo"),
                request::headers(
                    contains((String::from(auth.name().as_str()), String::from(auth.value().as_str())))
                ),
            ]).
            respond_with(json_encoded(json))
    );

    let client = Client::from_url(server.url_str("/1/").as_str(), "sk_test_12345");

    let endpoint = WebhookEndpoint::retrieve(&client, &"whe_4I23afROQsdI5Csjo".parse().unwrap()).await.unwrap();

    assert_eq!(endpoint.key, "vSeHhoa0amv38tF3pXDtPA");
}

#[tokio::test]
async fn delete_webhook_endpoint_test() {
    let auth = BasicAuth::new("sk_test_12345", "");

    let server = common::SERVER_POOL.get_server();

    server.expect(
        Expectation::matching(
            all_of![
                request::method_path("DELETE", "/1/webhook_endpoints/whe_4I23afROQsdI5Csjo"),
                request::headers(
                    contains((String::from(auth.name().as_str()), String::from(auth.value().as_str())))
                ),
            ]).
            respond_with(status_code(204))
    );

    let client = Client::from_url(server.url_str("/1/").as_str(), "sk_test_12345");

    let result = WebhookEndpoint::delete(&client, &"whe_4I23afROQsdI5Csjo".parse().unwrap()).await.unwrap();

    assert_eq!(result, StatusCode::NO_CONTENT);
}
