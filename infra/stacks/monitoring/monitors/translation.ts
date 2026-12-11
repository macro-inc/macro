// Message translation in agent-harness-service, and the lexical-service text
// masking it depends on.
//
// New monitors, not adopted from the UI, so they are not `protect`ed. There
// is no baseline yet: traffic is small, and each threshold is a starting point.
// Neither pages.
//
// The spans below are their contract; renaming one, or rewording an error,
// silently empties a metric:
//
// - `translation.translate` (`TranslationService::translate_enabled` in
//   crates/ai/primitives/message_translation/core/src/service.rs), one per
//   enabled request. `err` marks it failed with the `TranslationError` text as
//   `@error.message`. Only these three are the server's fault: "translation
//   source unavailable", "translation preparation unavailable" (lexical-service
//   masking) and "translation provider failed". Bad requests, missing sources
//   and messages too long are also errors on the span; they are not counted.
// - `lexical.text_mask` (`LexicalClient::text_mask` in
//   crates/clients/services/lexical_client/src/text_mask.rs), the caller's view
//   of `POST /lexical/text/mask`. It fails when lexical-service answers non-2xx
//   or can't be reached: a 404 means the deployed lexical-service predates the
//   route.
//
// Both are `operation_name:Internal` with the span name as `resource_name`.
// Custom spans produce no trace metrics, and span queries see only indexed
// spans, so span-based metrics count every ingested span.
import * as datadog from '@pulumi/datadog';
import { goalertWebhooks } from '../goalert';
import { notify, RENOTIFY_MINUTES } from '../notify';

const TRANSLATE =
  'service:agent-harness-service resource_name:translation.translate';
const SERVER_ERRORS =
  'status:error @error.message:("translation source unavailable" OR "translation preparation unavailable" OR "translation provider failed")';
const TEXT_MASK = 'resource_name:lexical.text_mask';

const byEnv = { path: 'env', tagName: 'env' };
const byError = { path: '@error.message', tagName: 'error' };

function count(
  resourceName: string,
  name: string,
  query: string,
  groupBies: datadog.types.input.SpansMetricGroupBy[]
): void {
  new datadog.SpansMetric(resourceName, {
    name,
    compute: { aggregationType: 'count' },
    filter: { query },
    groupBies,
  });
}

count('translation-requests', 'macro.translation.requests', TRANSLATE, [byEnv]);
count(
  'translation-server-errors',
  'macro.translation.server_errors',
  `${TRANSLATE} ${SERVER_ERRORS}`,
  [byEnv, byError]
);
count('lexical-text-mask-calls', 'macro.lexical.text_mask.calls', TEXT_MASK, [
  byEnv,
]);
count(
  'lexical-text-mask-errors',
  'macro.lexical.text_mask.errors',
  `${TEXT_MASK} status:error`,
  [byEnv]
);

// Failures over the hour's requests plus a floor, so a few failures at low
// volume don't alert: with no other traffic, two failures warn and four alert.
const FLOOR = 10;
const failureRate = (errors: string, requests: string) =>
  `sum:${errors}{env:prod}.as_count() / (sum:${requests}{env:prod}.as_count() + ${FLOOR})`;

function failureMonitor(
  name: string,
  args: { name: string; query: string; description: string }
): datadog.Monitor {
  return new datadog.Monitor(
    name,
    {
      name: args.name,
      type: 'query alert',
      query: `sum(last_1h):${args.query} > 0.25`,
      message: `${args.description}

${notify({ pages: false })}`,
      tags: [
        'env:prod',
        'service:agent-harness-service',
        'feature:translation',
      ],
      priority: '3',
      monitorThresholds: { critical: '0.25', warning: '0.1' },
      renotifyInterval: RENOTIFY_MINUTES,
      // Sparse counts: an empty hour reads as no failures, not missing data.
      requireFullWindow: false,
      onMissingData: 'default',
      includeTags: true,
      notifyAudit: false,
    },
    { dependsOn: goalertWebhooks }
  );
}

export const translationFailing = failureMonitor('translation-failing', {
  name: '[PROD] Message translation failing',
  query: failureRate(
    'macro.translation.server_errors',
    'macro.translation.requests'
  ),
  description: `Message translations are failing on the server's side ({{value}} of the hour's requests, floor included).

\`translation preparation unavailable\` means lexical-service masking failed: check
the \`[PROD] Lexical text masking failing\` monitor and lexical-service's
deployments. \`translation provider failed\` is the model provider.

- [Failed translations](https://us5.datadoghq.com/apm/traces?query=service%3Aagent-harness-service%20resource_name%3Atranslation.translate%20status%3Aerror%20env%3Aprod)`,
});

export const lexicalTextMaskFailing = failureMonitor(
  'lexical-text-mask-failing',
  {
    name: '[PROD] Lexical text masking failing',
    query: failureRate(
      'macro.lexical.text_mask.errors',
      'macro.lexical.text_mask.calls'
    ),
    description: `Calls to lexical-service \`POST /text/mask\` are failing ({{value}} of the hour's calls, floor included), so translations can't be prepared.

\`@error.message\` on the failed spans has the status: a 404 means the running
lexical-service build predates the route (a failed deploy rolls back to the
old build: check \`[PROD] ECS deployment failed and rolled back\`); 5xx or a
transport error means lexical-service is down or crashing.

- [Failed calls](https://us5.datadoghq.com/apm/traces?query=resource_name%3Alexical.text_mask%20status%3Aerror%20env%3Aprod)
- [lexical-service errors](https://us5.datadoghq.com/logs?query=service%3Alexical-service%20env%3Aprod%20status%3Aerror)`,
  }
);
