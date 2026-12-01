import { fileURLToPath } from "node:url";
import { App, CfnOutput, IgnoreMode, Stack } from "aws-cdk-lib";
import { CfnRuntime } from "aws-cdk-lib/aws-bedrockagentcore";
import { DockerImageAsset, Platform } from "aws-cdk-lib/aws-ecr-assets";
import { PolicyStatement, Role, ServicePrincipal } from "aws-cdk-lib/aws-iam";

const app = new App();
const stack = new Stack(app, "StrandsRustAgentCore", {
  env: {
    account: process.env.CDK_DEFAULT_ACCOUNT,
    region: process.env.CDK_DEFAULT_REGION ?? "us-east-1",
  },
});

const runtimeName = "strands_rust_import_troubleshooter";
const modelId = "amazon.nova-lite-v1:0";
const contextDir = fileURLToPath(new URL("../", import.meta.url));
const image = new DockerImageAsset(stack, "AgentImage", {
  directory: contextDir,
  ignoreMode: IgnoreMode.DOCKER,
  platform: Platform.LINUX_ARM64,
});

const role = new Role(stack, "RuntimeRole", {
  assumedBy: new ServicePrincipal("bedrock-agentcore.amazonaws.com", {
    conditions: {
      StringEquals: { "aws:SourceAccount": stack.account },
      ArnLike: { "aws:SourceArn": `arn:${stack.partition}:bedrock-agentcore:${stack.region}:${stack.account}:*` },
    },
  }),
});

image.repository.grantPull(role);
role.addToPolicy(new PolicyStatement({
  actions: ["bedrock:InvokeModelWithResponseStream"],
  resources: [`arn:${stack.partition}:bedrock:${stack.region}::foundation-model/${modelId}`],
}));

const runtimeLogGroup = `arn:${stack.partition}:logs:${stack.region}:${stack.account}:log-group:/aws/bedrock-agentcore/runtimes/${runtimeName}-*`;
role.addToPolicy(new PolicyStatement({
  actions: ["logs:CreateLogGroup", "logs:DescribeLogStreams", "logs:PutResourcePolicy"],
  resources: [runtimeLogGroup],
}));
role.addToPolicy(new PolicyStatement({
  actions: ["logs:CreateLogStream", "logs:PutLogEvents"],
  resources: [`${runtimeLogGroup}:log-stream:*`],
}));
role.addToPolicy(new PolicyStatement({
  actions: ["logs:DescribeLogGroups"],
  resources: [`arn:${stack.partition}:logs:${stack.region}:${stack.account}:log-group:*`],
}));

const runtime = new CfnRuntime(stack, "Runtime", {
  agentRuntimeName: runtimeName,
  agentRuntimeArtifact: { containerConfiguration: { containerUri: image.imageUri } },
  environmentVariables: { BEDROCK_MODEL_ID: modelId },
  networkConfiguration: { networkMode: "PUBLIC" },
  protocolConfiguration: "HTTP",
  roleArn: role.roleArn,
});
runtime.node.addDependency(role);

new CfnOutput(stack, "RuntimeArn", { value: runtime.attrAgentRuntimeArn });
new CfnOutput(stack, "RuntimeId", { value: runtime.attrAgentRuntimeId });
