/**
 * Services attached to the shared gateway ALB listener.
 * Add a member when a service migrates onto the gateway.
 */
export enum GatewayService {
  AGENT_COGNITION_PUBLIC_HOST = 'AGENT_COGNITION_PUBLIC_HOST',
  AGENT_MCP_PUBLIC_HOST = 'AGENT_MCP_PUBLIC_HOST',
  ARTIFACT_CONTENT_HOST = 'ARTIFACT_CONTENT_HOST',
  PREVIEW_GATEWAY = 'PREVIEW_GATEWAY',
  DOCUMENT_STORAGE_SERVICE = 'DOCUMENT_STORAGE_SERVICE',
  EVENT_STREAM_SERVICE = 'EVENT_STREAM_SERVICE',
  UNFURL_SERVICE = 'UNFURL_SERVICE',
  CONVERT_SERVICE = 'CONVERT_SERVICE',
  NOTIFICATION_SERVICE = 'NOTIFICATION_SERVICE',
  CONTACTS_SERVICE = 'CONTACTS_SERVICE',
  CALENDAR_SERVICE = 'CALENDAR_SERVICE',
  SEARCH_PROCESSING_SERVICE = 'SEARCH_PROCESSING_SERVICE',
  IMAGE_PROXY_SERVICE = 'IMAGE_PROXY_SERVICE',
  AGENT_HARNESS_SERVICE = 'AGENT_HARNESS_SERVICE',
  AGENT_HARNESS_EGRESS = 'AGENT_HARNESS_EGRESS',
  AGENT_SCHEDULE_SERVICE = 'AGENT_SCHEDULE_SERVICE',
  CONNECTION_GATEWAY = 'CONNECTION_GATEWAY',
  AUTHENTICATION_SERVICE = 'AUTHENTICATION_SERVICE',
  EMAIL_SERVICE = 'EMAIL_SERVICE',
  MCP_SERVER = 'MCP_SERVER',
  DOCUMENT_COGNITION_SERVICE = 'DOCUMENT_COGNITION_SERVICE',
  LEXICAL_SERVICE = 'LEXICAL_SERVICE',
  AGENT_GIT_SERVICE = 'AGENT_GIT_SERVICE',
}

/**
 * Listener-rule priority for every gateway tenant.
 */
type GatewayPriorityMap = { [K in GatewayService]: number };

/**
 * Source of truth for shared-gateway ALB listener-rule priorities.
 * Values on this listener must be unique. A missing key is a compile error.
 */
export const GATEWAY_PRIORITIES: GatewayPriorityMap = {
  // Public host routing must precede path rules: cognition itself has /mcp paths.
  [GatewayService.AGENT_COGNITION_PUBLIC_HOST]: 5,
  [GatewayService.AGENT_MCP_PUBLIC_HOST]: 6,
  // Every artifact content host goes to the document storage service whatever
  // its path, ahead of `/dss/*` and every other path rule.
  [GatewayService.ARTIFACT_CONTENT_HOST]: 7,
  [GatewayService.PREVIEW_GATEWAY]: 150,
  // Before DOCUMENT_STORAGE_SERVICE: it takes /dss/events/* and
  // /dss/webhook/events/stream out of /dss/*.
  [GatewayService.EVENT_STREAM_SERVICE]: 8,
  [GatewayService.DOCUMENT_STORAGE_SERVICE]: 10,
  [GatewayService.UNFURL_SERVICE]: 20,
  [GatewayService.NOTIFICATION_SERVICE]: 30,
  [GatewayService.CONTACTS_SERVICE]: 40,
  [GatewayService.SEARCH_PROCESSING_SERVICE]: 50,
  [GatewayService.IMAGE_PROXY_SERVICE]: 60,
  [GatewayService.AGENT_HARNESS_SERVICE]: 70,
  [GatewayService.AGENT_HARNESS_EGRESS]: 75,
  [GatewayService.AGENT_SCHEDULE_SERVICE]: 80,
  [GatewayService.CONNECTION_GATEWAY]: 90,
  [GatewayService.AUTHENTICATION_SERVICE]: 100,
  [GatewayService.EMAIL_SERVICE]: 110,
  [GatewayService.MCP_SERVER]: 130,
  [GatewayService.DOCUMENT_COGNITION_SERVICE]: 120,
  [GatewayService.CALENDAR_SERVICE]: 140,
  [GatewayService.LEXICAL_SERVICE]: 160,
  [GatewayService.AGENT_GIT_SERVICE]: 180,
  [GatewayService.CONVERT_SERVICE]: 3000,
};

const assigned = Object.values(GATEWAY_PRIORITIES);
if (new Set(assigned).size !== assigned.length) {
  throw new Error('GATEWAY_PRIORITIES values must be unique');
}
