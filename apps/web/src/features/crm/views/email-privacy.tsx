import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import {
  enableCrmMultiInbox,
  enableCrmSelectiveEmailContribution,
  enableCrmThreadExclusions,
} from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import { onElementConnect } from '@core/util/onElementConnect';
import { useSplitNavigationHandler } from '@core/util/useSplitNavigationHandler';
import { Button, Dialog, Panel } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  batch,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  For,
  type JSX,
  Match,
  on,
  onCleanup,
  onMount,
  Show,
  Suspense,
  Switch,
  untrack,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { match } from 'ts-pattern';
import {
  SettingsCard,
  SettingsRow,
  SettingsSection,
  SettingsSections,
} from '../../settings/primitives';
import { DialogEscape } from '../components/dialog-escape';
import { RemovalConfirmDialog } from '../components/mailbox-removal';
import { useCrmContext } from '../context/crm-context';
import type { EmailPolicySource } from '../context/email-policy';
import type { SettingsPlace } from '../context/settings-place';
import {
  type EmailBlockScope,
  hasOwnSharedMailbox,
  type MailboxDomainConflict,
  partitionBlockedDomains,
  showMultiInboxList,
  visibleSharedInboxes,
} from '../core/email-privacy';
import {
  createEmailPolicySettings,
  type KeptPolicyEdit,
} from '../primitives/email-policy-settings';
import { createRemovalPrompt } from '../primitives/mailbox-removal';
import {
  EmailPolicyNotices,
  type EmailPolicyPage,
  EmailPolicyPages,
} from './email-policy-pages';
import {
  LegacyContributionSection,
  SelectiveContributionSection,
  SelectiveOverviewRulesSection,
  SharedInboxesSection,
} from './email-privacy-mailboxes';
import { EmailShareDialog } from './email-share-dialog';
import { removalNotices } from './shared/mailbox-removal';

type PrivacySource = ReturnType<
  ReturnType<typeof useCrmContext>['createEmailPrivacy']
>;

function domainWarningText(reason: MailboxDomainConflict | undefined) {
  if (!reason) return undefined;
  return match(reason)
    .with('company', () => t('crm.privacyCompanyMailboxDomain'))
    .with('personal_provider', () => t('crm.privacyPersonalMailboxDomain'))
    .exhaustive(() => undefined);
}

function OpenArchivedCompanyButton(props: {
  domain: string;
  onOpen: (preferNewSplit: boolean) => void;
}) {
  const open = useSplitNavigationHandler<HTMLButtonElement>((event) =>
    props.onOpen(event.shiftKey)
  );
  return (
    <Button
      variant="ghost"
      size="sm"
      aria-label={t('crm.privacyOpenArchivedCompanyLabel', {
        domain: props.domain,
      })}
      onMouseDown={open.onMouseDown}
      onClick={open.onClick}
    >
      {t('crm.privacyOpenArchivedCompany')}
    </Button>
  );
}

export function DomainBlocklist(props: {
  source: PrivacySource;
  scope: EmailBlockScope;
  onOpenCompany?: () => void;
}) {
  const navigation = useCrmContext().createNavigation();
  const [input, setInput] = createStore<{ domain: string; error?: string }>({
    domain: '',
  });
  const errorId = createUniqueId();
  const settings = () =>
    props.source.query.isPending ? undefined : props.source.query.data;
  const domains = () =>
    props.scope === 'team'
      ? settings()?.teamDomains
      : settings()?.personalDomains;
  const canRemove = () =>
    props.scope === 'personal' || settings()?.canRemoveTeamDomains;
  const warnings = () =>
    props.scope === 'team'
      ? settings()?.teamDomainWarnings
      : settings()?.personalDomainWarnings;
  const busy = () => props.source.update.isPending;
  const archivedCompany = (domain: string) =>
    props.scope === 'team'
      ? settings()?.archivedTeamDomains?.[domain]
      : undefined;
  const grouped = createMemo(() =>
    partitionBlockedDomains(
      domains() ?? [],
      settings()?.archivedTeamDomains,
      props.scope === 'team' && Boolean(canRemove())
    )
  );
  const openCompany = (id: string, preferNewSplit: boolean) => {
    props.onOpenCompany?.();
    navigation.openWithSplit(
      { type: 'company', id },
      { activate: true, preferNewSplit }
    );
  };
  const rowDescription = (domain: string) =>
    domainWarningText(warnings()?.[domain]);
  // An archived company's domain can't be removed until the company is
  // restored, so admins get the company instead. No action returns undefined:
  // SettingsRow renders its control column for any truthy child.
  const rowAction = (domain: string) => {
    if (!canRemove()) return undefined;
    const company = archivedCompany(domain);
    if (company)
      return (
        <OpenArchivedCompanyButton
          domain={domain}
          onOpen={(preferNewSplit) => openCompany(company, preferNewSplit)}
        />
      );
    return (
      <Button
        variant="ghost"
        size="sm"
        disabled={busy()}
        aria-label={t('crm.privacyRemoveDomain', { domain })}
        onClick={() =>
          props.source.update.mutate({
            action: 'remove_domain',
            scope: props.scope,
            domain,
          })
        }
      >
        {t('crm.privacyRemove')}
      </Button>
    );
  };
  const add = (event: SubmitEvent) => {
    event.preventDefault();
    const domain = input.domain.trim();
    if (!domain || busy()) return;
    setInput('error', undefined);
    props.source.update.mutate(
      { action: 'add_domain', scope: props.scope, domain },
      {
        onSuccess: () => {
          if (input.domain.trim() === domain)
            setInput({ domain: '', error: undefined });
        },
        onError: (error) => {
          if (input.domain.trim() === domain)
            setInput('error', error.message || t('crm.privacyUpdateFailed'));
        },
      }
    );
  };
  const renderDomainRow = (item: string) => (
    <SettingsRow
      label={<span class="wrap-anywhere">{item}</span>}
      description={rowDescription(item)}
      // A long domain wraps beside Remove instead of pushing it onto
      // its own line in the phone settings sheet.
      class="flex-nowrap"
    >
      {rowAction(item)}
    </SettingsRow>
  );
  return (
    <SettingsSection
      title={
        props.scope === 'team'
          ? t('crm.privacyTeamTitle')
          : t('crm.privacyPersonalTitle')
      }
      description={
        props.scope === 'team'
          ? t('crm.privacyTeamDescription')
          : t('crm.privacyPersonalDescription')
      }
    >
      <Show
        when={grouped().regular.length > 0 || grouped().archived.length > 0}
        fallback={
          <SettingsCard>
            <p class="px-4 py-3 text-sm text-ink-muted">
              {t('crm.privacyNoDomains')}
            </p>
          </SettingsCard>
        }
      >
        <Show when={grouped().regular.length > 0}>
          <SettingsCard>
            <For each={grouped().regular}>{renderDomainRow}</For>
          </SettingsCard>
        </Show>
        <Show when={grouped().archived.length > 0}>
          <p
            class={
              grouped().regular.length > 0
                ? 'border-t border-ink/5 pt-3 text-xs text-ink-muted'
                : 'pt-1 text-xs text-ink-muted'
            }
          >
            {t('crm.privacyArchivedCompanyDomainsNote')}
          </p>
          <SettingsCard>
            <For each={grouped().archived}>{renderDomainRow}</For>
          </SettingsCard>
        </Show>
      </Show>
      <form
        onSubmit={add}
        class="flex flex-col gap-2 border-t border-ink/5 pt-3"
      >
        <div class="flex gap-2">
          <input
            aria-label={
              props.scope === 'team'
                ? t('crm.privacyTeamDomainLabel')
                : t('crm.privacyPersonalDomainLabel')
            }
            class="settings-input min-w-0 flex-1"
            aria-invalid={!!input.error}
            aria-describedby={input.error ? errorId : undefined}
            placeholder={t('crm.privacyDomainPlaceholder')}
            value={input.domain}
            onInput={(e) =>
              setInput({ domain: e.currentTarget.value, error: undefined })
            }
            onKeyDown={(event) => {
              if (event.key !== 'Escape' || event.defaultPrevented) return;
              // Escape cancels a composition before it leaves the field. Safari
              // reports that key as not composing; its key code still marks it.
              if (event.isComposing || event.keyCode === 229) return;
              const panel = event.currentTarget.closest<HTMLElement>(
                '[data-settings-panel]'
              );
              if (!panel) return;
              event.preventDefault();
              event.currentTarget.blur();
              panel.focus({ preventScroll: true });
            }}
          />
          <Button
            type="submit"
            variant="secondary"
            size="sm"
            disabled={busy() || !input.domain.trim()}
          >
            {t('crm.privacyAddDomain')}
          </Button>
        </div>
        <Show when={input.error}>
          <p id={errorId} class="text-sm text-failure" role="alert">
            {input.error}
          </p>
        </Show>
      </form>
    </SettingsSection>
  );
}

function ThreadExclusions(props: {
  source: PrivacySource;
  onOpenThread?: () => void;
}) {
  const { EmailThreadMention } = useCrmContext();
  const [after, setAfter] = createSignal<string>();
  const query = props.source.createExcludedThreads(after);
  return (
    <SettingsSection
      title={t('crm.privacyThreadsTitle')}
      description={t('crm.privacyThreadsDescription')}
    >
      <Show
        when={!query.isPending && query.data}
        fallback={
          <Show when={query.isError} fallback={<PrivacySettingsSkeleton />}>
            <p class="text-sm text-ink-muted" role="status">
              {t('crm.privacyLoadFailed')}
              <Button
                variant="ghost"
                onClick={() => fireAndForget(query.refetch(), 'crm')}
              >
                {t('crm.privacyRetry')}
              </Button>
            </p>
          </Show>
        }
      >
        <Show when={query.isError}>
          <p class="text-sm text-ink-muted" role="status">
            {t('crm.privacyLoadFailed')}
            <Button
              variant="ghost"
              onClick={() => fireAndForget(query.refetch(), 'crm')}
            >
              {t('crm.privacyRetry')}
            </Button>
          </p>
        </Show>
        <SettingsCard>
          <For
            each={query.data?.threads}
            fallback={
              <p class="px-6 py-3 text-sm text-ink-muted">
                {t('crm.privacyNoThreads')}
              </p>
            }
          >
            {(thread) => (
              <SettingsRow
                label={
                  <EmailThreadMention
                    threadId={thread.threadId}
                    subject={thread.subject || t('crm.privacyThreadNoSubject')}
                    onOpened={props.onOpenThread}
                  />
                }
              >
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={props.source.update.isPending}
                  aria-label={t('crm.privacyRestoreThreadLabel', {
                    subject: thread.subject || t('crm.privacyThreadNoSubject'),
                  })}
                  onClick={() =>
                    props.source.update.mutate({
                      action: 'set_thread_exclusion',
                      thread_id: thread.threadId,
                      excluded: false,
                    })
                  }
                >
                  {t('crm.privacyRestoreThread')}
                </Button>
              </SettingsRow>
            )}
          </For>
        </SettingsCard>
        <div class="flex justify-end gap-2">
          <Show when={after()}>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => setAfter(undefined)}
            >
              {t('crm.privacyThreadsFirst')}
            </Button>
          </Show>
          <Show when={query.data?.nextCursor}>
            {(cursor) => (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => setAfter(cursor())}
              >
                {t('crm.privacyThreadsNext')}
              </Button>
            )}
          </Show>
        </div>
      </Show>
    </SettingsSection>
  );
}

function LegacyEmailPrivacySettings(props: {
  onOptIn?: () => void;
  /** Sharing stopped; `returnFocus` is where focus goes after what follows. */
  onStopped?: (
    linkId: string | null | undefined,
    returnFocus: () => HTMLElement | undefined,
    audience?: 'own' | 'admin'
  ) => void;
  onConnectEmail?: () => void;
  onOpenThread?: () => void;
  onOpenCompany?: () => void;
  source: PrivacySource;
  policyUnavailable?: boolean;
}) {
  const threadExclusions = useFeatureFlag(enableCrmThreadExclusions);
  const multiInboxFlag = useFeatureFlag(enableCrmMultiInbox);
  const source = props.source;
  const settings = () =>
    source.query.isSuccess ? source.query.data : undefined;
  const multiInbox = () =>
    showMultiInboxList(settings(), !!multiInboxFlag().enabled);
  const sharedInboxes = () =>
    visibleSharedInboxes(settings(), !!multiInboxFlag().enabled);
  const anyEnabled = () => hasOwnSharedMailbox(settings());
  const [stopping, setStopping] = createSignal(false);
  const [stoppingLinkId, setStoppingLinkId] = createSignal<string>();
  const toggleMailbox = (
    linkId: string,
    currentlyEnabled: boolean,
    returnFocus: () => HTMLElement | undefined,
    audience: 'own' | 'admin' = 'own'
  ) => {
    if (stoppingLinkId()) return;
    if (!currentlyEnabled && props.policyUnavailable) return;
    if (currentlyEnabled) setStoppingLinkId(linkId);
    source.update.mutate(
      {
        action: 'set_consent',
        enabled: !currentlyEnabled,
        link_id: linkId,
      },
      {
        onSettled: () => {
          if (currentlyEnabled) setStoppingLinkId(undefined);
        },
        onSuccess: () =>
          currentlyEnabled
            ? props.onStopped?.(linkId, returnFocus, audience)
            : props.onOptIn?.(),
      }
    );
  };
  return (
    <Show
      when={settings()}
      fallback={
        <Show
          when={source.query.isError}
          fallback={<PrivacySettingsSkeleton />}
        >
          <p class="text-sm text-ink-muted" role="status">
            {t('crm.privacyLoadFailed')}
            <Button
              variant="ghost"
              onClick={() => fireAndForget(source.query.refetch(), 'crm')}
            >
              {t('crm.privacyRetry')}
            </Button>
          </p>
        </Show>
      }
    >
      <LegacyContributionSection
        settings={settings()}
        multiInbox={multiInbox()}
        anyEnabled={anyEnabled()}
        stopping={stopping()}
        stoppingLinkId={stoppingLinkId()}
        busy={source.update.isPending}
        policyUnavailable={props.policyUnavailable}
        onConnectEmail={props.onConnectEmail}
        onTogglePrimary={(returnFocus) => {
          if (stopping()) return;
          if (!settings()?.enabled && props.policyUnavailable) return;
          const linkId = settings()?.mailboxLinkId;
          const stoppingNow = Boolean(settings()?.enabled);
          if (stoppingNow) setStopping(true);
          source.update.mutate(
            {
              action: 'set_consent',
              enabled: !stoppingNow,
              link_id: linkId,
            },
            {
              onSettled: () => {
                if (stoppingNow) setStopping(false);
              },
              onSuccess: (data) =>
                data.enabled
                  ? props.onOptIn?.()
                  : props.onStopped?.(linkId, returnFocus),
            }
          );
        }}
        onToggleMailbox={(linkId, currentlyEnabled, returnFocus) =>
          toggleMailbox(linkId, currentlyEnabled, returnFocus)
        }
      />
      <SharedInboxesSection
        inboxes={sharedInboxes()}
        selective={false}
        canAuthor={false}
        busy={source.update.isPending}
        stoppingLinkId={stoppingLinkId()}
        policyUnavailable={props.policyUnavailable}
        onToggleConsent={(inbox, returnFocus) =>
          toggleMailbox(inbox.linkId, inbox.enabled, returnFocus, 'admin')
        }
      />
      <DomainBlocklist
        source={source}
        scope="team"
        onOpenCompany={props.onOpenCompany}
      />
      <DomainBlocklist source={source} scope="personal" />
      <Show when={threadExclusions().enabled}>
        <ThreadExclusions source={source} onOpenThread={props.onOpenThread} />
      </Show>
    </Show>
  );
}

type PrivacySettingsProps = {
  onOptIn?: () => void;
  /** Called before the add-inbox flow opens, so a host dialog can step aside. */
  onConnectEmail?: () => void;
  onOpenThread?: () => void;
  /** Called before an archived company opens, so a host dialog can step aside. */
  onOpenCompany?: () => void;
  /** Called before the share flow's Review opens the blocked domains, so a host dialog can step aside. */
  onReviewBlocked?: () => void;
  renderOverview?: (content: JSX.Element) => JSX.Element;
  /** Keeps the open page and an unsaved rules edit across a remount. */
  place?: SettingsPlace;
  /**
   * Change opens the share flow, as in a host dialog, rather than settings
   * pages nested inside it.
   */
  changeOpensShare?: boolean;
};

type PolicyPlace = { page: EmailPolicyPage; linkId?: string };

function SelectiveEmailPrivacy(
  props: PrivacySettingsProps & {
    source: PrivacySource;
    policySource: EmailPolicySource;
    page: EmailPolicyPage;
    setPage(page: EmailPolicyPage): void;
    onSelectMailbox(linkId: string | undefined, next: EmailPolicyPage): void;
    /** What only the stopped mailbox added is being counted. */
    checking: boolean;
    /** Sharing stopped for this mailbox: open its stopped page and ask there. */
    onStoppedPage(
      linkId: string | null | undefined,
      audience: 'own' | 'admin'
    ): void;
    stoppedBack(element: HTMLButtonElement): void;
  }
) {
  const exclusions = useFeatureFlag(enableCrmThreadExclusions);
  const flag = useFeatureFlag(enableCrmSelectiveEmailContribution);
  const multiInboxFlag = useFeatureFlag(enableCrmMultiInbox);
  const settings = createEmailPolicySettings(
    props.policySource,
    () => !!flag().enabled,
    () => props.page === 'preview',
    props.place?.slot<KeptPolicyEdit>('crm.settings.policyEdit')
  );
  const privacySettings = () =>
    props.source.query.isSuccess ? props.source.query.data : undefined;
  const multiInbox = () =>
    showMultiInboxList(privacySettings(), !!multiInboxFlag().enabled);
  const sharedInboxes = () =>
    visibleSharedInboxes(privacySettings(), !!multiInboxFlag().enabled);
  const needsHistoryOnPage = () =>
    (props.page === 'overview' && !multiInbox()) || props.page === 'history';
  usePending(
    'crm.email_policy.history',
    () =>
      needsHistoryOnPage() &&
      !settings.state.historyLoaded &&
      !settings.state.historyError
  );
  const policy = settings.policy;
  const mode = settings.mode;
  const [share, setShare] = createSignal<{
    start: 'choice' | 'pick';
    linkId?: string;
  }>();
  // The share flow saves with its own edit; one left open here, even a saved
  // one, would read that save as a change made elsewhere.
  const openShare = (start: 'choice' | 'pick', linkId?: string | null) => {
    settings.release();
    setShare({ start, linkId: linkId ?? undefined });
  };
  // View rules, on a mailbox this member can't author rules for, stays the
  // read-only page.
  const canChange = (linkId: string | undefined) =>
    settings.canAuthor() &&
    (privacySettings()?.mailboxes.find((item) => item.linkId === linkId)
      ?.canEnable ??
      true);
  const selectMailbox = (linkId: string | undefined, next: EmailPolicyPage) =>
    next === 'mode' && props.changeOpensShare && canChange(linkId)
      ? openShare('choice', linkId)
      : props.onSelectMailbox(linkId, next);
  const go = (next: EmailPolicyPage) => {
    if (settings.state.busy) return;
    if (next === 'all' && mode() === 'all') return;
    if (next === 'overview') {
      props.onSelectMailbox(undefined, 'overview');
      if (!multiInbox()) fireAndForget(settings.loadHistory(), 'crm');
      return;
    }
    if (next === 'editor' || next === 'preview' || next === 'all')
      settings.beginEdit();
    props.setPage(next);
    if (next === 'preview') fireAndForget(settings.inspectPreview(), 'crm');
    if (next === 'current') fireAndForget(settings.inspectCurrent(), 'crm');
    if (next === 'history') fireAndForget(settings.loadHistory(), 'crm');
  };
  onMount(() => {
    if (needsHistoryOnPage()) {
      fireAndForget(settings.loadHistory(), 'crm');
    } else if (props.page === 'preview') {
      settings.beginEdit();
      fireAndForget(settings.inspectPreview(), 'crm');
    } else if (props.page === 'editor' || props.page === 'all') {
      settings.beginEdit();
    } else if (props.page === 'current') {
      fireAndForget(settings.inspectCurrent(), 'crm');
    }
  });
  const shareMailboxAll = (linkId: string) => {
    if (settings.state.busy || props.source.update.isPending) return;
    props.source.update.mutate(
      { action: 'set_consent', enabled: true, link_id: linkId },
      { onSuccess: () => props.onOptIn?.() }
    );
  };
  const stopMailbox = (
    linkId: string | null | undefined,
    audience: 'own' | 'admin' = 'own'
  ) => {
    if (!settings.beginStop(linkId)) return;
    props.source.update.mutate(
      { action: 'set_consent', enabled: false, link_id: linkId },
      {
        onError: () => settings.endStop(false),
        onSuccess: () => {
          settings.endStop(true);
          props.onStoppedPage(linkId, audience);
        },
      }
    );
  };
  const stop = () =>
    stopMailbox(
      policy()?.link_id,
      policy()?.owner_kind === 'shared' ? 'admin' : 'own'
    );
  const anyEnabled = () =>
    multiInbox() ? hasOwnSharedMailbox(privacySettings()) : mode() !== 'off';
  const overview = () => (
    <>
      <EmailPolicyNotices settings={settings} onInspect={() => go('current')} />
      <SelectiveContributionSection
        settings={settings}
        privacySettings={privacySettings()}
        multiInbox={multiInbox()}
        anyEnabled={anyEnabled()}
        updatePending={props.source.update.isPending}
        onConnectEmail={props.onConnectEmail}
        onShareAll={shareMailboxAll}
        onOpenPrimaryMode={() =>
          props.changeOpensShare
            ? openShare('choice', policy()?.link_id)
            : go('mode')
        }
        onOpenHistory={() => go('history')}
        onStopPrimary={stop}
        onSelectMailbox={selectMailbox}
        onStopMailbox={(linkId) => stopMailbox(linkId)}
      />
      <SharedInboxesSection
        inboxes={sharedInboxes()}
        selective={true}
        canAuthor={settings.canAuthor()}
        busy={props.source.update.isPending || settings.state.busy}
        stoppingLinkId={settings.state.stoppingLinkId}
        onToggleConsent={(inbox) => shareMailboxAll(inbox.linkId)}
        onChange={(linkId) => selectMailbox(linkId, 'mode')}
        onStop={(linkId) => stopMailbox(linkId, 'admin')}
      />
      <Show when={!multiInbox()}>
        <SelectiveOverviewRulesSection
          settings={settings}
          onGo={go}
          onEdit={() => openShare('pick', policy()?.link_id)}
        />
      </Show>
      <Show when={props.source.query.isPending || props.source.query.isError}>
        <Show
          when={props.source.query.isError}
          fallback={<PrivacySettingsSkeleton />}
        >
          <p class="text-sm text-ink-muted" role="status">
            {t('crm.privacyLoadFailed')}
            <Button
              variant="ghost"
              onClick={() => fireAndForget(props.source.query.refetch(), 'crm')}
            >
              {t('crm.privacyRetry')}
            </Button>
          </p>
        </Show>
      </Show>
      <Show when={!props.source.query.isPending && props.source.query.data}>
        <DomainBlocklist
          source={props.source}
          scope="team"
          onOpenCompany={props.onOpenCompany}
        />
        <DomainBlocklist source={props.source} scope="personal" />
      </Show>
      <Show when={exclusions().enabled}>
        <ThreadExclusions
          source={props.source}
          onOpenThread={props.onOpenThread}
        />
      </Show>
    </>
  );
  return (
    <>
      <Show
        when={props.page === 'overview'}
        fallback={
          <EmailPolicyPages
            settings={settings}
            page={props.page}
            go={go}
            stop={stop}
            multiInbox={multiInbox()}
            stoppedBack={props.stoppedBack}
            checking={props.checking}
            onPick={() => openShare('pick', policy()?.link_id)}
          />
        }
      >
        {props.renderOverview ? props.renderOverview(overview()) : overview()}
      </Show>
      <EmailShareDialog
        open={!!share()}
        onOpenChange={(open) => {
          if (!open) setShare(undefined);
        }}
        start={share()?.start ?? 'pick'}
        linkId={share()?.linkId}
        onDone={() => go('overview')}
        onReview={props.onReviewBlocked}
      />
    </>
  );
}

export function CrmEmailPrivacySettings(props: PrivacySettingsProps) {
  const flag = useFeatureFlag(enableCrmSelectiveEmailContribution);
  const context = useCrmContext();
  const kept = props.place?.slot<PolicyPlace>('crm.settings.policyPage');
  const restored = kept?.restored;
  const [selectedLinkId, setSelectedLinkId] = createSignal<string | undefined>(
    restored?.linkId
  );
  // A revision's rules load as it opens, so it comes back as History; the
  // stopped notice describes a moment, so it comes back as the overview.
  const [page, setPage] = createSignal<EmailPolicyPage>(
    match(restored?.page)
      .with('revision', () => 'history' as const)
      .with('stopped', undefined, () => 'overview' as const)
      .otherwise((page) => page)
  );
  if (kept)
    createEffect(
      on(
        [page, selectedLinkId],
        ([page, linkId]) => kept.keep({ page, linkId }),
        { defer: true }
      )
    );
  const source = context.createEmailPrivacy();
  const policySource = context.createEmailPolicy(selectedLinkId);
  usePending('crm.email_policy.load', () => policySource.query.isLoading);
  const policy = () =>
    policySource.query.isPending ? undefined : policySource.query.data;
  const hasSelectedMailbox = () => {
    const data = source.query.isSuccess ? source.query.data : undefined;
    return (
      !!data &&
      (data.mailboxes.some((m) => m.enabled && m.mode === 'selected') ||
        data.sharedInboxes.some(
          (s) => s.enabled && s.mode === 'selected' && s.canManage
        ))
    );
  };
  const legacy = () => (
    <LegacyEmailPrivacySettings
      {...props}
      onStopped={offerRemoval}
      source={source}
      policyUnavailable={policySource.query.isError && !policy()}
    />
  );
  const renderOverview = (content: JSX.Element) =>
    props.renderOverview ? props.renderOverview(content) : content;
  const [removalAudience, setRemovalAudience] = createSignal<'own' | 'admin'>(
    'own'
  );
  const removal = context.createMailboxRemoval();
  const prompt = createRemovalPrompt(
    removal,
    removalNotices(context.feedback, 'own')
  );
  let removalOpener: (() => HTMLElement | undefined) | undefined;
  const offerRemoval = (
    linkId: string | null | undefined,
    returnFocus: () => HTMLElement | undefined,
    audience: 'own' | 'admin' = 'own'
  ) => {
    if (!linkId) return;
    setRemovalAudience(audience);
    removalOpener = returnFocus;
    fireAndForget(prompt.offer(linkId), 'crm');
  };
  let stoppedBack: HTMLButtonElement | undefined;
  // A stop takes away the button that started it, so the stopped page it
  // opens puts focus on Back, unless the removal question or whatever the
  // person moved on to while the stop saved already holds it.
  let focusStoppedBack = false;
  // Leaving the stopped page drops the question it is still counting for.
  const showPage = (next: EmailPolicyPage) => {
    if (
      page() === 'stopped' &&
      next !== 'stopped' &&
      prompt.state.phase === 'checking'
    )
      prompt.dismiss();
    if (next !== 'stopped') focusStoppedBack = false;
    setPage(next);
  };
  // A stop from a list row opens that mailbox's stopped page, like its own
  // Stop: selecting it remounts the pages, so the page and its Back live here.
  const showStopped = (
    linkId: string | null | undefined,
    audience: 'own' | 'admin'
  ) => {
    focusStoppedBack = true;
    batch(() => {
      if (linkId && linkId !== policy()?.link_id) setSelectedLinkId(linkId);
      setPage('stopped');
    });
    offerRemoval(linkId, () => stoppedBack, audience);
  };
  onCleanup(() => {
    if (prompt.state.phase === 'checking') prompt.dismiss();
  });
  return (
    <>
      <RemovalConfirmDialog
        audience={removalAudience()}
        open={
          prompt.state.phase === 'confirm' || prompt.state.phase === 'removing'
        }
        pending={prompt.state.phase === 'removing'}
        mailbox={prompt.state.preview?.mailbox.email ?? ''}
        companies={prompt.state.preview?.companies ?? 0}
        contacts={prompt.state.preview?.contacts ?? 0}
        archivedCompanies={prompt.state.preview?.archivedCompanies ?? 0}
        sharing={false}
        changed={prompt.state.changed}
        unconfirmed={prompt.state.unconfirmed}
        onConfirm={() => fireAndForget(prompt.confirm(), 'crm')}
        onDismiss={prompt.dismiss}
        returnFocus={() => removalOpener?.()}
      />
      <Switch>
        <Match
          when={
            flag().loading ||
            (policySource.query.isPending && !policySource.query.isError)
          }
        >
          {renderOverview(<PrivacySettingsSkeleton />)}
        </Match>
        <Match when={policySource.query.isError && !policy()}>
          {renderOverview(
            <>
              <p role="alert" class="text-sm text-failure">
                {t('crm.privacyLoadFailed')}
              </p>
              <div class="flex flex-wrap gap-2">
                <Button
                  variant="ghost"
                  onClick={() =>
                    fireAndForget(policySource.query.refetch(), 'crm')
                  }
                >
                  {t('crm.privacyRetry')}
                </Button>
                <Show when={selectedLinkId()}>
                  <Button
                    variant="secondary"
                    onClick={() =>
                      batch(() => {
                        setSelectedLinkId(undefined);
                        showPage('overview');
                      })
                    }
                  >
                    {t('crm.policyBack')}
                  </Button>
                </Show>
              </div>
              {legacy()}
            </>
          )}
        </Match>
        <Match
          when={
            !flag().enabled &&
            policy()?.mode !== 'selected' &&
            !hasSelectedMailbox()
          }
        >
          {renderOverview(legacy())}
        </Match>
        <Match when={policySource.scope()}>
          {(scope) => (
            <Show when={scope()} keyed>
              {(_scope) => (
                <SelectiveEmailPrivacy
                  {...props}
                  page={page()}
                  setPage={showPage}
                  onSelectMailbox={(linkId, next) =>
                    batch(() => {
                      setSelectedLinkId(linkId);
                      showPage(next);
                    })
                  }
                  onStoppedPage={showStopped}
                  stoppedBack={(element) => {
                    stoppedBack = element;
                    if (!focusStoppedBack) return;
                    onElementConnect(element, () => {
                      if (!focusStoppedBack) return;
                      focusStoppedBack = false;
                      const active = document.activeElement;
                      if (
                        prompt.state.phase === 'confirm' ||
                        prompt.state.phase === 'removing' ||
                        (active &&
                          active !== document.body &&
                          active.isConnected)
                      )
                        return;
                      element.focus();
                    });
                  }}
                  checking={prompt.state.phase === 'checking'}
                  source={source}
                  policySource={policySource}
                />
              )}
            </Show>
          )}
        </Match>
      </Switch>
    </>
  );
}

/**
 * The opt-in banner above a CRM pane's content. On touch the banner is the
 * pane's top edge, so it pads itself by the top safe area and the content
 * below drops that inset while it shows, like the app's status banner.
 */
export function CrmEmailOptInBanner(props: {
  enabled: boolean;
  children: JSX.Element;
}) {
  const context = useCrmContext();
  const selective = useFeatureFlag(enableCrmSelectiveEmailContribution);
  const enabled = createMemo(() => props.enabled);
  const [open, setOpen] = createSignal(false);
  const source = createMemo(() => {
    if (!enabled()) return undefined;
    onCleanup(() => setOpen(false));
    return untrack(() => context.createEmailPrivacy());
  });
  const shown = () => {
    const query = source()?.query;
    return !!query?.isSuccess && !hasOwnSharedMailbox(query.data);
  };
  return (
    <>
      <Suspense fallback={null}>
        <Show when={shown()}>
          <div
            data-crm-opt-in-banner
            class="relative z-2 min-h-5 shrink-0 flex flex-wrap items-center justify-center gap-x-2 bg-accent/10 px-3 py-0.5 text-xs text-ink touch:pt-[calc(var(--safe-top,0px)+0.125rem)]"
          >
            <span>{t('crm.privacyBanner')}</span>
            <Button variant="ghost" size="sm" onClick={() => setOpen(true)}>
              {t('crm.privacyReview')}
            </Button>
          </div>
        </Show>
        <Show when={enabled()}>
          <Show
            when={selective().enabled}
            fallback={
              <CrmEmailPrivacyDialog open={open()} onOpenChange={setOpen} />
            }
          >
            <EmailShareDialog
              open={open()}
              onOpenChange={setOpen}
              start="choice"
            />
          </Show>
        </Show>
      </Suspense>
      <div class="relative flex min-h-0 min-w-0 flex-1 flex-col touch:[[data-crm-opt-in-banner]~&]:[--safe-top:0px]">
        {props.children}
      </div>
    </>
  );
}

export function CrmEmailPrivacyDialog(props: {
  open: boolean;
  onOpenChange(open: boolean): void;
}) {
  let title: HTMLElement | undefined;
  return (
    <DialogEscape open={props.open} onEscape={() => props.onOpenChange(false)}>
      {(dialog) => (
        <Dialog
          open={props.open}
          contentRef={dialog.contentRef}
          onOpenChange={props.onOpenChange}
          onCloseAutoFocus={dialog.returnFocus}
          onOpenAutoFocus={(event) => {
            // Start with the mailbox and consent terms, rather than scrolling a
            // phone drawer to its first editable exclusion field.
            event.preventDefault();
            title?.focus({ preventScroll: true });
          }}
          class="w-[min(640px,95vw)] max-h-[85vh]"
        >
          <Panel depth={2} class="max-h-[85vh] text-ink rounded-xl">
            <Panel.Header class="px-4 py-3 flex items-center justify-between gap-4">
              <Dialog.Title
                ref={(element) => {
                  title = element;
                }}
                tabIndex={-1}
                class="text-base font-medium"
              >
                {t('crm.privacyDialogTitle')}
              </Dialog.Title>
              <Dialog.CloseButton as={Button} variant="ghost" size="sm">
                {t('crm.privacyClose')}
              </Dialog.CloseButton>
            </Panel.Header>
            <Panel.Body scroll class="p-4">
              <SettingsSections>
                <CrmEmailPrivacySettings
                  onOptIn={() => props.onOpenChange(false)}
                  onConnectEmail={() => props.onOpenChange(false)}
                  onOpenThread={() => props.onOpenChange(false)}
                  onOpenCompany={() => props.onOpenChange(false)}
                  onReviewBlocked={() => {
                    dialog.handOffFocus();
                    props.onOpenChange(false);
                  }}
                  changeOpensShare
                />
              </SettingsSections>
            </Panel.Body>
          </Panel>
        </Dialog>
      )}
    </DialogEscape>
  );
}

/** An email-sharing settings card while its settings load. */
function PrivacySettingsSkeleton() {
  return (
    <Skeleton.Root label={t('crm.privacyLoading')} class="flex flex-col gap-2">
      <Skeleton.Line size="sm" width={160} />
      <Skeleton.Box radius="xl" class="h-16 w-full" />
    </Skeleton.Root>
  );
}
