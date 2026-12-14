export type RpcService =
  | 'authentication-service'
  | 'email-service'
  | 'calendar-service'
  | 'document-storage-service'
  | 'agent-harness-service'
  | 'search-processing-service'
  | 'slack-import-worker'
  | 'code-execution-service'
  | 'event-stream-service';

export const dopplerProjects: Record<RpcService, string> = {
  'authentication-service': 'authentication-service',
  'email-service': 'email-service',
  'calendar-service': 'calendar-service',
  'document-storage-service': 'cloud-storage-service',
  'agent-harness-service': 'agent-harness-service',
  'search-processing-service': 'search-processing-service',
  'slack-import-worker': 'slack-import-worker',
  'code-execution-service': 'code-execution-service',
  'event-stream-service': 'event-stream-service',
};
