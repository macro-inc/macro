import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { ThrownResultError, throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import {
  assertQueryAccount,
  captureQueryAccount,
  type QueryAccount,
} from '@queries/auth/account-scope';
import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import { soupKeys } from '@queries/soup/keys';
import type {
  CrmEmailConsentResponse,
  CrmEmailPrivacyResponse,
  crmEmailPrivacyClient,
} from '@service-storage/crm-email-privacy';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import { type Accessor, createEffect } from 'solid-js';
import type {
  EmailConsent,
  EmailPrivacy,
  EmailPrivacyChange,
  ExcludedThreads,
} from '../core/email-privacy';
import type { CrmQueryDependencies } from './dependencies';
import { crmKeys } from './keys';
import {
  inputReadsContributionEmail,
  inputReadsCrmEmail,
} from './list-refresh';

function consentFromResponse(
  data: Pick<
    CrmEmailConsentResponse,
    'enabled' | 'mailbox_email' | 'mailbox_link_id'
  > & { shared_link_ids?: string[] }
): EmailConsent {
  return {
    enabled: data.enabled,
    mailboxEmail: data.mailbox_email ?? null,
    mailboxLinkId: data.mailbox_link_id ?? null,
    sharedLinkIds: data.shared_link_ids ?? [],
  };
}

function sharedLinkIdsFromSettings(data: CrmEmailPrivacyResponse): string[] {
  const own = (data.mailboxes ?? [])
    .filter((m) => m.enabled)
    .map((m) => m.link_id);
  const shared = (data.shared_inboxes ?? [])
    .filter((s) => s.enabled && s.is_connected)
    .map((s) => s.link_id);
  const ids = [...new Set([...own, ...shared])];
  if (ids.length === 0 && data.enabled && data.mailbox_link_id) {
    return [data.mailbox_link_id];
  }
  return ids;
}

function fromResponse(data: CrmEmailPrivacyResponse): EmailPrivacy {
  return {
    enabled: data.enabled,
    mailboxEmail: data.mailbox_email ?? null,
    mailboxLinkId: data.mailbox_link_id ?? null,
    mailboxes: (data.mailboxes ?? []).map((m) => ({
      linkId: m.link_id,
      emailAddress: m.email_address,
      isPrimary: m.is_primary,
      enabled: m.enabled,
      mode: m.mode,
      canEnable: m.can_enable,
    })),
    sharedInboxes: (data.shared_inboxes ?? []).map((s) => ({
      linkId: s.link_id,
      emailAddress: s.email_address,
      enabled: s.enabled,
      mode: s.mode,
      isConnected: s.is_connected,
      canManage: s.can_manage,
      canStop: s.can_stop,
    })),
    multiInboxAvailable: data.multi_inbox_available ?? false,
    teamDomains: data.team_domains,
    personalDomains: data.personal_domains,
    teamDomainWarnings: data.team_domain_warnings ?? {},
    personalDomainWarnings: data.personal_domain_warnings ?? {},
    archivedTeamDomains: data.archived_team_domains ?? {},
    canRemoveTeamDomains: data.can_remove_team_domains,
  };
}

/** The server refuses a team domain while its company is archived (409). */
function isArchivedCompanyRemoval(error: Error, change: EmailPrivacyChange) {
  return (
    change.action === 'remove_domain' &&
    change.scope === 'team' &&
    error instanceof ThrownResultError &&
    error.errors.some((e) => e.code === 'CONFLICT')
  );
}

type EmailPrivacyDependencies = Pick<
  CrmQueryDependencies,
  'client' | 'feedback'
> & {
  privacy: typeof crmEmailPrivacyClient;
};

function emailPrivacyOptions(
  deps: EmailPrivacyDependencies,
  teamId: string | undefined,
  userId: string | undefined
) {
  return {
    queryKey: crmKeys.emailPrivacy(teamId, userId).queryKey,
    enabled: !!teamId && !!userId,
    queryFn: async () =>
      fromResponse(await throwOnErr(() => deps.privacy.get())),
  };
}

function excludedThreadsOptions(
  deps: EmailPrivacyDependencies,
  teamId: string | undefined,
  account: QueryAccount | undefined,
  after: string | undefined,
  threadId?: string
) {
  return queryOptions({
    queryKey: crmKeys.excludedEmailThreads(
      teamId,
      account?.userId,
      account?.session,
      after,
      threadId
    ).queryKey,
    enabled: !!teamId && !!account,
    queryFn: async ({ signal }): Promise<ExcludedThreads> => {
      signal.throwIfAborted();
      assertQueryAccount(account);
      const data = await throwOnErr(() =>
        deps.privacy.excludedThreads(after, signal, threadId)
      );
      signal.throwIfAborted();
      assertQueryAccount(account);
      return {
        threads: data.threads.map((thread) => ({
          threadId: thread.thread_id,
          linkId: thread.link_id,
          subject: thread.subject ?? null,
        })),
        nextCursor: data.next_cursor ?? null,
      };
    },
  });
}

function emailConsentOptions(
  deps: EmailPrivacyDependencies,
  teamId: string | undefined,
  account: QueryAccount | undefined
) {
  return queryOptions({
    queryKey: crmKeys.emailConsent(teamId, account?.userId, account?.session)
      .queryKey,
    enabled: !!teamId && !!account,
    queryFn: async ({ signal }) => {
      signal.throwIfAborted();
      assertQueryAccount(account);
      const data = await throwOnErr(() => deps.privacy.getConsent(signal));
      signal.throwIfAborted();
      assertQueryAccount(account);
      return consentFromResponse(data);
    },
  });
}

export function createEmailPrivacyMutation(
  deps: EmailPrivacyDependencies,
  teamId: Accessor<string | undefined>,
  userId: Accessor<string | undefined>
) {
  const key = () => crmKeys.emailPrivacy(teamId(), userId()).queryKey;
  return useMutation(
    () => ({
      scope: { id: 'crm-email-privacy' },
      mutationFn: (change: EmailPrivacyChange) =>
        Telemetry.span('crm.email_privacy.change', async (span) => {
          const queryKey = key();
          const account = captureQueryAccount(userId());
          const consentKey = crmKeys.emailConsent(
            teamId(),
            userId(),
            account?.session
          ).queryKey;
          const threadChange = change.action === 'set_thread_exclusion';
          const excludedThreadsKey = [
            ...crmKeys.excludedEmailThreads._def,
            teamId(),
            userId(),
          ];
          span.setAttr('crm.privacy.action', change.action);
          if ('scope' in change) {
            span.setAttr('crm.privacy.scope', change.scope);
          }
          if ('thread_id' in change) {
            span.setAttr('entity.id', change.thread_id);
          }
          let raw: CrmEmailPrivacyResponse;
          let data: EmailPrivacy;
          try {
            raw = await throwOnErr(() => deps.privacy.update(change));
            data = fromResponse(raw);
          } catch (error) {
            span.error('CRM email privacy update failed');
            throw error;
          }
          // The response belongs to the identity that started this request.
          // Never replace another account's settings after an account switch.
          deps.client.setQueryData(queryKey, data);
          if (account) {
            // A consent read started before the write must not replace its
            // confirmed projection after the mutation has completed.
            await deps.client.cancelQueries({
              queryKey: consentKey,
              exact: true,
            });
            deps.client.setQueryData<EmailConsent>(consentKey, {
              enabled: data.enabled,
              mailboxEmail: data.mailboxEmail,
              mailboxLinkId: data.mailboxLinkId,
              sharedLinkIds: sharedLinkIdsFromSettings(raw),
            });
          }
          if (threadChange) {
            // Invalidation can reuse a pending initial read with no cached data.
            // Abort pre-write reads so every owner page refreshes after the write.
            await deps.client.cancelQueries({ queryKey: excludedThreadsKey });
          }
          await span.span('crm.email_privacy.refresh', async (refresh) => {
            let graphqlFailed = false;
            try {
              // Consent is server-derived; normalized lists also need a
              // server read after this mutation changes their eligibility.
              await refreshActiveGraphqlSoupQueries({
                where: threadChange
                  ? inputReadsContributionEmail
                  : inputReadsCrmEmail,
                throwOnError: true,
              });
            } catch {
              graphqlFailed = true;
            }
            // A failed reader must not prevent other caches from refreshing.
            // Thread changes refresh only contribution readers, which are all
            // GraphQL lists, and owner pages; the PUT response already
            // supplies current settings.
            const invalidations = await Promise.allSettled([
              threadChange
                ? undefined
                : deps.client.invalidateQueries(
                    { queryKey: soupKeys._def },
                    { throwOnError: true }
                  ),
              deps.client.invalidateQueries(
                {
                  queryKey: threadChange ? excludedThreadsKey : crmKeys._def,
                },
                { throwOnError: true }
              ),
            ]);
            if (
              graphqlFailed ||
              invalidations.some((result) => result.status === 'rejected')
            ) {
              refresh.error('CRM email privacy refresh failed');
              deps.feedback.failure(t('crm.privacyRefreshFailed'));
            }
          });
          return data;
        }),
      onError: (error: Error, change: EmailPrivacyChange) => {
        const archived = isArchivedCompanyRemoval(error, change);
        deps.feedback.failure(
          archived
            ? t('crm.privacyArchivedCompanyConflict')
            : error.message || t('crm.privacyUpdateFailed')
        );
        // The list was read before the company was archived: reread it so the
        // row points at the company instead of offering Remove again.
        if (archived) deps.client.invalidateQueries({ queryKey: key() });
      },
    }),
    () => deps.client
  );
}

/** Thread controls read only mailbox consent, without loading domain lists. */
export function createEmailConsentQuery(
  deps: EmailPrivacyDependencies,
  teamId: Accessor<string | undefined>,
  userId: Accessor<string | undefined>
) {
  return useQuery(
    () => emailConsentOptions(deps, teamId(), captureQueryAccount(userId())),
    () => deps.client
  );
}

export function createEmailPrivacySource(
  deps: EmailPrivacyDependencies,
  teamId: Accessor<string | undefined>,
  userId: Accessor<string | undefined>,
  /** The app's primary email link, which changes when a mailbox is linked. */
  primaryLinkId: Accessor<string | undefined>,
  /** All of the app's connected email links for the viewer, when available. */
  connectedLinkIds?: Accessor<readonly string[]>
) {
  const query = useQuery(
    () => emailPrivacyOptions(deps, teamId(), userId()),
    () => deps.client
  );

  // A mailbox linked in place (native OAuth, no page reload) leaves these
  // settings and the policy view cached without it. Reread both once per new
  // link the settings don't report yet. This never changes consent.
  let reread: string | undefined;
  createEffect(() => {
    const primary = primaryLinkId();
    const extra = connectedLinkIds?.() ?? [];
    const expected = primary
      ? extra.includes(primary)
        ? extra
        : [primary, ...extra]
      : extra;
    if (expected.length === 0 || !query.isSuccess) return;

    const reportedIds = new Set<string>();
    if (query.data.mailboxLinkId) reportedIds.add(query.data.mailboxLinkId);
    for (const mailbox of query.data.mailboxes) reportedIds.add(mailbox.linkId);
    for (const shared of query.data.sharedInboxes)
      reportedIds.add(shared.linkId);

    const missing = expected.filter((id) => !reportedIds.has(id)).sort();
    if (missing.length === 0) return;

    const signature = missing.join(',');
    if (reread === signature) return;

    reread = signature;
    fireAndForget(
      deps.client.invalidateQueries({ queryKey: crmKeys.emailPrivacy._def }),
      'crm'
    );
    fireAndForget(
      deps.client.invalidateQueries({ queryKey: crmKeys.emailPolicy._def }),
      'crm'
    );
  });

  const update = createEmailPrivacyMutation(deps, teamId, userId);
  const createExcludedThreads = (after: Accessor<string | undefined>) =>
    useQuery(
      () =>
        excludedThreadsOptions(
          deps,
          teamId(),
          captureQueryAccount(userId()),
          after()
        ),
      () => deps.client
    );
  return { query, update, createExcludedThreads };
}

/** The header reads one owner-scoped exclusion, sharing list invalidation. */
export function createThreadExclusionQuery(
  deps: EmailPrivacyDependencies,
  teamId: Accessor<string | undefined>,
  userId: Accessor<string | undefined>,
  threadId: Accessor<string | undefined>
) {
  return useQuery(
    () => ({
      ...excludedThreadsOptions(
        deps,
        teamId(),
        captureQueryAccount(userId()),
        undefined,
        threadId()
      ),
      enabled: !!teamId() && !!captureQueryAccount(userId()) && !!threadId(),
    }),
    () => deps.client
  );
}
