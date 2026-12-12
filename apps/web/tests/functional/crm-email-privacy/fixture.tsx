import '../../../src/index.css';
import {
  CollectionPanes,
  ViewShell,
  ViewSidebar,
} from '@app/components/view-shell';
import { MobileListLayout } from '@app/components/view-shell/MobileListLayout';
import {
  type CrmContext,
  CrmProvider,
} from '@app/features/crm/context/crm-context';
import type {
  EmailPolicyAudit,
  EmailPolicySource,
  EmailPolicyView,
} from '@app/features/crm/context/email-policy';
import type {
  KeptValue,
  SettingsPlace,
} from '@app/features/crm/context/settings-place';
import type { EmailPrivacy } from '@app/features/crm/core/email-privacy';
import { CompanySharingSection } from '@app/features/crm/views/company-sharing-section';
import {
  CrmEmailOptInBanner,
  CrmEmailPrivacySettings,
} from '@app/features/crm/views/email-privacy';
import { CrmSettingsHeader } from '@app/features/crm/views/settings-header';
import {
  SettingsPage,
  SettingsSheetContext,
} from '@app/features/settings/primitives';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import type { CrmCompanyEntity } from '@entity';
import type { EmailCorrespondentDomain } from '@service-storage/generated/schemas/emailCorrespondentDomain';
import type { EmailCorrespondents } from '@service-storage/generated/schemas/emailCorrespondents';
import { DEFAULT_THEMES } from '@theme/constants';
import { applyTheme } from '@theme/utils/themeUtils';
import { err, ok } from 'neverthrow';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';

type ModePreset = 'all' | 'rules' | 'off' | 'savedOff';

const params = new URLSearchParams(window.location.search);
const initialMode = (params.get('mode') as ModePreset | null) ?? 'all';
const initialSheet = params.get('sheet') === '1';
const initialBanner = params.get('view') === 'banner';
const initialSettings = params.get('view') === 'settings';
const initialTouch = params.get('touch') === '1';
const statusBarHeight = Number(params.get('safeTop') ?? '0');
const statusBannerShown = params.get('statusBanner') === '1';
const initialDetails = params.get('details') === '1';
const initialSection = params.get('section') === '1';
const removalCounts = params.get('removal') === '1';
const initialAdmin = params.get('admin') !== '0';
const initialHistory = params.get('history') !== '0';
const stopBehavior = params.get('stop') ?? 'immediate';
const keepsPlace = params.get('place') === '1';
const correspondentsPreset = params.get('correspondents') ?? 'some';
const extraInternal = params.get('internal')?.split(',') ?? [];
let conflictOnce = params.get('conflict') === '1';
const authoringAvailable = params.get('author') !== '0';
const mailboxesPreset = params.get('mailboxes');
let rulesSaves = 0;

// Stands in for the settings route's split entry, which outlives its view.
const entryState = new Map<string, unknown>();
const place: SettingsPlace | undefined = keepsPlace
  ? {
      slot<T>(key: string): KeptValue<T> {
        return {
          restored: entryState.get(key) as T | undefined,
          keep: (value) => entryState.set(key, value),
        };
      },
    }
  : undefined;

/** Mailbox removal answers with its own result, not neverthrow's. */
const removalOk = <T,>(value: T) => ({ ok: true as const, value });

const SAMPLE_RULES = {
  schema_version: 1,
  include: [
    { kind: 'domain' as const, domain: 'acme.example' },
    { kind: 'address' as const, address: 'alex@partner.example' },
  ],
};

const SAMPLE_HISTORY: EmailPolicyAudit[] = [
  {
    created_at: '2026-12-08T18:00:00Z',
    link_id: 'link-1',
    policy_version: 2,
    entry: {
      action: 'all_mail_enabled',
      actor_kind: 'member',
      event_id: 'evt-1',
      next_revision: null,
      details: {},
    },
  },
];

const person = (email: string, name?: string) => ({
  email,
  name: name ?? null,
  last_interaction: '2026-12-01T12:00:00Z',
});

const company = (
  domain: string,
  group: EmailCorrespondentDomain['group'],
  people: ReturnType<typeof person>[]
): EmailCorrespondentDomain => ({
  domain,
  group,
  last_interaction: '2026-12-01T12:00:00Z',
  people,
  total_people: people.length,
});

const SOME_CORRESPONDENTS: EmailCorrespondentDomain[] = [
  company('acme.example', 'two_way', [
    person('bob@acme.example', 'Bob Lee'),
    person('priya@acme.example', 'Priya Shah'),
    person('sam@acme.example', 'Sam Ortiz'),
  ]),
  company('globex.example', 'two_way', [
    person('ana@globex.example', 'Ana Ruiz'),
  ]),
  company('initech.example', 'they_wrote', [
    person('pat@initech.example', 'Pat Moss'),
  ]),
  company('partner.example', 'you_wrote', [
    person('alex@partner.example', 'Alex Kim'),
  ]),
  company('news.example', 'automated', [person('digest@news.example')]),
];

function correspondentsFor(preset: string): EmailCorrespondents {
  const domains =
    preset === 'empty'
      ? []
      : preset === 'many'
        ? Array.from({ length: 45 }, (_, index) =>
            company(`firm${index + 1}.example`, 'two_way', [
              person(`lead@firm${index + 1}.example`, `Lead ${index + 1}`),
            ])
          )
        : SOME_CORRESPONDENTS;
  return {
    domains,
    link_id: 'link-1',
    since: '2026-09-01T00:00:00Z',
    total_domains: domains.length,
    internal_domains: ['branch.example', 'example.com', ...extraInternal],
  };
}

type PrivacyCallbacks = {
  onSuccess?: (data: EmailPrivacy) => void;
  onError?: (error: Error) => void;
  onSettled?: () => void;
};

function policyFor(preset: ModePreset): EmailPolicyView {
  return {
    ...policyPreset(preset),
    authoring_available: authoringAvailable,
  };
}

function policyPreset(preset: ModePreset): EmailPolicyView {
  if (preset === 'rules') {
    return {
      authoring_available: true,
      enabled: true,
      mode: 'selected',
      effect: '',
      link_id: 'link-1',
      mailbox_email: 'owner@example.com',
      revision: 3,
      rules: SAMPLE_RULES,
      token: { kind: 'legacy', fingerprint: 'rules-token' },
    };
  }
  if (preset === 'savedOff') {
    return {
      authoring_available: true,
      enabled: false,
      mode: 'selected',
      effect: '',
      link_id: 'link-1',
      mailbox_email: 'owner@example.com',
      revision: 3,
      rules: SAMPLE_RULES,
      token: { kind: 'legacy', fingerprint: 'saved-off-token' },
    };
  }
  if (preset === 'off') {
    return {
      authoring_available: true,
      enabled: false,
      mode: 'all',
      effect: '',
      link_id: 'link-1',
      mailbox_email: 'owner@example.com',
      revision: null,
      rules: null,
      token: { kind: 'legacy', fingerprint: 'off-token' },
    };
  }
  return {
    authoring_available: true,
    enabled: true,
    mode: 'all',
    effect: '',
    link_id: 'link-1',
    mailbox_email: 'owner@example.com',
    revision: null,
    rules: null,
    token: { kind: 'legacy', fingerprint: 'all-token' },
  };
}

function CrmEmailPrivacyFixture() {
  const [preset, setPreset] = createSignal<ModePreset>(initialMode);
  const [inSheet] = createSignal(initialSheet);
  const [canRemove] = createSignal(initialAdmin);
  const [hasHistory] = createSignal(initialHistory);
  const [openedCompanies, setOpenedCompanies] = createSignal<string[]>([]);
  const [feedbackError, setFeedbackError] = createSignal<string>('');
  const [feedbackSuccess, setFeedbackSuccess] = createSignal<string>('');
  const [correspondentsFailed, setCorrespondentsFailed] = createSignal(
    correspondentsPreset === 'error'
  );
  const [correspondentsHeld, setCorrespondentsHeld] = createSignal(
    params.get('holdCorrespondents') === '1'
  );
  const [policyHeld, setPolicyHeld] = createSignal(
    params.get('holdPolicy') === '1'
  );
  const [stopPending, setStopPending] = createSignal(false);
  let settleStop: ((ok: boolean) => void) | undefined;
  const [policy, setPolicy] = createSignal<EmailPolicyView>(
    policyFor(initialMode)
  );
  const [teamDomains, setTeamDomains] = createSignal<string[]>([
    'archived-acme.example',
    'archived-alpha.example.net',
    'archived-beta.example.net',
    'blocked-manual.example.net',
  ]);
  const archivedMap: Record<string, string> = {
    'archived-acme.example': 'company-acme',
    'archived-alpha.example.net': 'company-alpha',
    'archived-beta.example.net': 'company-beta',
  };

  const switchPreset = (next: ModePreset) => {
    setPreset(next);
    setPolicy(policyFor(next));
  };

  const policySource: EmailPolicySource = {
    scope: () => `team-${preset()}`,
    createRuleName: () => () => undefined,
    createCorrespondents: () => ({
      get data() {
        return correspondentsFailed() || correspondentsHeld()
          ? undefined
          : correspondentsFor(correspondentsPreset);
      },
      get isPending() {
        return correspondentsHeld();
      },
      get isSuccess() {
        return !correspondentsFailed() && !correspondentsHeld();
      },
      get isError() {
        return correspondentsFailed();
      },
      get isLoading() {
        return correspondentsHeld();
      },
      refetch: async () => {
        setCorrespondentsFailed(false);
        return undefined;
      },
    }),
    createCorrespondentSearch: (query) => () => {
      const asked = query().toLowerCase();
      if (asked.startsWith('dana'))
        return [{ email: 'dana@delta.example', name: 'Dana Diaz' }];
      if (asked.startsWith('ivy'))
        return [{ email: 'ivy@initech.example', name: 'Ivy Ito' }];
      if (asked.startsWith('sam'))
        return [
          { email: 'sam@example.com', name: 'Sam Colleague' },
          { email: 'sam@eu.branch.example', name: 'Sam Branch' },
          { email: 'sam@samco.example', name: 'Sam Client' },
        ];
      return [];
    },
    createPreview: () => ({
      data: undefined,
      isPending: false,
      isSuccess: true,
      isError: false,
      isLoading: false,
      refetch: async () => undefined,
    }),
    query: {
      get data() {
        return policyHeld() ? undefined : policy();
      },
      get isPending() {
        return policyHeld();
      },
      get isSuccess() {
        return !policyHeld();
      },
      isError: false,
      get isLoading() {
        return policyHeld();
      },
      refetch: async () => undefined,
    },
    read: async () => ok(policy()),
    validate: async (json) => {
      const parsed = JSON.parse(json) as {
        schema_version?: unknown;
        include?: unknown;
      };
      if (
        parsed.schema_version !== 1 ||
        !Array.isArray(parsed.include) ||
        parsed.include.some(
          (rule) =>
            typeof rule !== 'object' ||
            rule === null ||
            !('kind' in rule) ||
            typeof (rule as { kind?: unknown }).kind !== 'string'
        )
      ) {
        return err([
          {
            code: 'HTTP_ERROR',
            message:
              'invalid email rules: include[0]: missing field `kind` at line 1 column 53',
          },
        ]);
      }
      if (json.includes('"offline.example"'))
        return err([{ code: 'NETWORK_ERROR', message: 'Failed to fetch' }]);
      if (json.includes('"busy.example"'))
        return err([
          { code: 'HTTP_ERROR', message: 'HTTP error! status: 503' },
        ]);
      if (json.includes('"gmail.com"')) {
        return err([
          {
            code: 'HTTP_ERROR',
            message:
              'domain rules require a company domain, not a public suffix or personal provider',
          },
        ]);
      }
      return ok({
        rules: parsed as typeof SAMPLE_RULES,
        effect: '',
        broad_rule_indices: [],
        inactive_rule_indices: [],
      });
    },
    rewrite: async ({ instruction, rules }) => {
      const asked = instruction.toLowerCase();
      if (asked.includes('nobody'))
        return err({ kind: 'not_found', rule: 'contact', value: 'Nobody' });
      if (asked.includes('gmail'))
        return ok({
          ...rules,
          include: [...rules.include, { kind: 'domain', domain: 'gmail.com' }],
        });
      if (asked.includes('stop'))
        return ok({
          ...rules,
          include: rules.include.filter((rule) => rule.kind !== 'address'),
        });
      return ok({
        ...rules,
        include: [
          ...rules.include,
          { kind: 'domain', domain: 'globex.example' },
        ],
      });
    },
    change: async (command) => {
      if (command.change.action === 'enable_all') {
        const next = policyFor('all');
        setPolicy(next);
        return ok({
          audit_event_id: 'evt-all',
          effect: '',
          enabled: true,
          mode: 'all',
          replayed: false,
          revision: null,
          token: next.token!,
        });
      }
      if (command.change.action === 'replace_rules') {
        if (conflictOnce) {
          conflictOnce = false;
          return err([{ code: 'CONFLICT', message: 'Resource conflict' }]);
        }
        rulesSaves += 1;
        const next = {
          ...policyFor('rules'),
          rules: command.change.rules,
          token: {
            kind: 'legacy' as const,
            fingerprint: `rules-token-${rulesSaves}`,
          },
        };
        setPolicy(next);
        return ok({
          audit_event_id: 'evt-rules',
          effect: '',
          enabled: true,
          mode: 'selected',
          replayed: false,
          revision: 4,
          token: next.token!,
        });
      }
      const next = policyFor('off');
      setPolicy(next);
      return ok({
        audit_event_id: 'evt-off',
        effect: '',
        enabled: false,
        mode: 'all',
        replayed: false,
        revision: null,
        token: next.token!,
      });
    },
    preview: async () => ok(null),
    startPreview: async () =>
      ok({
        preview_id: 'preview-1',
        context_id: 'ctx-1',
        created_at: '2026-12-08T18:00:00Z',
        expires_at: '2026-12-08T18:10:00Z',
        status: 'complete',
        scanned_threads: 12,
        counts: {
          current: 12,
          proposed: 4,
          added: 0,
          removed: 8,
          retained: 4,
          denied: 1,
        },
      }),
    cancelPreview: async () => ok(undefined),
    history: async () =>
      ok({ events: hasHistory() ? SAMPLE_HISTORY : [], next_cursor: null }),
    revision: async () => ok(null),
  };

  const succeed = (options?: PrivacyCallbacks) => {
    options?.onSuccess?.(currentPrivacy());
    options?.onSettled?.();
  };

  const currentPrivacy = (): EmailPrivacy => ({
    enabled: policy().enabled,
    mailboxEmail: policy().mailbox_email ?? null,
    mailboxLinkId: policy().link_id ?? null,
    teamDomains: teamDomains(),
    personalDomains: ['private.example'],
    canRemoveTeamDomains: canRemove(),
    archivedTeamDomains: canRemove() ? archivedMap : {},
    mailboxes:
      mailboxesPreset === 'keptOff'
        ? [
            {
              linkId: 'link-1',
              emailAddress: 'owner@example.com',
              isPrimary: true,
              enabled: policy().enabled,
              mode: policy().mode,
              canEnable: true,
            },
            {
              linkId: 'link-2',
              emailAddress: 'second@example.com',
              isPrimary: false,
              enabled: true,
              mode: 'all',
              canEnable: true,
            },
            {
              linkId: 'link-3',
              emailAddress: 'kept@example.com',
              isPrimary: false,
              enabled: false,
              mode: 'selected',
              canEnable: true,
            },
          ]
        : [],
    sharedInboxes: [],
    multiInboxAvailable: false,
  });

  const privacySource = {
    query: {
      isPending: false,
      isSuccess: true,
      isLoading: false,
      isError: false,
      refetch: async () => {},
      get data(): EmailPrivacy {
        return currentPrivacy();
      },
    },
    update: {
      get isPending() {
        return stopPending();
      },
      mutate: (
        input: {
          action: string;
          domain?: string;
          enabled?: boolean;
          link_id?: string | null;
        },
        options?: PrivacyCallbacks
      ) => {
        if (input.action === 'set_consent' && input.enabled === true) {
          const target = currentPrivacy().mailboxes.find(
            (mailbox) => mailbox.linkId === input.link_id
          );
          // As on the server, the legacy switch can't turn saved rules into all mail.
          if ((target?.mode ?? policy().mode) === 'selected') {
            const message = 'Could not update CRM email settings';
            setFeedbackError(message);
            options?.onError?.(new Error(message));
            options?.onSettled?.();
            return;
          }
          setPolicy(policyFor('all'));
          succeed(options);
          return;
        }
        mutateOther(input, options);
      },
    },
    createExcludedThreads: () => ({
      data: { threads: [], nextCursor: null },
      isPending: false,
      isSuccess: true,
      isLoading: false,
      isError: false,
      refetch: async () => {},
    }),
  } as unknown as ReturnType<CrmContext['createEmailPrivacy']>;

  function mutateOther(
    input: { action: string; domain?: string; enabled?: boolean },
    options?: PrivacyCallbacks
  ) {
    if (input.action === 'set_consent' && input.enabled === false) {
      if (stopBehavior === 'deferred' || stopBehavior === 'deferred-fail') {
        setStopPending(true);
        // Simulate mid-refresh policy refetch returning enabled: false before
        // the mutation's refresh settles (only when server accepted PUT).
        if (stopBehavior === 'deferred') setPolicy(policyFor('off'));
        settleStop = (succeeded) => {
          settleStop = undefined;
          setStopPending(false);
          if (succeeded) {
            setPolicy(policyFor('off'));
            options?.onSuccess?.(currentPrivacy());
          } else {
            const message = 'Could not update CRM email settings';
            setFeedbackError(message);
            options?.onError?.(new Error(message));
          }
          options?.onSettled?.();
        };
        return;
      }
      setPolicy(policyFor('off'));
      options?.onSuccess?.(currentPrivacy());
      options?.onSettled?.();
      return;
    }
    if (input.action === 'remove_domain' && input.domain) {
      setTeamDomains((list) => list.filter((d) => d !== input.domain));
      options?.onSuccess?.(currentPrivacy());
      options?.onSettled?.();
    }
  }

  const crmContext = {
    createEmailPrivacy: () => privacySource,
    createEmailPolicy: () => policySource,
    createMailboxRemoval: () => ({
      createSharedMailboxes: () => ({
        data: [],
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
      preview: async () =>
        removalOk({
          mailbox: {
            linkId: 'link-1',
            email: 'owner@example.com',
            sharing: false,
          },
          companies: removalCounts ? 2 : 0,
          contacts: removalCounts ? 3 : 0,
          archivedCompanies: 0,
          revision: 'rev-1',
        }),
      remove: async () => removalOk({ companies: 0, contacts: 0 }),
      restore: async () =>
        removalOk({
          restoredCompanies: 0,
          restoredContacts: 0,
          skipped: 0,
          counted: true,
          remaining: 0,
        }),
    }),
    connectMailbox: () => {},
    feedback: {
      success: (message: string, options?: { subtext?: string }) =>
        setFeedbackSuccess(
          options?.subtext ? `${message} / ${options.subtext}` : message
        ),
      failure: (message: string) => setFeedbackError(message),
    },
    createNavigation: () => ({
      leaveDeleted: async () => {},
      splitId: undefined,
      openWithSplit: (
        target: { type: string; id: string },
        options?: { preferNewSplit?: boolean }
      ) => {
        setOpenedCompanies((prev) => [
          ...prev,
          `${target.id}:${options?.preferNewSplit ? 'split' : 'same'}`,
        ]);
      },
      openEntity: () => {},
    }),
  } as unknown as CrmContext;

  // The route remounts its view when access is checked again.
  const [mounted, setMounted] = createSignal(true);
  const renderContent = () => (
    <div
      class="h-screen w-screen bg-panel text-ink"
      data-opened-companies={openedCompanies().join(',')}
      data-feedback-error={feedbackError()}
    >
      <div class="sr-only">
        <button type="button" onClick={() => switchPreset('all')}>
          Preset all
        </button>
        <button type="button" onClick={() => switchPreset('rules')}>
          Preset rules
        </button>
        <button type="button" onClick={() => switchPreset('off')}>
          Preset off
        </button>
        <button type="button" onClick={() => settleStop?.(true)}>
          Resolve stop
        </button>
        <button type="button" onClick={() => settleStop?.(false)}>
          Reject stop
        </button>
        <button
          type="button"
          onClick={() => {
            setMounted(false);
            setMounted(true);
          }}
        >
          Remount settings
        </button>
      </div>
      <Show when={mounted()}>
        <CrmEmailPrivacySettings
          place={place}
          renderOverview={(overview) => (
            <SettingsPage
              title="CRM"
              description="Manage email sharing and shape your team’s deal pipeline."
            >
              {overview}
            </SettingsPage>
          )}
        />
      </Show>
    </div>
  );

  const [detailsOpen, setDetailsOpen] = createSignal(false);
  // A company's touch details sheet, set up as the side panel sets it up.
  const renderDetails = () => (
    <>
      <button type="button" onClick={() => setDetailsOpen(true)}>
        Show details
      </button>
      <MobileDrawer
        side="bottom"
        open={detailsOpen()}
        onOpenChange={setDetailsOpen}
        preventScroll={false}
        preventScrollbarShift={false}
      >
        <MobileDrawer.Portal>
          <MobileDrawer.Overlay />
          <MobileDrawer.Content aria-label="Item details">
            <MobileDrawer.Handle />
            <MobileDrawer.ScrollBody>
              <div class="p-4">
                <CompanySharingSection
                  company={{ id: 'company-1' } as CrmCompanyEntity}
                />
              </div>
            </MobileDrawer.ScrollBody>
          </MobileDrawer.Content>
        </MobileDrawer.Portal>
      </MobileDrawer>
    </>
  );

  // A CRM list pane: the split panel reserves the status bar above it, and
  // the app's status banner, when shown, has already taken that inset.
  const renderBannerView = () => (
    <div
      class="relative flex h-dvh w-dvw min-h-0 min-w-0 flex-col overflow-hidden bg-panel text-ink"
      classList={{ 'touch:[--safe-top:0px]': statusBannerShown }}
      style={{ '--mobile-content-inset-top': 'var(--safe-top, 0px)' }}
    >
      <CrmEmailOptInBanner enabled>
        <MobileListLayout
          header={
            <div data-crm-mobile-tabs class="flex min-w-0 items-center gap-2">
              <span class="island inline-flex h-11 items-center rounded-full px-4 text-sm">
                Companies
              </span>
            </div>
          }
        >
          <div class="min-h-0 flex-1 overflow-y-auto px-4 touch:pt-(--mobile-content-inset-top)">
            <div data-crm-company-row class="flex h-12 items-center text-sm">
              Acme
            </div>
          </div>
        </MobileListLayout>
      </CrmEmailOptInBanner>
    </div>
  );

  // The CRM settings pane in the workspace's detail frame, which reserves no
  // top inset while no top bar floats in it.
  const renderSettingsView = () => (
    <div
      class="relative flex h-dvh w-dvw min-h-0 min-w-0 flex-col overflow-hidden bg-panel text-ink"
      style={{ '--mobile-content-inset-top': 'var(--safe-top, 0px)' }}
    >
      <ViewShell.Root asidePreferenceKey="crm-email-privacy-fixture">
        <CollectionPanes list={<div />} hasDetail returnToList={() => {}}>
          <CrmEmailOptInBanner enabled>
            <CrmSettingsHeader
              navigation={
                <ViewSidebar.Toggle action="expand" presentation="pill" />
              }
              onClose={() => {}}
            />
            <div class="min-h-0 min-w-0 flex-1 [--mobile-content-inset-top:0px]" />
          </CrmEmailOptInBanner>
        </CollectionPanes>
      </ViewShell.Root>
    </div>
  );

  return (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <CrmProvider value={crmContext}>
          <div
            class="contents"
            data-fixture-state
            data-feedback-success={feedbackSuccess()}
            data-feedback-error={feedbackError()}
            data-mode={policy().enabled ? policy().mode : 'off'}
            data-rules={JSON.stringify(policy().rules ?? null)}
          />
          <button
            type="button"
            class="sr-only"
            data-testid="finish-correspondents-read"
            onClick={() => setCorrespondentsHeld(false)}
          >
            Finish correspondents read
          </button>
          <button
            type="button"
            class="sr-only"
            data-testid="finish-policy-read"
            onClick={() => setPolicyHeld(false)}
          >
            Finish policy read
          </button>
          {initialBanner ? (
            renderBannerView()
          ) : initialSettings ? (
            renderSettingsView()
          ) : initialDetails ? (
            renderDetails()
          ) : initialSection ? (
            <CompanySharingSection
              company={{ id: 'company-1' } as CrmCompanyEntity}
            />
          ) : inSheet() ? (
            <SettingsSheetContext.Provider value={true}>
              {renderContent()}
            </SettingsSheetContext.Provider>
          ) : (
            renderContent()
          )}
        </CrmProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  );
}

const root = document.getElementById('root');
if (root) {
  document.documentElement.setAttribute(
    'data-touch-device',
    String(initialSheet || initialDetails || initialTouch)
  );
  if (statusBarHeight > 0) {
    document.documentElement.style.setProperty(
      '--tauri-inset-top',
      `${statusBarHeight}px`
    );
  }
  const darkTheme =
    DEFAULT_THEMES.find((theme) => theme.mode === 'dark') ?? DEFAULT_THEMES[0];
  applyTheme(darkTheme.id);
  render(() => <CrmEmailPrivacyFixture />, root);
}
