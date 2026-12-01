mod release;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use strands::{Agent, BedrockModel, Model, tool_list};

use release::{GetChangeWindow, GetRelease};

const DEFAULT_MODEL_ID: &str = "amazon.nova-lite-v1:0";
const SYSTEM_PROMPT: &str = "You help engineers look up planned software releases. \
    Use get_release for the release record and get_change_window for its service's UTC change window. \
    Report the window check from the tool result. Say when data is missing. \
    You can explain what the records say, but you cannot approve or start a deployment.";

#[derive(Deserialize)]
struct Invocation {
    prompt: String,
}

#[derive(Serialize)]
struct Answer {
    answer: String,
}

#[derive(Serialize)]
struct Health {
    status: &'static str,
}

#[derive(Serialize)]
struct ErrorResponse {
    error: &'static str,
}

type HttpError = (StatusCode, Json<ErrorResponse>);

fn app(model: Arc<dyn Model>) -> Router {
    Router::new()
        .route(
            "/ping",
            get(|| async { Json(Health { status: "Healthy" }) }),
        )
        .route("/invocations", post(invoke))
        .layer(DefaultBodyLimit::max(8 * 1024))
        .with_state(model)
}

async fn invoke(
    State(model): State<Arc<dyn Model>>,
    Json(request): Json<Invocation>,
) -> Result<Json<Answer>, HttpError> {
    let prompt = request.prompt.trim();
    if prompt.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: "prompt must not be empty",
            }),
        ));
    }

    let answer = run_agent(model, prompt).await.map_err(|error| {
        tracing::error!(%error, "Agent invocation failed");
        (
            StatusCode::BAD_GATEWAY,
            Json(ErrorResponse {
                error: "agent invocation failed",
            }),
        )
    })?;
    Ok(Json(Answer { answer }))
}

async fn run_agent(model: Arc<dyn Model>, prompt: &str) -> strands::Result<String> {
    // Reuse the model client while giving every request its own conversation.
    let mut agent = Agent::builder()
        .model(model)
        .system_prompt(SYSTEM_PROMPT)
        .tools(tool_list![GetRelease, GetChangeWindow])
        .printer(false)
        .build()?;

    let result = agent.invoke(prompt).await;
    let shutdown = agent.shutdown().await;
    let result = result?;
    shutdown?;
    Ok(result.to_string())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt().with_target(false).init();
    let model_id =
        std::env::var("BEDROCK_MODEL_ID").unwrap_or_else(|_| DEFAULT_MODEL_ID.to_owned());
    let model = BedrockModel::builder()
        .model_id(model_id)
        .max_tokens(1024)
        .build();
    let bind_address =
        std::env::var("BIND_ADDRESS").unwrap_or_else(|_| "127.0.0.1:8080".to_owned());
    let listener = tokio::net::TcpListener::bind(&bind_address).await?;

    tracing::info!(address = %listener.local_addr()?, "Listening");
    axum::serve(listener, app(Arc::new(model))).await?;
    Ok(())
}
