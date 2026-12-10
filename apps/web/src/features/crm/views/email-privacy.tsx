import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import {
  enableCrmSelectiveEmailContribution,
  enableCrmThreadExclusions,
} from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import { useSplitNavigationHandler } from '@core/util/useSplitNavigationHandler';
import { Button, Dialog, Panel } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  createMemo,
  createSignal,
  createUniqueId,
  For,
  type JSX,
  Match,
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
import {
  EmailPolicyRules,
  policyActor,
  policyTime,
} from '../components/email-policy-rules';
import { RemovalConfirmDialog } from '../components/mailbox-removal';
import { useCrmContext } from '../context/crm-context';
import type { EmailPolicySource } from '../context/email-policy';
import {
  type EmailBlockScope,
  type MailboxDomainConflict,
  partitionBlockedDomains,
} from '../core/email-privacy';
import { createEmailPolicySettings } from '../primitives/email-policy-settings';
import { createRemovalPrompt } from '../primitives/mailbox-removal';
import {
  EmailPolicyNotices,
  type EmailPolicyPage,
  EmailPolicyPages,
} from './email-policy-pages';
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

/**
 * Opens the app's add-inbox flow. Connecting a mailbox never opts it in; the
 * member shares it separately afterwards.
 */
function ConnectEmailButton(props: { onConnectEmail?: () => void }) {
  const { connectMailbox } = useCrmContext();
  return (
    <Button
      variant="secondary"
      size="sm"
      onClick={() => {
        props.onConnectEmail?.();
        connectMailbox();
      }}
    >
      {t('crm.privacyConnectEmail')}
    </Button>
  );
}

function LegacyEmailPrivacySettings(props: {
  onOptIn?: () => void;
  /** Sharing stopped; `returnFocus` is where focus goes after what follows. */
  onStopped?: (
    linkId: string | null | undefined,
    returnFocus: () => HTMLElement | undefined
  ) => void;
  onConnectEmail?: () => void;
  onOpenThread?: () => void;
  onOpenCompany?: () => void;
  source: PrivacySource;
  policyUnavailable?: boolean;
}) {
  const threadExclusions = useFeatureFlag(enableCrmThreadExclusions);
  const source = props.source;
  const settings = () =>
    source.query.isSuccess ? source.query.data : undefined;
  const [stopping, setStopping] = createSignal(false);
  let consentButton: HTMLButtonElement | undefined;
  const rowDescription = () => {
    if (stopping()) return t('crm.privacyStoppingStatus');
    return settings()?.enabled ? t('crm.privacyOn') : t('crm.privacyOff');
  };
  const buttonLabel = () => {
    if (stopping()) return t('crm.privacyStopping');
    return settings()?.enabled ? t('crm.privacyStop') : t('crm.privacyShare');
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
      <SettingsSection
        title={t('crm.privacyContributionTitle')}
        description={
          settings()?.enabled || stopping()
            ? t('crm.privacyStopDescription')
            : t('crm.privacyConsentDescription')
        }
      >
        <SettingsCard class="@container">
          <SettingsRow
            label={
              <span class="wrap-anywhere">
                {settings()?.mailboxEmail ?? t('crm.privacyConnect')}
              </span>
            }
            description={rowDescription()}
            stackOnNarrow
          >
            <div class="flex flex-wrap gap-2 @[460px]:justify-end">
              <Show
                when={
                  !settings()?.enabled &&
                  !stopping() &&
                  !settings()?.mailboxLinkId
                }
              >
                <ConnectEmailButton onConnectEmail={props.onConnectEmail} />
              </Show>
              <Button
                ref={consentButton}
                variant={
                  settings()?.enabled || stopping() ? 'secondary' : 'primary'
                }
                size="sm"
                disabled={
                  (!settings()?.enabled &&
                    (!settings()?.mailboxLinkId || props.policyUnavailable)) ||
                  source.update.isPending ||
                  stopping()
                }
                onClick={() => {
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
                          : props.onStopped?.(linkId, () => consentButton),
                    }
                  );
                }}
              >
                {buttonLabel()}
              </Button>
            </div>
          </SettingsRow>
        </SettingsCard>
      </SettingsSection>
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
  /** Sharing stopped from this mailbox; `returnFocus` is where focus goes after what follows. */
  onStopped?: (
    linkId: string | null | undefined,
    returnFocus: () => HTMLElement | undefined
  ) => void;
  /** Called before the add-inbox flow opens, so a host dialog can step aside. */
  onConnectEmail?: () => void;
  onOpenThread?: () => void;
  /** Called before an archived company opens, so a host dialog can step aside. */
  onOpenCompany?: () => void;
  renderOverview?: (content: JSX.Element) => JSX.Element;
};

function SelectiveEmailPrivacy(
  props: PrivacySettingsProps & {
    source: PrivacySource;
    policySource: EmailPolicySource;
    /** What only the stopped mailbox added is being counted. */
    checking: boolean;
    /** The stopped page closed: its question is no longer asked. */
    onLeftStopped: () => void;
  }
) {
  const exclusions = useFeatureFlag(enableCrmThreadExclusions);
  const flag = useFeatureFlag(enableCrmSelectiveEmailContribution);
  const [page, setPage] = createSignal<EmailPolicyPage>('overview');
  let stoppedBack: HTMLButtonElement | undefined;
  const settings = createEmailPolicySettings(
    props.policySource,
    () => !!flag().enabled,
    () => page() === 'preview'
  );
  usePending(
    'crm.email_policy.history',
    () => !settings.state.historyLoaded && !settings.state.historyError
  );
  const policy = settings.policy;
  const mode = settings.mode;
  const mailbox = () => policy()?.mailbox_email;
  // Opt-in keys on the linked mailbox, so Connect email does too.
  const needsMailbox = () =>
    !settings.state.stopping && !policy()?.enabled && !policy()?.link_id;
  const showHeaderHistory = () =>
    mode() !== 'selected' &&
    (settings.state.history.length > 0 || Boolean(settings.state.historyError));
  const leaveStopped = () => {
    if (page() === 'stopped') props.onLeftStopped();
  };
  onCleanup(leaveStopped);
  const go = (next: EmailPolicyPage) => {
    if (settings.state.busy) return;
    if (next === 'all' && mode() === 'all') return;
    if (next !== 'stopped') leaveStopped();
    if (next === 'editor' || next === 'preview' || next === 'all')
      settings.beginEdit();
    setPage(next);
    if (next === 'preview') fireAndForget(settings.inspectPreview(), 'crm');
    if (next === 'current') fireAndForget(settings.inspectCurrent(), 'crm');
    if (next === 'history' || next === 'overview')
      fireAndForget(settings.loadHistory(), 'crm');
  };
  onMount(() => fireAndForget(settings.loadHistory(), 'crm'));
  const stop = () => {
    const linkId = policy()?.link_id;
    if (!settings.beginStop()) return;
    props.source.update.mutate(
      { action: 'set_consent', enabled: false },
      {
        onError: () => settings.endStop(false),
        onSuccess: () => {
          settings.endStop(true);
          setPage('stopped');
          props.onStopped?.(linkId, () => stoppedBack);
        },
      }
    );
  };
  const attribution = () =>
    settings.state.history.find(
      (event) =>
        event.entry.next_revision === policy()?.revision &&
        event.entry.action === 'rules_activated'
    );
  const contributionDescription = () => {
    if (settings.state.stopping) {
      return mailbox()
        ? t('crm.policyStopping')
        : t('crm.privacyStoppingStatus');
    }
    if (mode() === 'off') {
      return mailbox() ? t('crm.policyOff') : t('crm.privacyOff');
    }
    if (mode() === 'selected') return t('crm.policySelected');
    return t('crm.policyAll');
  };
  const overview = () => (
    <>
      <EmailPolicyNotices settings={settings} onInspect={() => go('current')} />
      <SettingsSection
        title={t('crm.privacyContributionTitle')}
        description={
          mode() !== 'off'
            ? t('crm.privacyStopDescription')
            : t('crm.privacyReviewBlacklists')
        }
      >
        <SettingsCard class="@container">
          <SettingsRow
            label={
              <span class="wrap-anywhere">
                {mailbox() ?? t('crm.privacyConnect')}
              </span>
            }
            description={contributionDescription()}
            stackOnNarrow
          >
            <div class="flex flex-wrap gap-2 @[460px]:justify-end">
              <Show when={needsMailbox()}>
                <ConnectEmailButton onConnectEmail={props.onConnectEmail} />
              </Show>
              <Show when={settings.canAuthor()}>
                <Button
                  variant={
                    mode() === 'off' && !needsMailbox()
                      ? 'primary'
                      : 'secondary'
                  }
                  size="sm"
                  disabled={settings.state.busy}
                  onClick={() => go('mode')}
                >
                  {t('crm.policyChange')}
                </Button>
              </Show>
              <Show when={mode() !== 'off'}>
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={
                    props.source.update.isPending || settings.state.busy
                  }
                  onClick={stop}
                >
                  {settings.state.stopping
                    ? t('crm.privacyStopping')
                    : t('crm.privacyStop')}
                </Button>
              </Show>
              <Show when={showHeaderHistory()}>
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={settings.state.busy}
                  onClick={() => go('history')}
                >
                  {t('crm.policyHistory')}
                </Button>
              </Show>
            </div>
          </SettingsRow>
        </SettingsCard>
      </SettingsSection>
      <Show when={mode() === 'selected'}>
        <SettingsSection
          title={t('crm.policyRules')}
          description={t('crm.policyRuleDescription')}
          actions={
            <Show when={settings.canAuthor()}>
              <Button
                variant="secondary"
                size="sm"
                disabled={settings.state.busy}
                onClick={() => go('editor')}
              >
                {t('crm.policyEdit')}
              </Button>
            </Show>
          }
        >
          <Show
            when={policy()?.rules}
            fallback={
              <p class="text-sm text-ink-muted">{t('crm.policyEmpty')}</p>
            }
          >
            {(rules) => (
              <EmailPolicyRules
                rules={rules()}
                createName={settings.createRuleName}
              />
            )}
          </Show>
          <Show when={!settings.canAuthor()}>
            <p class="text-sm text-ink-muted">{t('crm.policyGateOff')}</p>
          </Show>
          <div class="flex flex-wrap items-center justify-between gap-2 pt-1">
            <Show when={attribution()}>
              {(event) => (
                <p class="text-xs text-ink-muted">
                  {t('crm.policyUpdated', {
                    actor: policyActor(event().entry.actor_kind),
                    time: policyTime(event().created_at),
                  })}
                </p>
              )}
            </Show>
            <div class="flex gap-2">
              <Button
                variant="ghost"
                size="sm"
                disabled={settings.state.busy}
                onClick={() => go('history')}
              >
                {t('crm.policyHistory')}
              </Button>
              <Show when={settings.canAuthor()}>
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={settings.state.busy || !policy()?.token}
                  onClick={() => go('preview')}
                >
                  {t('crm.policyPreview')}
                </Button>
              </Show>
            </div>
          </div>
        </SettingsSection>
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
    <Show
      when={page() === 'overview'}
      fallback={
        <EmailPolicyPages
          settings={settings}
          page={page()}
          go={go}
          stop={stop}
          stoppedBack={(element) => {
            stoppedBack = element;
          }}
          checking={props.checking}
        />
      }
    >
      {props.renderOverview ? props.renderOverview(overview()) : overview()}
    </Show>
  );
}

export function CrmEmailPrivacySettings(props: PrivacySettingsProps) {
  const flag = useFeatureFlag(enableCrmSelectiveEmailContribution);
  const context = useCrmContext();
  const source = context.createEmailPrivacy();
  const policySource = context.createEmailPolicy();
  usePending('crm.email_policy.load', () => policySource.query.isLoading);
  const policy = () =>
    policySource.query.isPending ? undefined : policySource.query.data;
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
  const removal = context.createMailboxRemoval();
  const prompt = createRemovalPrompt(
    removal,
    removalNotices(context.feedback, 'own')
  );
  let removalOpener: (() => HTMLElement | undefined) | undefined;
  const offerRemoval = (
    linkId: string | null | undefined,
    returnFocus: () => HTMLElement | undefined
  ) => {
    if (!linkId) return;
    removalOpener = returnFocus;
    fireAndForget(prompt.offer(linkId), 'crm');
  };
  return (
    <>
      <RemovalConfirmDialog
        audience="own"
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
              <Button
                variant="ghost"
                onClick={() =>
                  fireAndForget(policySource.query.refetch(), 'crm')
                }
              >
                {t('crm.privacyRetry')}
              </Button>
              {legacy()}
            </>
          )}
        </Match>
        <Match when={!flag().enabled && policy()?.mode !== 'selected'}>
          {renderOverview(legacy())}
        </Match>
        <Match when={policySource.scope()}>
          {(scope) => (
            <Show when={scope()} keyed>
              {(_scope) => (
                <SelectiveEmailPrivacy
                  {...props}
                  onStopped={offerRemoval}
                  checking={prompt.state.phase === 'checking'}
                  onLeftStopped={() => {
                    if (prompt.state.phase === 'checking') prompt.dismiss();
                  }}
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
  const enabled = createMemo(() => props.enabled);
  const [open, setOpen] = createSignal(false);
  const source = createMemo(() => {
    if (!enabled()) return undefined;
    onCleanup(() => setOpen(false));
    return untrack(() => context.createEmailPrivacy());
  });
  const shown = () => {
    const query = source()?.query;
    return !!query?.isSuccess && !query.data?.enabled;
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
          <CrmEmailPrivacyDialog open={open()} onOpenChange={setOpen} />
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
