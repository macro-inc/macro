// Agent model calls: every LLM call the agent harness makes stays searchable,
// with the turn spans above it, so a session's prompt cache misses, tokens and
// latency can be read call by call after Datadog's 15-minute live window.
//
// New, not adopted from the UI. Nothing samples these spans before Datadog:
// the harness exports every span and the agent sidecar ingests all of them.
// Indexing was left to intelligent retention, which keeps about one trace per
// service, resource and outcome per time bucket: a four-turn session kept one
// turn's trace and lost the other three (38 model calls in `ai_usage`, 12
// `chat_streaming` spans indexed). Rig names the span in `resource_name`
// (`operation_name` is `Internal`). Span rate only: whole traces would add
// every tool and gateway span. About 25-30k spans a day in prod
// (chat_streaming about 11k and chat about 5k indexed a day already, a live
// 14-minute ingest sample puts all five names near 28k a day), so about a
// million indexed spans a month.
//
// The `macro.genai.prompt_cache.*` fields on these spans come from
// crates/ai/primitives/agent_loop/src/model/metering_http/prompt_cache.rs.
import * as datadog from '@pulumi/datadog';

new datadog.ApmRetentionFilter('agent-model-call-spans', {
  name: 'Agent harness model calls',
  enabled: true,
  filterType: 'spans-sampling-processor',
  filter: {
    query:
      'service:agent-harness-service resource_name:(chat OR chat_streaming OR invoke_agent OR agent.turn OR agent.acp.prompt)',
  },
  rate: '1.0',
  traceRate: '0',
});
