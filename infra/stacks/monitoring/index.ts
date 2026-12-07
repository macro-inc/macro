// Datadog monitors and synthetic tests.
//
// Every monitor in the org is declared here, and every one notifies through
// notify.ts. See README.md before deploying — the 34 monitors under `monitors/`
// are adopted, not created, and a program that stops declaring one deletes it.

// Adopted from the Datadog UI.
import './monitors/cache';
import './monitors/compute';
import './monitors/dynamodb';
import './monitors/load-balancer';
import './monitors/logs';
import './monitors/opensearch';
import './monitors/rds';
import './monitors/rum';
import './monitors/ses';
import './synthetics';

// Declared here first.
import './goalert';
import './monitors/agent-browser-proxies';
import { agentSessionsDashboard } from './monitors/agent-sessions';
import './monitors/ai-editing';
import './monitors/ai-providers';
import './monitors/calls';
import './monitors/computer-capacity';
import './monitors/computers';
import './monitors/connector-service';
import './monitors/event-streams';
import './monitors/firecracker';
import './monitors/graphql-soup';
import './monitors/harness-presence';
import './monitors/harness-runtimes';
import './monitors/imap-credentials';
import './monitors/imap-host-catchup';
import './monitors/imap-mailbox-backlog';
import './monitors/macrodb';
import './monitors/oauth';
import './monitors/openbao';
import './monitors/outlook-sync';
import './monitors/queues';
import './monitors/redis';
import './monitors/regressions';
import './monitors/routine-suggestions';
import './monitors/soup-sync-stream';
import './monitors/storage-pool';
import './monitors/stripe-inbox';
import { teammateSkillsDashboard } from './monitors/teammate-skills';
import './monitors/teammate-traces';
import './monitors/whatsapp-session';
import { notificationRetentionDashboard } from './monitors/notification-retention';
import { searchFreshnessDashboard } from './monitors/search-freshness';
import { webPerformanceDashboard } from './dashboards/web-performance';
import { connectorServiceDashboard } from './dashboards/connector-service';

export const notificationRetentionDashboardUrl =
  notificationRetentionDashboard.url;
export const webPerformanceDashboardUrl = webPerformanceDashboard.url;
export const searchFreshnessDashboardUrl = searchFreshnessDashboard.url;
export const agentSessionsDashboardUrl = agentSessionsDashboard.url;
export const teammateSkillsDashboardUrl = teammateSkillsDashboard.url;
export const connectorServiceDashboardUrl = connectorServiceDashboard.url;
