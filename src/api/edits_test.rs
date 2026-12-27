use serde_json::json;
use wiremock::matchers::body_partial_json;
use wiremock::{Mock, MockServer};

use super::*;
use crate::fixtures::{client, data};

#[tokio::test]
async fn the_description_of_no_task_is_none() {
    let server = MockServer::start().await;
    Mock::given(body_partial_json(json!({"variables": {"id": "9"}})))
        .respond_with(data(&json!({"task": null})))
        .mount(&server)
        .await;
    assert_eq!(
        description(&client(&server.uri()), "9").await.unwrap(),
        None
    );
}

#[tokio::test]
async fn description_reads_a_task_without_one_as_none() {
    let server = MockServer::start().await;
    Mock::given(body_partial_json(json!({"variables": {"id": "151"}})))
        .respond_with(data(&json!({"task": {
            "id": "151", "description": null, "descriptionFormat": "MARKDOWN"
        }})))
        .mount(&server)
        .await;
    let d = description(&client(&server.uri()), "151")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(d.description, None);
    assert_eq!(d.description_format, "MARKDOWN");
}

#[tokio::test]
async fn edit_description_sends_the_text_and_answers_what_gordon_stored() {
    let server = MockServer::start().await;
    Mock::given(body_partial_json(json!({
        "variables": {"id": "151", "description": "new *text*"}
    })))
    .respond_with(data(&json!({"editDescription": {
        "id": "151", "description": "new *text*", "descriptionFormat": "MARKDOWN"
    }})))
    .mount(&server)
    .await;
    let d = edit_description(&client(&server.uri()), "151", "new *text*")
        .await
        .unwrap();
    assert_eq!(d.description.as_deref(), Some("new *text*"));
    assert_eq!(d.description_format, "MARKDOWN");
}
