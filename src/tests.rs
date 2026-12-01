use std::sync::Arc;

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header::CONTENT_TYPE},
};
use serde_json::{Value, json};
use strands::{
    testing::{MockModel, MockTurn},
    types::{ContentBlock, ToolResultContent, ToolResultStatus, ToolUseBlock},
};
use tower::ServiceExt;

use super::app;

#[tokio::test]
async fn invocation_passes_real_tool_results_back_to_the_model() {
    let model = MockModel::new()
        .with_turn(MockTurn::content([ContentBlock::ToolUse(
            ToolUseBlock::new(
                "get_release",
                "release_lookup",
                json!({"release_id": "REL-1042"}),
            ),
        )]))
        .with_turn(MockTurn::content([ContentBlock::ToolUse(
            ToolUseBlock::new(
                "get_change_window",
                "window_lookup",
                json!({"service": "billing-api", "planned_hour_utc": 16}),
            ),
        )]))
        .with_turn("REL-1042 is inside the billing-api change window.");

    let request = Request::post("/invocations")
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(include_str!("../examples/release.json")))
        .unwrap();
    let response = app(Arc::new(model.clone())).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 8192).await.unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        body["answer"],
        "REL-1042 is inside the billing-api change window."
    );

    let requests = model.requests();
    assert_eq!(requests.len(), 3);
    for (request, tool_use_id, key, expected) in [
        (
            &requests[1],
            "release_lookup",
            "planned_hour_utc",
            json!(16),
        ),
        (&requests[2], "window_lookup", "inside_window", json!(true)),
    ] {
        let content = &request.messages.last().unwrap().content;
        let [ContentBlock::ToolResult(result)] = content.as_slice() else {
            panic!("Expected one tool result, received {content:?}");
        };
        assert_eq!(result.tool_use_id, tool_use_id);
        let [ToolResultContent::Json(output)] = result.content.as_slice() else {
            panic!("Expected JSON tool output, received {:?}", result.content);
        };
        assert_eq!(output.json[key], expected);
    }
}

#[tokio::test]
async fn tool_rejects_a_string_hour_and_an_out_of_range_hour() {
    for hour in [json!("16"), json!(25)] {
        let model = MockModel::new()
            .with_turn(MockTurn::content([ContentBlock::ToolUse(
                ToolUseBlock::new(
                    "get_change_window",
                    "invalid_hour",
                    json!({"service": "billing-api", "planned_hour_utc": hour}),
                ),
            )]))
            .with_turn("I couldn't check the release window.");

        super::run_agent(Arc::new(model.clone()), "Check the change window.")
            .await
            .unwrap();

        let requests = model.requests();
        let content = &requests[1].messages.last().unwrap().content;
        let [ContentBlock::ToolResult(result)] = content.as_slice() else {
            panic!("Expected an error for planned hour {hour}, received {content:?}");
        };
        assert_eq!(result.tool_use_id, "invalid_hour");
        assert_eq!(
            result.status,
            ToolResultStatus::Error,
            "planned hour {hour}"
        );
    }
}

#[tokio::test]
async fn ping_and_empty_prompt_work_without_a_model_call() {
    let model = MockModel::new();
    let router = app(Arc::new(model.clone()));

    let response = router
        .clone()
        .oneshot(Request::get("/ping").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 8192).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({"status": "Healthy"})
    );

    let request = Request::post("/invocations")
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"prompt":" "}"#))
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(model.requests().is_empty());
}
