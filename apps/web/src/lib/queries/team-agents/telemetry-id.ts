import { contentHash } from '@core/util/hash';
import type { Span } from '@macro-inc/observability';
import { ResultAsync } from 'neverthrow';

/**
 * Record the agent on `span` as `agent.user_id`. Its user id carries an
 * email, so the span gets its SHA-256 (hex) instead: the same opaque id the
 * backend records as `agent_user_id` (`agent_credentials::telemetry_id`), so
 * one search finds both sides. Never rejects: a digest that fails leaves the
 * span without the id and the caller's work unaffected.
 */
export async function recordAgentTelemetryId(
  span: Span,
  userId: string
): Promise<void> {
  const digest = await ResultAsync.fromPromise(
    contentHash(new TextEncoder().encode(userId)),
    () => 'digest_failed'
  );
  if (digest.isOk()) span.setAttr('agent.user_id', digest.value);
}
