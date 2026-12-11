// Datadog log pipelines that fix how a service's logs are classified.
//
// lexical-service (Bun) writes plain text, which Datadog files as `info`. Its
// `console.error` output, stack traces and Bun's own fatal errors (a startup
// crash such as "Cannot find module") all go to stderr, which the FireLens log
// router records as `@source:stderr`. This pipeline files those lines as
// errors, so status filters, error counts and the per-service error anomaly
// monitor in regressions.ts see them. Each stack-trace line is its own log, so
// one exception counts several times.
//
// A new pipeline runs after the existing ones; nothing earlier sets the status
// of these logs. The cloud-storage-service WAF stack moves its own pipeline to
// the front when it deploys and keeps the rest in order.
import * as datadog from '@pulumi/datadog';

export const lexicalServiceStderrPipeline = new datadog.LogsCustomPipeline(
  'lexical-service-stderr-errors',
  {
    name: 'lexical-service stderr as errors',
    description:
      'Files lexical-service stderr lines as errors. Declared in infra/stacks/monitoring/log-pipelines.ts.',
    isEnabled: true,
    filters: [{ query: 'service:lexical-service' }],
    processors: [
      {
        categoryProcessor: {
          name: 'Mark stderr lines as errors',
          isEnabled: true,
          target: 'level',
          categories: [{ name: 'error', filter: { query: '@source:stderr' } }],
        },
      },
      {
        statusRemapper: {
          name: 'Use level as status',
          isEnabled: true,
          sources: ['level'],
        },
      },
    ],
  }
);
