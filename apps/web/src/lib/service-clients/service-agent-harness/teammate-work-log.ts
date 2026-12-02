import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';

/**
 * A teammate's work log, as the harness serves it to people on its team
 * (`GET /teammates/{agent}/work-log`, crates/teammate_work_log). Mirrors
 * `WorkLogEntry` until the harness client is regenerated with those routes.
 * `kind` stays a string on the wire: a newer harness can send a kind this
 * build doesn't know, and the reader decides what to do with it.
 */
export type TeammateWorkLogEntry = {
  id: string;
  wakeId?: string | null;
  taskId?: string | null;
  kind: string;
  summary: string;
  detail?: unknown;
  links: { entityType: string; entityId: string }[];
  occurredAt: string;
};

export type TeammateWorkLogPage = {
  entries: TeammateWorkLogEntry[];
  nextCursor?: { occurredAt: string; id: string } | null;
};

export type TeammateWorkLogCursor = { occurredAt: string; id: string };

const base = (agentUserId: string) =>
  `${SERVER_HOSTS['agent-harness']}/teammates/${encodeURIComponent(agentUserId)}/work-log`;

export const teammateWorkLogClient = {
  /** One page, newest first; `before` continues after a page's last row. */
  page: (agentUserId: string, before?: TeammateWorkLogCursor) => {
    const query = new URLSearchParams({ limit: '50' });
    if (before) {
      query.set('beforeAt', before.occurredAt);
      query.set('beforeId', before.id);
    }
    return fetchWithToken<TeammateWorkLogPage>(`${base(agentUserId)}?${query}`);
  },
  /** Ask the teammate to undo one of its self changes (idempotent, 202). */
  requestRevert: (agentUserId: string, selfChangeId: string) =>
    fetchWithToken(
      `${base(agentUserId)}/${encodeURIComponent(selfChangeId)}/revert`,
      { method: 'POST' }
    ),
};
