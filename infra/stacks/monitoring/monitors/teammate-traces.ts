// Teammate traces on dev: every span an agent teammate exports stays
// searchable, so a wake's browser steps, `withPage` runs and CAPTCHA solves
// can be read after Datadog's 15-minute live window.
//
// New, not adopted from the UI. Dev only: the teammate runtime (service
// macro-agent, packages/teammate) exported about 3,500 spans over three days
// on dev, of which intelligent retention already indexed about 89%, so the
// filter adds about 400 of its spans in three days. Whole traces add the
// harness and web spans joined to them (a wake's trace can hold thousands of
// gateway spans), still a small share of what dev indexes. Prod keeps the
// default sampling.
import * as datadog from '@pulumi/datadog';

new datadog.ApmRetentionFilter('teammate-dev-traces', {
  name: 'Agent teammate traces (dev)',
  enabled: true,
  filterType: 'spans-sampling-processor',
  filter: { query: 'service:macro-agent env:dev' },
  rate: '1.0',
  traceRate: '1.0',
});
