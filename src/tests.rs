use std::sync::Arc;

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header::CONTENT_TYPE},
};
use serde_json::{Value, json};
use strands::{
    testing::{MockModel, MockTurn},
    tools::STRUCTURED_OUTPUT_TOOL_NAME,
    types::{ContentBlock, ToolResultBlock, ToolResultContent, ToolResultStatus, ToolUseBlock},
};
use tower::ServiceExt;

use super::app;

fn answer_turn(answer: &str) -> MockTurn {
    MockTurn::content([ContentBlock::ToolUse(ToolUseBlock::new(
        STRUCTURED_OUTPUT_TOOL_NAME,
        "final_answer",
        json!({"answer": answer}),
    ))])
}

fn last_tool_result(request: &strands::ModelRequest) -> &ToolResultBlock {
    let content = &request.messages.last().unwrap().content;
    let [ContentBlock::ToolResult(result)] = content.as_slice() else {
        panic!("Expected one tool result, received {content:?}");
    };
    result
}

fn json_tool_result(result: &ToolResultBlock) -> &Value {
    assert_eq!(result.status, ToolResultStatus::Success);
    let [ToolResultContent::Json(output)] = result.content.as_slice() else {
        panic!("Expected a JSON tool result, received {:?}", result.content);
    };
    &output.json
}

#[tokio::test]
async fn diagnoses_failed_import() {
    const ANSWER: &str = "IMP-1042 finished text extraction, then the Bedrock request timed out before returning a course draft.";

    let model = MockModel::new()
        .with_turn(MockTurn::content([ContentBlock::ToolUse(
            ToolUseBlock::new(
                "get_import_status",
                "status_lookup",
                json!({"job_id": "imp-1042"}),
            ),
        )]))
        .with_turn(MockTurn::content([ContentBlock::ToolUse(
            ToolUseBlock::new(
                "get_import_logs",
                "log_lookup",
                json!({"job_id": "IMP-1042"}),
            ),
        )]))
        .with_turn(answer_turn(ANSWER));

    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_target(false)
        .with_ansi(false)
        .with_test_writer()
        .finish();
    tracing::subscriber::set_global_default(subscriber).unwrap();
    let request = Request::post("/invocations")
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(include_str!("../examples/import.json")))
        .unwrap();
    let response = app(Arc::new(model.clone())).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 8192).await.unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["answer"], ANSWER);
    println!("{body}");

    let requests = model.requests();
    assert_eq!(requests.len(), 3);

    let status_result = last_tool_result(&requests[1]);
    assert_eq!(status_result.tool_use_id, "status_lookup");
    let status = json_tool_result(status_result);
    assert_eq!(status["job_id"], "IMP-1042");
    assert_eq!(status["state"], "failed");
    assert_eq!(status["last_completed_stage"], "text_extraction");

    let logs_result = last_tool_result(&requests[2]);
    assert_eq!(logs_result.tool_use_id, "log_lookup");
    let logs = json_tool_result(logs_result);
    assert_eq!(logs["job_id"], "IMP-1042");
    let events = logs["events"].as_array().unwrap();
    assert_eq!(events[1]["stage"], "text_extraction");
    assert_eq!(events[1]["outcome"], "completed");
    assert_eq!(events[2]["stage"], "course_draft");
    assert_eq!(events[2]["outcome"], "failed");
    assert_eq!(
        events[2]["detail"],
        "Bedrock request timed out before a draft was returned."
    );
}

#[tokio::test]
async fn reports_an_unknown_job() {
    let model = MockModel::new()
        .with_turn(MockTurn::content([ContentBlock::ToolUse(
            ToolUseBlock::new(
                "get_import_status",
                "unknown_job",
                json!({"job_id": "IMP-9999"}),
            ),
        )]))
        .with_turn(answer_turn("I couldn't find that import job."));

    let answer = super::run_agent(Arc::new(model.clone()), "What happened to IMP-9999?")
        .await
        .unwrap();
    assert_eq!(answer.answer, "I couldn't find that import job.");

    let requests = model.requests();
    assert_eq!(requests.len(), 2);
    let result = last_tool_result(&requests[1]);
    assert_eq!(result.status, ToolResultStatus::Success);
    assert_eq!(result.content, [ToolResultContent::text("null")]);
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
