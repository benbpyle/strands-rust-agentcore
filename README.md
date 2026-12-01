# Strands in Rust on Amazon Bedrock AgentCore

A release assistant built with the Strands Harness SDK for Rust (`strands` 0.1.0 developer preview), Axum, and Amazon Nova Lite. Ask it about a fictional release and it can look up the release record and check whether the scheduled hour falls inside the service's change window.

```mermaid
flowchart LR
    Caller -->|InvokeAgentRuntime| AC[AgentCore Runtime]
    AC -->|POST /invocations| AX[Axum]
    Curl[curl on localhost] -->|POST /invocations| AX
    AX --> SDK[Strands agent loop]
    SDK <-->|ConverseStream| Model[Amazon Nova Lite on Bedrock]
    SDK <--> Tools[Read-only Rust tools]
```

The tools read fixtures compiled into the binary. `get_release` returns the canonical service name and its planned UTC hour. `get_change_window` takes those values and applies an inclusive start and exclusive end. Each request creates a fresh agent with its own conversation and reuses the model client. The server returns one JSON response after the loop finishes.

## Test without AWS credentials

Install Rust via [rustup](https://rustup.rs/). The toolchain file selects Rust 1.96.0.

```sh
cargo test --locked
```

The SDK's mock model makes two scripted tool calls. The HTTP test verifies that the agent passes the actual fixture results back to the model before returning an answer. Other tests cover the health endpoint, empty prompts, and invalid tool arguments such as `"16"` and `25` for the planned hour.

## Run locally with Bedrock

Use AWS credentials with `bedrock:InvokeModelWithResponseStream` on Nova Lite in `us-east-1`. Sign in first if you use IAM Identity Center. The AWS SDK's credential chain picks up your profile or environment credentials.

```sh
export AWS_PROFILE=your-sandbox-profile
export AWS_REGION=us-east-1
cargo run --locked
```

From another terminal in the repository root, try the health check and ask about `REL-1042`.

```sh
curl --fail-with-body http://127.0.0.1:8080/ping
curl --fail-with-body http://127.0.0.1:8080/invocations \
  -H 'Content-Type: application/json' \
  --data-binary @examples/release.json
```

The answer should mention the invoice-generation retry change and that 16:00 UTC is inside the billing API's 14:00–18:00 UTC window. The wording can vary. `REL-1043` exercises an outside-window result, and an unknown ID exercises missing data. `/ping` checks that the process is serving requests. `/invocations` calls Bedrock and uses model tokens.

## Deploy to AgentCore Runtime

Use Docker with ARM64 build support, Node.js 24, and a recent AWS CLI v2 with `bedrock-agentcore invoke-agent-runtime`. Use a sandbox account with permissions to bootstrap CDK, deploy the stack, and invoke its runtime. CDK publishes the ARM64 container to the bootstrap ECR repository, creates the runtime execution role, and provisions a runtime using AgentCore's HTTP protocol. The runtime role can pull from that ECR repository and stream inference with the one Bedrock model the sample uses. The caller signs the invoke request with its own AWS credentials.

```sh
export AWS_PROFILE=your-sandbox-profile
export AWS_REGION=us-east-1
export AWS_DEFAULT_REGION="$AWS_REGION"

cd infra
npm ci
npx cdk bootstrap "aws://$(aws sts get-caller-identity --query Account --output text)/$AWS_REGION"
npx cdk deploy --outputs-file cdk-outputs.json
cd ..

RUNTIME_ARN=$(node -p 'require("./infra/cdk-outputs.json").StrandsRustAgentCore.RuntimeArn')

aws bedrock-agentcore invoke-agent-runtime \
  --agent-runtime-arn "$RUNTIME_ARN" \
  --content-type application/json \
  --accept application/json \
  --payload fileb://examples/release.json \
  response.json

cat response.json
```

The same request file goes to `/invocations` in both environments. AgentCore supplies the authenticated runtime endpoint and execution credentials. Axum serves the container on `0.0.0.0:8080` with `GET /ping` and `POST /invocations`. See the [AgentCore HTTP contract](https://docs.aws.amazon.com/bedrock-agentcore/latest/devguide/runtime-http-protocol-contract.html).

## Clean up

```sh
cd infra
npx cdk destroy StrandsRustAgentCore
```

AgentCore-created CloudWatch log groups and the image in the shared CDK bootstrap ECR repository can persist after stack deletion. Remove the sample's log group and asset image if you no longer need them. Keep shared bootstrap resources in place for other CDK stacks.
