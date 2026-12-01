# Strands in Rust on Amazon Bedrock AgentCore

A syllabus import troubleshooter built with the Strands Harness SDK for Rust (`strands` 0.1.0 developer preview), Axum, and Amazon Nova Lite. Ask why a fictional import failed. The agent looks up the job, reads its events, and explains where processing stopped.

```mermaid
flowchart LR
    Caller -->|InvokeAgentRuntime| AC[AgentCore Runtime]
    AC -->|POST /invocations| AX[Axum]
    Curl[curl on localhost] -->|POST /invocations| AX
    AX --> SDK[Strands agent loop]
    SDK <-->|ConverseStream| Model[Amazon Nova Lite on Bedrock]
    SDK <--> Tools[Read-only Rust tools]
```

`get_import_status` returns the job state and the last completed stage. `get_import_logs` returns the job's events in order. Both tools read fictional fixtures compiled into the binary. Each HTTP request creates a fresh agent, reuses the model client, and returns one JSON response after the loop finishes.

## Test without AWS credentials

Install Rust via [rustup](https://rustup.rs/). The toolchain file selects Rust 1.96.0.

```sh
cargo test --locked
cargo test --locked diagnoses_failed_import -- --nocapture
```

The HTTP test uses a scripted model to call both Rust tools and verifies the actual fixture data the agent sends back. The second command prints the log lines and final response from that run. The model turns and the answer are scripted for this test.

## Run locally with Bedrock

Use AWS credentials with `bedrock:InvokeModelWithResponseStream` on Nova Lite in `us-east-1`. Sign in first if you use IAM Identity Center. The AWS SDK's credential chain picks up your profile or environment credentials.

```sh
export AWS_PROFILE=your-sandbox-profile
export AWS_REGION=us-east-1
cargo run --locked
```

From another terminal in the repository root, try the health check and ask about `IMP-1042`.

```sh
curl --fail-with-body http://127.0.0.1:8080/ping
curl --fail-with-body http://127.0.0.1:8080/invocations \
  -H 'Content-Type: application/json' \
  --data-binary @examples/import.json
```

The answer should say that text extraction completed and the Bedrock request timed out before producing a course draft. Try `IMP-1043` for an import that's ready for review, or `IMP-9999` for a missing job. `/ping` checks that the process is serving requests. `/invocations` calls Bedrock and uses model tokens.

Watch the server terminal for the agent's own logs. The Strands hooks record the outcome of each model call and the name, call ID, and outcome of each tool call. A request ID ties the lines together. The SDK's `strands_structured_output` tool validates the answer against the Rust schema before the handler returns it as JSON. The invocation summary includes wall-clock time and the SDK's reported model latency and tool execution time.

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
  --payload fileb://examples/import.json \
  response.json

cat response.json
```

The same request file goes to `/invocations` in both environments. Axum serves `GET /ping` and `POST /invocations` on `0.0.0.0:8080`. Look for the model and tool events in the runtime's standard logs in CloudWatch. [AgentCore HTTP contract](https://docs.aws.amazon.com/bedrock-agentcore/latest/devguide/runtime-http-protocol-contract.html) · [View AgentCore runtime logs](https://docs.aws.amazon.com/bedrock-agentcore/latest/devguide/observability-view.html)

Allow several minutes for CloudFormation to finish creating or updating the runtime when AgentCore uses platform V2. It prepares a snapshot before the runtime becomes ready. [AgentCore platform versions](https://docs.aws.amazon.com/bedrock-agentcore/latest/devguide/runtime-how-it-works.html)

## Clean up

```sh
cd infra
npx cdk destroy StrandsRustAgentCore
```

AgentCore-created CloudWatch log groups and the image in the shared CDK bootstrap ECR repository can persist after stack deletion. Remove the sample's log group and asset image if you no longer need them. Keep shared bootstrap resources in place for other CDK stacks.
