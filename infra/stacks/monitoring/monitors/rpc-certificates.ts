import * as datadog from '@pulumi/datadog';
import { graphGroup, prodMonitor, thresholdGraph } from '../prod-monitor';

const title = 'Internal RPC certificate expires within 30 days';
const critical = String(30 * 24 * 60 * 60);
const query = 'min:rpc.tls.certificate.expires_in{env:prod} by {rpc.identity}';

const dashboard = new datadog.Dashboard('internal-rpc-certificates', {
  title: 'Internal RPC certificates',
  layoutType: 'ordered',
  widgets: [
    graphGroup('Certificate lifetime remaining', [
      thresholdGraph({ title, query, critical }),
    ]),
  ],
});

prodMonitor('internal-rpc-certificate-expiry', {
  title,
  service: 'internal-rpc',
  query: `min(last_15m):${query} <= ${critical}`,
  monitorThresholds: { critical },
  pages: true,
  description:
    'A running service is using an internal RPC certificate that needs renewal.',
  dashboard: dashboard.url,
  runbook: 'infra/stacks/internal-pki/README.md#renewal',
});
