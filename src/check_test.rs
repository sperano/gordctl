use std::path::PathBuf;

use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::fixtures::{client, data};

fn origins() -> Origins {
    Origins {
        server: ServerOrigin::File(PathBuf::from("/c/gordctl/server")),
        token: TokenOrigin::Variable,
    }
}

async fn answering(resp: ResponseTemplate) -> MockServer {
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/graphql"))
        .respond_with(resp)
        .expect(1)
        .mount(&s)
        .await;
    s
}

#[tokio::test]
async fn a_server_that_answers_passes() {
    let s = answering(data(&json!({"projects": []}))).await;
    assert_eq!(check(&client(&s.uri()), &origins()).await, Ok(()));
}

#[tokio::test]
async fn a_refused_token_names_where_it_came_from() {
    let body = json!({"error": "missing, invalid, expired or revoked API token"});
    let s = answering(ResponseTemplate::new(401).set_body_json(body)).await;
    let got = check(&client(&s.uri()), &origins()).await;
    assert_eq!(
        got,
        Err(format!(
            "Gordon at {}/ refused the API token from GORDON_TOKEN \
             (missing, invalid, expired or revoked API token): \
             mint one in the web app (Settings, API tokens)",
            s.uri()
        ))
    );
}

#[tokio::test]
async fn a_server_without_the_api_names_the_server_setting() {
    let s = answering(ResponseTemplate::new(404)).await;
    let got = check(&client(&s.uri()), &origins()).await;
    assert_eq!(
        got,
        Err(format!(
            "{}/, from the server file /c/gordctl/server, does not answer as Gordon's API \
             (not found: Not Found): set it to the token listener's URL",
            s.uri()
        ))
    );
}

#[tokio::test]
async fn a_page_that_is_not_json_names_the_server_setting() {
    let s = answering(ResponseTemplate::new(200).set_body_string("<html>")).await;
    let got = check(&client(&s.uri()), &origins()).await.unwrap_err();
    let want = format!(
        "{}/, from the server file /c/gordctl/server, does not answer as Gordon's API \
         (unreadable answer from Gordon: ",
        s.uri()
    );
    assert!(got.starts_with(&want), "{got}");
    assert!(
        got.ends_with("): set it to the token listener's URL"),
        "{got}"
    );
}

#[tokio::test]
async fn a_graphql_error_names_the_server_setting() {
    let body = json!({"errors": [{"message": "no such field"}], "data": null});
    let s = answering(ResponseTemplate::new(200).set_body_json(body)).await;
    let got = check(&client(&s.uri()), &origins()).await;
    assert_eq!(
        got,
        Err(format!(
            "{}/, from the server file /c/gordctl/server, does not answer as Gordon's API \
             (no such field): set it to the token listener's URL",
            s.uri()
        ))
    );
}

#[tokio::test]
async fn an_unreachable_server_names_the_server_setting() {
    // A port bound then released: nothing listens on it (wiremock pools
    // its servers, so a dropped MockServer still answers).
    let addr = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let uri = format!("http://{addr}");
    let got = check(&client(&uri), &origins()).await.unwrap_err();
    let want = format!("cannot reach Gordon at {uri}/, from the server file /c/gordctl/server: ");
    assert!(got.starts_with(&want), "{got}");
}

#[test]
fn other_refusals_keep_their_own_message() {
    let e = ApiError::Unavailable("database down".into());
    let o = Origins {
        server: ServerOrigin::Setting,
        token: TokenOrigin::Variable,
    };
    assert_eq!(
        explain(&e, "https://g.example/", &o),
        "Gordon at https://g.example/, from --server or GORDON_URL: Gordon is unavailable: database down"
    );
}
