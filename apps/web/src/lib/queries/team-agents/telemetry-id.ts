import { contentHash } from '@core/util/hash';

/**
 * An agent's user id carries an email, so spans record its SHA-256 (hex)
 * instead: the same opaque id the backend records as `agent_user_id`
 * (`agent_credentials::telemetry_id`), so one search finds both sides.
 */
export function agentTelemetryId(userId: string): Promise<string> {
  return contentHash(new TextEncoder().encode(userId));
}
