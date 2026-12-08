export type RpcService =
  | 'authentication-service'
  | 'email-service'
  | 'calendar-service'
  | 'document-storage-service'
  | 'agent-harness-service';

export const dopplerProjects: Record<RpcService, string> = {
  'authentication-service': 'authentication-service',
  'email-service': 'email-service',
  'calendar-service': 'calendar-service',
  'document-storage-service': 'cloud-storage-service',
  'agent-harness-service': 'agent-harness-service',
};
