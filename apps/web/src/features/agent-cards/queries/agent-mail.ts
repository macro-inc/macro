import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import type { ObjectLike, ResultError } from '@core/util/result';
import type { BaseFetchErrorCode } from '@core/util/safeFetch';
import { useQuery } from '@tanstack/solid-query';
import type { Result } from 'neverthrow';
import type { Accessor } from 'solid-js';
import {
  type AgentMailSnapshot,
  parseAgentMailSnapshot,
} from '../core/agent-mail';

/**
 * GETs a path of the agent mailbox API as the viewer. Production passes
 * `fetchWithToken` against the service that serves it; a fixture passes a
 * fake.
 */
export type AgentMailFetch = (
  path: string
) => Promise<Result<ObjectLike, ResultError<BaseFetchErrorCode>[]>>;

/**
 * A snapshot as the viewer may see it: its content, or nothing to show
 * because it is gone, malformed, or the viewer is not a member of the
 * conversation it was posted to.
 */
export type AgentMailSnapshotRead =
  | { kind: 'loaded'; snapshot: AgentMailSnapshot }
  | { kind: 'unavailable' };

/** Reads agent mail snapshots; see {@link createAgentMailSnapshotSource}. */
export type AgentMailSnapshotSource = {
  read: (snapshotId: string) => Promise<AgentMailSnapshotRead>;
};

/** The failure a read throws, for the card's retry state. */
export class AgentMailSnapshotError extends Error {
  constructor(readonly codes: BaseFetchErrorCode[]) {
    super(`Agent mail snapshot failed: ${codes.join(', ')}`);
  }
}

const UNAVAILABLE: ReadonlySet<BaseFetchErrorCode> = new Set([
  'NOT_FOUND',
  'FORBIDDEN',
  'GONE',
]);

/**
 * Reads the email service's `GET /email/agent-mailbox/snapshots/{snapshotId}`. Not found and
 * forbidden are an answer (`unavailable`); every other failure throws, so
 * the query can retry it.
 */
export function createAgentMailSnapshotSource(
  fetchPath: AgentMailFetch
): AgentMailSnapshotSource {
  return {
    async read(snapshotId) {
      const result = await fetchPath(
        `/email/agent-mailbox/snapshots/${encodeURIComponent(snapshotId)}`
      );
      if (result.isErr()) {
        const codes = result.error.map((error) => error.code);
        if (codes.some((code) => UNAVAILABLE.has(code))) {
          return { kind: 'unavailable' };
        }
        throw new AgentMailSnapshotError(codes);
      }
      const snapshot = parseAgentMailSnapshot(result.value);
      return snapshot ? { kind: 'loaded', snapshot } : { kind: 'unavailable' };
    },
  };
}

/**
 * The app's snapshot reads, as the signed-in viewer. The email service
 * serves the agent mailbox.
 */
export const AGENT_MAIL_SNAPSHOTS = createAgentMailSnapshotSource((path) =>
  fetchWithToken<ObjectLike>(`${SERVER_HOSTS['email-service']}${path}`)
);

export const agentMailKeys = {
  snapshot: (snapshotId: string) =>
    ['agent-cards', 'agent-mail-snapshot', snapshotId] as const,
};

/**
 * One snapshot. It never changes once posted, so it is read once per
 * session; a failed read waits for the card's retry.
 */
function agentMailSnapshotQueryOptions(
  source: AgentMailSnapshotSource,
  snapshotId: string
) {
  return {
    queryKey: agentMailKeys.snapshot(snapshotId),
    queryFn: () => source.read(snapshotId),
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  };
}

export function useAgentMailSnapshotQuery(
  source: AgentMailSnapshotSource,
  snapshotId: Accessor<string>
) {
  return useQuery(() => agentMailSnapshotQueryOptions(source, snapshotId()));
}
