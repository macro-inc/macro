import { Telemetry } from '@macro-inc/observability';
import type { ListLinksResponse } from '@service-email/generated/schemas';
import type { EmailRecipientScoreRow } from '@service-storage/email-recipient-scores';
import { useQuery } from '@tanstack/solid-query';
import { type Accessor, createMemo } from 'solid-js';
import { unwrap } from 'solid-js/store';
import type { QueryAccount } from '../auth/account-scope';
import { emailLinksQueryOptions } from '../email/link';
import {
  connectedInboxScopeKey,
  emailRecipientScoresQueryOptions,
} from '../email/recipient-scores';
import { queryReadyGate } from '../gate';
import { buildContactContextFacts, type ContextChannel } from './context-facts';

// Selectors capture resolved ownership. Retained data from an old observer/key
// can never be relabeled with the current account during Solid reconciliation.
function linksOptions(account: QueryAccount | undefined, enabled: boolean) {
  return {
    ...emailLinksQueryOptions(account, enabled),
    select: (rows: ListLinksResponse) => ({ account, rows }),
  };
}
function scoresOptions(
  account: QueryAccount | undefined,
  inboxScopeKey: string | undefined
) {
  return {
    ...emailRecipientScoresQueryOptions(
      account,
      inboxScopeKey !== undefined,
      inboxScopeKey
    ),
    select: (rows: EmailRecipientScoreRow[]) => ({
      account,
      inboxScopeKey,
      rows,
    }),
  };
}
function sameAccount(a: QueryAccount | undefined, b: QueryAccount): boolean {
  return a?.userId === b.userId && a.session === b.session;
}

/** Contact facts from the viewer's channel directory and inboxes; no
 * contact-directory read. `channels` is undefined until the directory is
 * complete, and the inbox read is status-gated so background publishing
 * cannot suspend the app shell. */
export function createContactContextSource(options: {
  account: Accessor<QueryAccount | undefined>;
  channels: Accessor<readonly ContextChannel[] | undefined>;
  enabled: Accessor<boolean>;
}) {
  const links = useQuery(() =>
    linksOptions(options.account(), options.enabled())
  );
  // Sent-mail scores enrich `PersonFacts` asynchronously once ready; never
  // block base channel/inbox context publication while they load, never fetch
  // when the viewer has no usable connected inboxes, scope cached scores to
  // the active inbox set so removed/replaced inboxes never leak stale scores,
  // and degrade cleanly if an older backend omits the field.
  const inboxScopeKey = createMemo(() => {
    const account = options.account();
    if (
      !options.enabled() ||
      !account ||
      !queryReadyGate(links) ||
      !sameAccount(links.data.account, account)
    )
      return undefined;
    return connectedInboxScopeKey(unwrap(links.data).rows.links);
  });
  const scores = useQuery(() =>
    scoresOptions(options.account(), inboxScopeKey())
  );
  return createMemo(() => {
    const account = options.account();
    const channels = options.channels();
    if (!options.enabled() || !account || !channels || !queryReadyGate(links))
      return;
    const l = links.data;
    if (!sameAccount(l.account, account)) return;
    const scopeKey = inboxScopeKey();
    const emailScores =
      scopeKey !== undefined &&
      queryReadyGate(scores) &&
      sameAccount(scores.data.account, account) &&
      scores.data.inboxScopeKey === scopeKey
        ? unwrap(scores.data).rows
        : undefined;
    const span = Telemetry.span('contacts.context.derive');
    span.setAttr('contacts.channel_count', channels.length);
    span.setAttr('contacts.email_score_count', emailScores?.length ?? 0);
    try {
      const facts = buildContactContextFacts({
        viewer: account.userId,
        channels,
        links: l.rows.links,
        emailScores,
      });
      span.setAttr('contacts.context_count', facts.size);
      return facts;
    } finally {
      span.end();
    }
  });
}
