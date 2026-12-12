import { DopplerProject } from './doppler_project';

const SERVICE_NAMES = [
  'authentication-service',
  'convert-service',
  'notification-service',
  'contacts-service',
  'calendar-service',
  'cloud-storage-service',
  'search-processing-service',
  'search-freshness-probe',
  'unfurl-service',
  'static-file-service',
  'image-proxy-service',
  'connection-gateway',
  'agent-schedule-service',
  'mcp-server',
  'email-service',
  'document-cognition',
  'agent-harness-service',
  'preview-gateway',
  'slack-import-worker',
  'lexical-service',
  'whatsapp-session-service',
  'event-stream-service',
  'code-execution-service',
  // Created by hand from their branches before they merged; kept here so
  // that applying this stack (every deploy does) never deletes them.
  'connector-service',
  'gitai-service',
];

for (const service_name of SERVICE_NAMES) {
  new DopplerProject(service_name, {});
}
