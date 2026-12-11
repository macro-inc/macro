import { parseEmailThreadOrder } from '@app/features/email-thread/core/thread-window';
import {
  emailThreadOrder,
  setEmailThreadOrder,
} from '@app/features/email-thread/primitives/thread-order';
import { EmailRowStylePreview } from '@app/features/email-view/components/EmailRowStylePreview';
import {
  chosenEmailRowStyle,
  setEmailRowStyle,
} from '@app/features/email-view/primitives/email-row-style';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import {
  markEmailReadOnOpen,
  setMarkEmailReadOnOpen,
} from '@app/preferences/email-read-on-open';
import { useHasPaidAccess } from '@core/auth/license';
import {
  currentModelId,
  FREE_DEFAULT_MODEL,
  MODEL_PRETTYNAME,
  PAID_MODELS,
} from '@core/component/AI/constant/model';
import { toast } from '@core/component/Toast/Toast';
import {
  enableEmailDraftReply,
  enableEmailFocus,
} from '@core/constant/featureFlags';
import { useSettingsState } from '@core/constant/SettingsState';
import { useSettingsTabAvailable } from '@core/constant/settingsTabsConfig';
import { useUserId } from '@core/context/user';
import { useEmailLinks } from '@core/email-link';
import { isMobile } from '@core/mobile/isMobile';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  useDraftReplySettingsQuery,
  useSaveDraftReplySettingsMutation,
} from '@queries/email/draft-reply';
import { useMailAccountsQuery } from '@queries/email/mail-accounts';
import { useUpdateEmailSettingsMutation } from '@queries/email/settings';
import { queryReadyGate } from '@queries/gate';
import type {
  DraftReplySettings,
  Link as EmailLink,
} from '@service-email/generated/schemas';
import { Button, Tabs, ToggleSwitch } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { createMemo, For, Show, Suspense } from 'solid-js';
import { SettingsSelect } from './components/settings-select';
import { SettingsRowsSkeleton } from './components/settings-skeletons';
import { signatureAliases } from './core/signature-aliases';
import { EmailCard } from './Email';
import {
  SettingsCard,
  SettingsPage,
  SettingsRow,
  SettingsSection,
} from './primitives';
import { SignatureSection } from './SignatureSection';

/**
 * `displayOptions` shows the Mail row style; the phone settings sheet leaves
 * it out because phones always show Minimalist rows. Thread order shows on
 * every device.
 */
export function EmailSettings(props: { displayOptions: boolean }) {
  const { openSettings } = useSettingsState();
  const isAvailable = useSettingsTabAvailable();
  return (
    <SettingsPage
      title="Email"
      description="Manage your inboxes and the signature you send with each account."
    >
      <SettingsSection
        title="Accounts"
        description="Connect email accounts and manage their sync with Macro."
      >
        <Suspense
          fallback={
            <SettingsRowsSkeleton
              label="Loading accounts"
              count={2}
              leading="icon"
            />
          }
        >
          <EmailCard />
        </Suspense>
      </SettingsSection>
      <SettingsSection
        title={t('settingsEmail.displayOptions')}
        target="Display options"
        description={t('settingsEmail.displayOptionsDescription')}
      >
        <EmailDisplayOptions rowStyle={props.displayOptions} />
      </SettingsSection>
      <SettingsSection title={t('settingsEmail.behavior')} target="Behavior">
        <EmailBehaviorOptions />
      </SettingsSection>
      <SettingsSection
        title="Signatures"
        description={
          isMobile()
            ? 'Update your signatures on desktop.'
            : 'Create a signature for each email address and preview it before sending.'
        }
      >
        <Suspense fallback={<SignatureSkeleton />}>
          <EmailSignatures />
        </Suspense>
      </SettingsSection>
      <SettingsSection
        title="Read receipts"
        description="See when recipients open messages you send."
      >
        <Suspense
          fallback={
            <SettingsRowsSkeleton
              label="Loading accounts"
              count={2}
              leading="icon"
            />
          }
        >
          <EmailReadReceipts />
        </Suspense>
      </SettingsSection>
      <Show when={isAvailable('Notifications') || isAvailable('Calendar')}>
        <SettingsSection title="Related settings">
          <SettingsCard>
            <Show when={isAvailable('Notifications')}>
              <SettingsRow
                stackOnNarrow
                label="Email notifications"
                description="Choose your email alerts and digest delivery."
              >
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => openSettings('Notifications')}
                >
                  Manage notifications
                </Button>
              </SettingsRow>
            </Show>
            <Show when={isAvailable('Calendar')}>
              <SettingsRow
                stackOnNarrow
                label="Calendars"
                description="Manage the calendars connected to your email accounts."
              >
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => openSettings('Calendar')}
                >
                  Manage calendars
                </Button>
              </SettingsRow>
            </Show>
          </SettingsCard>
        </SettingsSection>
      </Show>
    </SettingsPage>
  );
}

/**
 * Display options: the Row style control and its live sample, where rows
 * can change style, and the order threads list their messages in.
 */
function EmailDisplayOptions(props: { rowStyle: boolean }) {
  return (
    <SettingsCard>
      <Show when={props.rowStyle}>
        <EmailRowStyleOption />
      </Show>
      <SettingsRow stackOnNarrow label={t('settingsEmail.threadOrder')}>
        <SettingsSelect
          label={t('settingsEmail.threadOrder')}
          class="w-full @[460px]:w-auto @[460px]:min-w-48"
          options={[
            { id: 'oldest', name: t('settingsEmail.oldestFirst') },
            { id: 'newest', name: t('settingsEmail.recentFirst') },
          ]}
          value={emailThreadOrder()}
          onChange={(id) => setEmailThreadOrder(parseEmailThreadOrder(id))}
        />
      </SettingsRow>
    </SettingsCard>
  );
}

/** The Row style control and its live sample, as one card row. */
function EmailRowStyleOption() {
  return (
    <>
      {/* One card child, so the card draws no divider above the sample. */}
      <div>
        <SettingsRow stackOnNarrow label={t('settingsEmail.rowStyle')}>
          <Tabs
            aria-label={t('settingsEmail.rowStyle')}
            touch="segmented"
            size="sm"
            options={[
              { value: 'minimalist', label: t('settingsEmail.minimalist') },
              { value: 'classic', label: t('settingsEmail.classic') },
            ]}
            value={chosenEmailRowStyle()}
            onChange={setEmailRowStyle}
          />
        </SettingsRow>
        <EmailRowStylePreview
          rowStyle={chosenEmailRowStyle()}
          class="mx-4 mb-4"
        />
        <p class="sr-only">{t('settingsEmail.rowStyleDescription')}</p>
      </div>
    </>
  );
}

function EmailBehaviorOptions() {
  return (
    <SettingsCard>
      <SettingsRow label={t('settingsEmail.markReadOnOpen')}>
        <ToggleSwitch
          size="md"
          label={t('settingsEmail.markReadOnOpen')}
          labelClass="sr-only"
          checked={markEmailReadOnOpen()}
          onChange={setMarkEmailReadOnOpen}
        />
      </SettingsRow>
      <DraftReplySettingsRows />
    </SettingsCard>
  );
}

/** The model option that saves no model: the free model writes, unbilled. */
const FREE_MODEL_OPTION = 'free';

/**
 * Draft reply's rows: the model a click drafts with, and drafts written
 * ahead of time for Focus threads with theirs. The free plan has only the
 * free model, so it gets no model rows.
 */
function DraftReplySettingsRows() {
  const flag = useFeatureFlag(enableEmailDraftReply);
  const focus = useFeatureFlag(enableEmailFocus);
  const paid = useHasPaidAccess();
  const settings = useDraftReplySettingsQuery(() => flag().enabled);
  const save = useSaveDraftReplySettingsMutation();
  const current = () => (queryReadyGate(settings) ? settings.data : undefined);
  const modelOptions = createMemo(() => [
    { id: FREE_MODEL_OPTION, name: t('settingsEmail.freeModel') },
    ...PAID_MODELS.filter((model) => model !== FREE_DEFAULT_MODEL).map(
      (model) => ({ id: model, name: MODEL_PRETTYNAME[model] })
    ),
  ]);
  // A retired choice shows its replacement, which is what drafts run on.
  const shownModel = (model: string | null | undefined) => {
    const current = model ? currentModelId(model) : undefined;
    return current && modelOptions().some((option) => option.id === current)
      ? current
      : FREE_MODEL_OPTION;
  };
  const savedModel = (id: string) => (id === FREE_MODEL_OPTION ? null : id);
  const update = (change: Partial<DraftReplySettings>) => {
    const base = current();
    if (!base) return;
    save.mutate(
      { ...base, ...change },
      { onError: () => toast.failure(t('settingsEmail.draftSettingsFailed')) }
    );
  };

  return (
    <Show when={flag().enabled && current()}>
      {(value) => (
        <>
          <Show when={paid()}>
            <SettingsRow
              stackOnNarrow
              label={t('settingsEmail.draftReplyModel')}
            >
              <SettingsSelect
                label={t('settingsEmail.draftReplyModel')}
                class="w-full @[460px]:w-auto @[460px]:min-w-64 @[460px]:max-w-[22rem]"
                options={modelOptions()}
                value={shownModel(value().click_model)}
                onChange={(id) => update({ click_model: savedModel(id) })}
              />
            </SettingsRow>
          </Show>
          <Show when={focus().enabled}>
            <SettingsRow label={t('settingsEmail.draftFocusAhead')}>
              <ToggleSwitch
                size="md"
                label={t('settingsEmail.draftFocusAhead')}
                labelClass="sr-only"
                checked={value().ahead_enabled}
                onChange={(on) => update({ ahead_enabled: on })}
              />
            </SettingsRow>
            <Show when={paid() && value().ahead_enabled}>
              <SettingsRow
                stackOnNarrow
                label={t('settingsEmail.aheadDraftModel')}
              >
                <SettingsSelect
                  label={t('settingsEmail.aheadDraftModel')}
                  class="w-full @[460px]:w-auto @[460px]:min-w-64 @[460px]:max-w-[22rem]"
                  options={modelOptions()}
                  value={shownModel(value().ahead_model)}
                  onChange={(id) => update({ ahead_model: savedModel(id) })}
                />
              </SettingsRow>
            </Show>
          </Show>
        </>
      )}
    </Show>
  );
}

function EmailSignatures() {
  const userId = useUserId();
  const { query } = useEmailLinks();
  const links = () => (query.isSuccess ? query.data.links : []);
  // Send-as aliases come from the mail account catalog; each gets its own
  // editor under its inbox.
  const accounts = useMailAccountsQuery();
  const aliases = (link: EmailLink) =>
    signatureAliases(
      link.email_address,
      queryReadyGate(accounts)
        ? accounts.data.links.find((account) => account.id === link.id)?.sendAs
        : undefined,
      link.settings.alias_signatures
    );
  return (
    <Show
      when={!query.isError}
      fallback={
        <SettingsCard>
          <SettingsRow label="Couldn't load signatures">
            <Button
              variant="secondary"
              onClick={() => fireAndForget(query.refetch(), 'email-settings')}
            >
              Try again
            </Button>
          </SettingsRow>
        </SettingsCard>
      }
    >
      <Show when={!query.isPending} fallback={<SignatureSkeleton />}>
        <For
          each={links()}
          fallback={
            <SettingsCard>
              <SettingsRow label="Connect an email account above to add a signature." />
            </SettingsCard>
          }
        >
          {(link) => (
            <>
              <Suspense fallback={<SignatureSkeleton />}>
                <SignatureSection
                  link={link}
                  shared={link.macro_id !== userId()}
                />
              </Suspense>
              <Show when={aliases(link).length > 0}>
                <p class="ml-6 text-sm text-ink-muted touch:ml-4">
                  Aliases without a signature use the inbox's.
                </p>
              </Show>
              <For each={aliases(link)}>
                {(alias) => (
                  <Suspense fallback={<SignatureSkeleton />}>
                    <SignatureSection
                      link={link}
                      alias={alias}
                      shared={link.macro_id !== userId()}
                    />
                  </Suspense>
                )}
              </For>
            </>
          )}
        </For>
      </Show>
    </Show>
  );
}

function EmailReadReceipts() {
  const userId = useUserId();
  const { query } = useEmailLinks();
  const links = () =>
    (query.data?.links ?? []).filter((link) => link.macro_id === userId());
  return (
    <Show
      when={!query.isPending}
      fallback={
        <SettingsRowsSkeleton
          label="Loading accounts"
          count={2}
          control="toggle"
        />
      }
    >
      <Show
        when={query.data}
        fallback={
          <SettingsCard>
            <SettingsRow label="Couldn't load accounts">
              <Button
                variant="outline"
                onClick={() => fireAndForget(query.refetch(), 'email-settings')}
              >
                Try again
              </Button>
            </SettingsRow>
          </SettingsCard>
        }
      >
        <SettingsCard>
          <For
            each={links()}
            fallback={
              <SettingsRow label="Connect an email account above to use read receipts." />
            }
          >
            {(link) => <ReadReceiptsRow link={link} />}
          </For>
        </SettingsCard>
      </Show>
    </Show>
  );
}

function ReadReceiptsRow(props: { link: EmailLink }) {
  const updateSettings = useUpdateEmailSettingsMutation();
  return (
    <SettingsRow label={props.link.email_address}>
      <ToggleSwitch
        size="md"
        label={`Read receipts for ${props.link.email_address}`}
        labelClass="sr-only"
        checked={props.link.settings.read_receipts_enabled ?? true}
        disabled={updateSettings.isPending}
        onChange={(checked) =>
          updateSettings.mutate(
            {
              linkId: props.link.id,
              settings: { read_receipts_enabled: checked },
            },
            { onError: () => toast.failure('Failed to update read receipts.') }
          )
        }
      />
    </SettingsRow>
  );
}

/** A signature's account row over its editor block. */
function SignatureSkeleton() {
  return (
    <Skeleton.Root label="Loading signatures" class="flex flex-col gap-2">
      <SettingsRowsSkeleton count={1} leading="icon" control="none" />
      <Skeleton.Box radius="xl" class="h-44 w-full" />
    </Skeleton.Root>
  );
}
