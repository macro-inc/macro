import '../../../src/index.css';
import {
  type CrmContext,
  CrmProvider,
} from '@app/features/crm/context/crm-context';
import type { SharedMailbox } from '@app/features/crm/core/mailbox-removal';
import { createEmailPolicySource } from '@app/features/crm/queries/email-policy';
import { createEmailPrivacySource } from '@app/features/crm/queries/email-privacy';
import type { RuleRewriteDependencies } from '@app/features/crm/queries/email-rule-rewrite';
import {
  CrmEmailPrivacyDialog,
  CrmEmailPrivacySettings,
} from '@app/features/crm/views/email-privacy';
import { SharedMailboxesSection } from '@app/features/crm/views/shared/mailbox-removal';
import { SettingsSections } from '@app/features/settings/primitives';
import { macroLightTheme } from '@app/features/theme/themes/macro-light';
import { themeCssVars } from '@app/features/theme/utils/themeCssVars';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { toast } from '@core/component/Toast/Toast';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessContextProvider } from '@core/context/quickAccess/context';
import type { QuickAccessContextValue } from '@core/context/quickAccess/types';
import { UserContextProvider } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import type { crmEmailPolicyClient } from '@service-storage/crm-email-policy';
import type {
  CrmEmailPrivacyResponse,
  crmEmailPrivacyClient,
} from '@service-storage/crm-email-privacy';
import type { EmailPolicyView } from '@service-storage/generated/schemas';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Button, ImperativeDialogHost } from '@ui';
import { ok } from 'neverthrow';
import { type Accessor, createSignal, Show, Suspense } from 'solid-js';
import { render } from 'solid-js/web';

const params = new URLSearchParams(location.search);

for (const [key, value] of Object.entries(themeCssVars(macroLightTheme))) {
  document.documentElement.style.setProperty(key, value);
}

const USER_ID = 'macro|member@example.com';
const TEAM_ID = '00000000-0000-4000-8000-000000000010';
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: USER_ID,
  authenticated: true,
});

const noQuickAccess: QuickAccessContextValue = {
  useList: () => ({
    error: () => undefined,
    items: () => [],
    totalCount: () => 0,
    hasMore: () => false,
    isLoading: () => false,
    isLoadingMore: () => false,
    loadMore: async () => {},
  }),
  usesRecordSelection: () => false,
  usesSearchProjection: () => false,
  isLoading: () => false,
  refresh: () => {},
  getById: () => undefined,
  interactionForUser: () => undefined,
};

// A member who can't author rules, whose secondary mailbox shares by rules.
const viewOnly = params.get('viewOnly') === '1';
const changeOpensShare = params.get('changeOpensShare') === '1';
// The settings open in the Email contribution settings dialog, as a record's
// Email sharing section opens them.
const inDialog = params.get('inDialog') === '1';
const initialSecondaryShared =
  viewOnly || params.get('preSharedSecondary') === '1';
// The secondary mailbox and the shared candidate were shared by rules and
// then stopped, which keeps the rules.
const keptOff = params.get('keptOff') === '1';
const secondaryMode = viewOnly || keptOff ? 'selected' : 'all';
const sharedCandidateMode = viewOnly || keptOff ? 'selected' : 'all';
// Removal counts wait for the Release count button.
const holdCount = params.get('holdCount') === '1';
// A stop is saved at once but answers only after the Release stop button.
const holdStop = params.get('holdStop') === '1';
const serverMultiInbox = params.get('serverGate') !== '0';

let privacyState: CrmEmailPrivacyResponse = {
  enabled: false,
  mailbox_email: 'member@example.com',
  mailbox_link_id: 'link-primary',
  multi_inbox_available: serverMultiInbox,
  mailboxes: [
    {
      link_id: 'link-primary',
      email_address: 'member@example.com',
      is_primary: true,
      enabled: false,
      mode: 'all',
      can_enable: true,
    },
    {
      link_id: 'link-secondary',
      email_address: 'alt@example.org',
      is_primary: false,
      enabled: initialSecondaryShared,
      mode: secondaryMode,
      can_enable: true,
    },
  ],
  shared_inboxes: [
    {
      link_id: 'link-shared-candidate',
      email_address: 'support@example.com',
      enabled: viewOnly,
      mode: sharedCandidateMode,
      is_connected: true,
      can_manage: true,
      can_stop: true,
    },
    {
      link_id: 'link-shared-enrolled',
      email_address: 'ops@example.net',
      enabled: true,
      mode: 'all',
      is_connected: false,
      can_manage: false,
      can_stop: true,
    },
  ],
  team_domains: ['internal.example'],
  personal_domains: [],
  team_domain_warnings: {},
  personal_domain_warnings: {},
  archived_team_domains: {},
  can_remove_team_domains: true,
};

const policiesByLink = new Map<string, EmailPolicyView>([
  [
    'link-primary',
    {
      authoring_available: !viewOnly,
      enabled: false,
      mode: 'all',
      owner_kind: 'member',
      link_id: 'link-primary',
      mailbox_email: 'member@example.com',
      effect: 'Primary mailbox policy',
      token: { kind: 'legacy', fingerprint: 'tok-primary' },
    },
  ],
  [
    'link-secondary',
    {
      authoring_available: !viewOnly,
      enabled: initialSecondaryShared,
      mode: secondaryMode,
      owner_kind: 'member',
      link_id: 'link-secondary',
      mailbox_email: 'alt@example.org',
      effect: 'Secondary mailbox policy',
      token: { kind: 'legacy', fingerprint: 'tok-secondary' },
    },
  ],
  [
    'link-shared-candidate',
    {
      authoring_available: true,
      enabled: true,
      mode: 'selected',
      owner_kind: 'shared',
      link_id: 'link-shared-candidate',
      mailbox_email: 'support@example.com',
      revision: 1,
      rules: {
        schema_version: 1,
        include: [{ kind: 'thread', thread_id: 'thread-support-123456' }],
      },
      effect: 'Shared inbox policy',
      token: {
        kind: 'policy',
        authority_fingerprint: 'auth',
        consent_incarnation: '00000000-0000-4000-8000-000000000077',
        policy_version: 1,
      },
    },
  ],
  [
    'link-shared-enrolled',
    {
      authoring_available: false,
      enabled: true,
      mode: 'all',
      owner_kind: 'shared',
      link_id: 'link-shared-enrolled',
      mailbox_email: 'ops@example.net',
      effect: 'Enrolled shared inbox policy',
    },
  ],
]);

function CrmMultiInboxFixture() {
  const [actionsLog, setActionsLog] = createSignal<string[]>([]);
  const [contributionOpen, setContributionOpen] = createSignal(false);
  let blockedDomainField: HTMLInputElement | undefined;
  let releaseCount: (() => void) | undefined;
  let releaseStop: (() => void) | undefined;
  const refreshLists = async () => {
    await queryClient.refetchQueries();
    setActionsLog((prev) => [...prev, 'refreshed']);
  };
  const [adminMailboxes] = createSignal<SharedMailbox[]>([
    {
      linkId: 'link-primary',
      email: 'member@example.com',
      userId: USER_ID,
      sharing: true,
      isSharedInbox: false,
    },
    {
      linkId: 'link-shared-enrolled',
      email: 'ops@example.net',
      userId: 'macro|ops@example.net',
      sharing: true,
      isSharedInbox: true,
    },
  ]);

  const privacyClient: typeof crmEmailPrivacyClient = {
    get: async () => ok(structuredClone(privacyState)),
    getConsent: async () =>
      ok({
        enabled: privacyState.enabled,
        mailbox_email: privacyState.mailbox_email,
        mailbox_link_id: privacyState.mailbox_link_id,
        shared_link_ids: [],
      }),
    excludedThreads: async () => ok({ threads: [], next_cursor: null }),
    update: async (change) => {
      if (change.action === 'set_consent') {
        const target = change.link_id ?? 'link-primary';
        setActionsLog((prev) => [
          ...prev,
          `set_consent:${target}:${String(change.enabled)}`,
        ]);
        privacyState = {
          ...privacyState,
          enabled:
            target === 'link-primary' ? change.enabled : privacyState.enabled,
          mailboxes: (privacyState.mailboxes ?? []).map((m) =>
            m.link_id === target ? { ...m, enabled: change.enabled } : m
          ),
          shared_inboxes: (privacyState.shared_inboxes ?? []).map((s) =>
            s.link_id === target ? { ...s, enabled: change.enabled } : s
          ),
        };
        const existing = policiesByLink.get(target);
        if (existing) {
          policiesByLink.set(target, { ...existing, enabled: change.enabled });
        }
        if (holdStop && !change.enabled) {
          await new Promise<void>((resolve) => {
            releaseStop = resolve;
          });
        }
      }
      return ok(structuredClone(privacyState));
    },
  };

  // Macro always asks for the renewal thread; search answers with the one in
  // whichever mailbox it was asked to search.
  const ruleRewrite: RuleRewriteDependencies = {
    cognition: {
      structuredCompletion: async () =>
        ok({
          outcome: {
            status: 'completed',
            result: {
              remove_all: false,
              remove: [],
              add: [{ kind: 'thread', value: 'subject:"Renewal terms"' }],
              unresolved: '',
            },
          },
          toolActivity: [],
        }),
    },
    search: {
      search: async ({ request }) => {
        const linkIds = request.filters?.email_filters?.link_ids ?? [];
        setActionsLog((prev) => [...prev, `search:${linkIds.join(',')}`]);
        return ok({
          results: linkIds.map((linkId) => ({
            type: 'email' as const,
            id: `thread-${linkId}`,
            thread_id: `thread-${linkId}`,
            link_id: linkId,
            subject: 'Renewal terms',
            owner_id: USER_ID,
            user_id: USER_ID,
            participants: [],
            email_message_search_results: [],
            created_at: '2026-01-01T00:00:00Z',
            updated_at: '2026-01-01T00:00:00Z',
            inbox_visible: true,
            is_draft: false,
            is_important: false,
            is_read: true,
          })),
        });
      },
    },
    storage: {
      searchContacts: async () => ok({ contacts: [] }),
      getContactByEmail: async () => ok({}),
      getCompanyByDomain: async () => ok({}),
    },
    findCompanies: async () => ok([]),
  };

  const policyClient: typeof crmEmailPolicyClient = {
    get: async (_signal, linkId) => {
      const key = linkId ?? 'link-primary';
      const view =
        policiesByLink.get(key) ?? policiesByLink.get('link-primary')!;
      return ok(structuredClone(view));
    },
    validate: async (json, _signal, linkId) => {
      setActionsLog((prev) => [...prev, `validate:${linkId ?? 'primary'}`]);
      const parsed = JSON.parse(json);
      return ok({
        rules: parsed,
        effect: 'Validated',
        broad_rule_indices: [],
        inactive_rule_indices: [],
      });
    },
    replace: async (command) => {
      const key = command.link_id ?? 'link-primary';
      setActionsLog((prev) => [
        ...prev,
        `replace:${key}:${command.change.action}`,
      ]);
      const current = policiesByLink.get(key)!;
      const enabled = command.change.action !== 'withdraw';
      const mode =
        command.change.action === 'replace_rules' ? 'selected' : 'all';
      policiesByLink.set(key, {
        ...current,
        enabled,
        mode,
        rules:
          command.change.action === 'replace_rules'
            ? command.change.rules
            : current.rules,
      });
      return ok({
        audit_event_id: 'evt-1',
        effect: 'Updated',
        enabled,
        mode,
        replayed: false,
        token: { kind: 'legacy', fingerprint: `tok-${key}-next` },
      });
    },
    correspondents: async (_signal, linkId) => {
      setActionsLog((prev) => [
        ...prev,
        `correspondents:${linkId ?? 'primary'}`,
      ]);
      return ok({
        domains: [],
        link_id: linkId ?? 'link-primary',
        since: '2026-01-01T00:00:00Z',
        total_domains: 0,
        internal_domains: [],
      });
    },
    preview: async (_signal, linkId) => {
      setActionsLog((prev) => [...prev, `preview:${linkId ?? 'primary'}`]);
      return ok(null);
    },
    startPreview: async (request) => {
      setActionsLog((prev) => [
        ...prev,
        `startPreview:${request.link_id ?? 'primary'}`,
      ]);
      return ok({
        preview_id: 'prev-1',
        context_id: 'ctx-1',
        status: 'complete',
        created_at: '2026-01-01T00:00:00Z',
        expires_at: '2026-01-01T00:05:00Z',
        scanned_threads: 42,
        counts: {
          current: 4,
          proposed: 6,
          added: 2,
          removed: 0,
          retained: 4,
          denied: 1,
        },
      });
    },
    cancelPreview: async () => ok(undefined),
    history: async (_before, _signal, linkId) => {
      const key = linkId ?? 'link-primary';
      setActionsLog((prev) => [...prev, `history:${key}`]);
      return ok({
        events: [
          {
            created_at: '2026-01-02T12:00:00Z',
            link_id: key,
            actor_user_id: USER_ID,
            policy_version: 1,
            entry: {
              action: 'rules_activated',
              actor_kind: 'member',
              event_id: `evt-${key}`,
              next_revision: 1,
              details: {},
            },
          },
        ],
        next_cursor: null,
      });
    },
    revision: async (revision, _signal, linkId) =>
      ok({
        revision,
        created_at: '2026-01-02T12:00:00Z',
        link_id: linkId ?? 'link-primary',
        rules: { schema_version: 1, include: [] },
      }),
  };

  const context = {
    feedback: toast,
    connectMailbox: () => setActionsLog((prev) => [...prev, 'connect_mailbox']),
    // Settings focuses its blocked-domain field as it opens.
    openBlockedDomains: () => {
      setActionsLog((prev) => [...prev, 'open_blocked_domains']);
      blockedDomainField?.focus();
    },
    createNavigation: () => ({
      leaveDeleted: async () => {},
      splitId: undefined,
      openWithSplit: () => {},
      openEntity: () => {},
    }),
    EmailThreadMention: (props: { subject: string }) => (
      <span>{props.subject}</span>
    ),
    createEmailPrivacy: () =>
      createEmailPrivacySource(
        {
          client: queryClient,
          feedback: toast,
          privacy: privacyClient,
        },
        () => TEAM_ID,
        () => USER_ID,
        () => 'link-primary',
        () => ['link-primary', 'link-secondary', 'link-shared-candidate']
      ),
    createEmailPolicy: (linkId?: Accessor<string | undefined>) =>
      createEmailPolicySource(
        {
          client: queryClient,
          feedback: toast,
          policy: policyClient,
          rewrite: ruleRewrite,
        },
        () => TEAM_ID,
        () => USER_ID,
        linkId
      ),
    createMailboxRemoval: () => ({
      createSharedMailboxes: () => ({
        data: adminMailboxes(),
        isPending: false,
        isSuccess: true,
        isLoading: false,
        isError: false,
        refetch: async () => {},
      }),
      createTrash: () => ({
        data: [],
        isPending: false,
        isSuccess: true,
        isLoading: false,
        isError: false,
        refetch: async () => {},
      }),
      createTrashRemoval: () => ({
        data: null,
        isPending: false,
        isSuccess: true,
        isLoading: false,
        isError: false,
        refetch: async () => {},
      }),
      preview: async (linkId: string) => {
        if (holdCount) {
          await new Promise<void>((resolve) => {
            releaseCount = resolve;
          });
          setActionsLog((prev) => [...prev, `counted:${linkId}`]);
        }
        const isShared = linkId.startsWith('link-shared');
        const email =
          linkId === 'link-shared-enrolled'
            ? 'ops@example.net'
            : linkId === 'link-shared-candidate'
              ? 'support@example.com'
              : linkId === 'link-secondary'
                ? 'alt@example.org'
                : 'member@example.com';
        return {
          ok: true as const,
          value: {
            mailbox: {
              linkId,
              email,
              userId: isShared ? `macro|${email}` : USER_ID,
              sharing: false,
              isSharedInbox: isShared,
            },
            companies: isShared ? 2 : 0,
            contacts: isShared ? 3 : 0,
            archivedCompanies: 0,
            revision: 'rev-1',
          },
        };
      },
      remove: async () => ({
        ok: true as const,
        value: {
          removalId: 'rem-1',
          companies: ['c1', 'c2'],
          contacts: ['p1', 'p2', 'p3'],
          stoppedSharing: false,
          purgeAfter: '2027-01-01T00:00:00Z',
        },
      }),
      restore: async () => ({
        ok: true as const,
        value: {
          counted: true as const,
          restoredCompanies: 0,
          restoredContacts: 0,
          skippedCompanies: 0,
          skippedContacts: 0,
          remaining: 0,
        },
      }),
    }),
  } as unknown as CrmContext;

  const adminQuery = context
    .createMailboxRemoval()
    .createSharedMailboxes(() => true);

  return (
    <CrmProvider value={context}>
      <main
        data-settings-panel
        tabIndex={-1}
        class="h-screen overflow-y-auto bg-panel p-4 sm:p-6 text-ink"
      >
        <div class="mx-auto max-w-2xl">
          <SettingsSections>
            <Show
              when={inDialog}
              fallback={
                <CrmEmailPrivacySettings changeOpensShare={changeOpensShare} />
              }
            >
              <Button onClick={() => setContributionOpen(true)}>
                Email contribution settings
              </Button>
              <CrmEmailPrivacyDialog
                open={contributionOpen()}
                onOpenChange={setContributionOpen}
              />
            </Show>
            <SharedMailboxesSection
              query={adminQuery}
              userId={USER_ID}
              nameOf={(id) => (id === USER_ID ? 'Alex Example' : '')}
              busy={false}
              checking={null}
              onRemove={(linkId) =>
                setActionsLog((prev) => [...prev, `remove:${linkId}`])
              }
            />
          </SettingsSections>
          <div class="sr-only">
            <button type="button" onClick={() => releaseCount?.()}>
              Release count
            </button>
            <button type="button" onClick={() => releaseStop?.()}>
              Release stop
            </button>
            <button
              type="button"
              onClick={() => fireAndForget(refreshLists(), 'crm')}
            >
              Refresh lists
            </button>
          </div>
          <input
            ref={(element) => {
              blockedDomainField = element;
            }}
            aria-label="Settings blocked domain field"
            class="mt-6 block border border-edge px-2"
          />
          <output
            data-testid="actions-log"
            class="mt-6 block font-mono text-xs text-ink-muted"
          >
            {actionsLog().join(' | ')}
          </output>
        </div>
      </main>
      <ToastRegion />
      <ImperativeDialogHost />
    </CrmProvider>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(
  () => (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <QueryClientProvider client={queryClient}>
          <UserContextProvider>
            <Suspense fallback={<p>Loading…</p>}>
              <EmailLinksContextProvider>
                <QuickAccessContextProvider value={noQuickAccess}>
                  <CrmMultiInboxFixture />
                </QuickAccessContextProvider>
              </EmailLinksContextProvider>
            </Suspense>
          </UserContextProvider>
        </QueryClientProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  ),
  root
);
