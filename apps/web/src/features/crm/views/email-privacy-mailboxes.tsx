import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { For, Show } from 'solid-js';
import {
  SettingsCard,
  SettingsRow,
  SettingsSection,
} from '../../settings/primitives';
import {
  EmailPolicyRules,
  policyActor,
  policyTime,
} from '../components/email-policy-rules';
import { useCrmContext } from '../context/crm-context';
import {
  type EmailPrivacy,
  type EmailPrivacyMailbox,
  rulesKeepSharingOff,
  type SharedInboxPrivacy,
} from '../core/email-privacy';
import type { EmailPolicySettings } from '../primitives/email-policy-settings';
import type { EmailPolicyPage } from './email-policy-pages';

/**
 * Opens the app's add-inbox flow. Connecting a mailbox never opts it in; the
 * member shares it separately afterwards.
 */
export function ConnectEmailButton(props: { onConnectEmail?: () => void }) {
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

export function mailboxStatusText(
  mailbox: Pick<EmailPrivacyMailbox | SharedInboxPrivacy, 'enabled' | 'mode'>,
  selective: boolean
) {
  if (!mailbox.enabled) {
    return selective ? t('crm.policyOffMailbox') : t('crm.privacyOff');
  }
  if (mailbox.mode === 'selected') return t('crm.policySelectedMailbox');
  return selective ? t('crm.policyAllMailbox') : t('crm.privacyOn');
}

export function SharedInboxesSection(props: {
  inboxes: SharedInboxPrivacy[];
  selective: boolean;
  canAuthor: boolean;
  busy: boolean;
  /** The shared inbox whose stop is in flight. */
  stoppingLinkId?: string;
  policyUnavailable?: boolean;
  onToggleConsent?: (
    inbox: SharedInboxPrivacy,
    returnFocus: () => HTMLElement | undefined
  ) => void;
  onChange?: (linkId: string) => void;
  onStop?: (linkId: string) => void;
}) {
  return (
    <Show when={props.inboxes.length > 0}>
      <SettingsSection title={t('crm.sharedInboxesTitle')}>
        <SettingsCard class="@container">
          <For each={props.inboxes}>
            {(inbox) => {
              let actionButton: HTMLButtonElement | undefined;
              const stopping = () => props.stoppingLinkId === inbox.linkId;
              const enabled = () => inbox.enabled || stopping();
              const keptOff = () =>
                inbox.canManage &&
                !stopping() &&
                !props.policyUnavailable &&
                rulesKeepSharingOff(inbox, props.canAuthor);
              const canOpenPolicy = () =>
                inbox.canManage &&
                (props.canAuthor || (enabled() && inbox.mode === 'selected'));
              const canShareLegacy = () =>
                !props.canAuthor && !enabled() && inbox.canManage && !keptOff();
              const hasControls = () =>
                stopping() ||
                (props.selective
                  ? canOpenPolicy() ||
                    canShareLegacy() ||
                    (inbox.enabled && inbox.canStop)
                  : (!inbox.enabled && inbox.canManage && !keptOff()) ||
                    (inbox.enabled && inbox.canStop));
              return (
                <SettingsRow
                  label={
                    <span class="wrap-anywhere">{inbox.emailAddress}</span>
                  }
                  description={
                    stopping()
                      ? t('crm.privacyStoppingStatus')
                      : keptOff()
                        ? t('crm.policyOffRulesKept')
                        : mailboxStatusText(inbox, props.selective)
                  }
                  stackOnNarrow
                >
                  <Show when={hasControls()}>
                    <div class="flex flex-wrap gap-2 @[460px]:justify-end">
                      <Show
                        when={props.selective}
                        fallback={
                          <Button
                            ref={actionButton}
                            variant={enabled() ? 'secondary' : 'primary'}
                            size="sm"
                            aria-label={
                              enabled()
                                ? t('crm.privacyStopMailboxLabel', {
                                    mailbox: inbox.emailAddress,
                                  })
                                : t('crm.privacyShareMailboxLabel', {
                                    mailbox: inbox.emailAddress,
                                  })
                            }
                            disabled={
                              (!inbox.enabled && props.policyUnavailable) ||
                              props.busy
                            }
                            onClick={() =>
                              props.onToggleConsent?.(inbox, () => actionButton)
                            }
                          >
                            {stopping()
                              ? t('crm.privacyStopping')
                              : inbox.enabled
                                ? t('crm.privacyStopMailbox')
                                : t('crm.privacyShareMailbox')}
                          </Button>
                        }
                      >
                        <Show when={canShareLegacy()}>
                          <Button
                            ref={actionButton}
                            variant="primary"
                            size="sm"
                            aria-label={t('crm.privacyShareMailboxLabel', {
                              mailbox: inbox.emailAddress,
                            })}
                            disabled={props.busy}
                            onClick={() =>
                              props.onToggleConsent?.(inbox, () => actionButton)
                            }
                          >
                            {t('crm.privacyShareMailbox')}
                          </Button>
                        </Show>
                        <Show when={canOpenPolicy()}>
                          <Button
                            variant="secondary"
                            size="sm"
                            aria-label={
                              props.canAuthor
                                ? t('crm.privacyChangeMailboxLabel', {
                                    mailbox: inbox.emailAddress,
                                  })
                                : t('crm.privacyViewRulesMailboxLabel', {
                                    mailbox: inbox.emailAddress,
                                  })
                            }
                            disabled={props.busy}
                            onClick={() => props.onChange?.(inbox.linkId)}
                          >
                            {props.canAuthor
                              ? t('crm.policyChange')
                              : t('crm.policyViewRules')}
                          </Button>
                        </Show>
                        <Show
                          when={(inbox.enabled && inbox.canStop) || stopping()}
                        >
                          <Button
                            variant="secondary"
                            size="sm"
                            aria-label={t('crm.privacyStopMailboxLabel', {
                              mailbox: inbox.emailAddress,
                            })}
                            disabled={props.busy}
                            onClick={() => props.onStop?.(inbox.linkId)}
                          >
                            {stopping()
                              ? t('crm.privacyStopping')
                              : t('crm.privacyStopMailbox')}
                          </Button>
                        </Show>
                      </Show>
                    </div>
                  </Show>
                </SettingsRow>
              );
            }}
          </For>
        </SettingsCard>
      </SettingsSection>
    </Show>
  );
}

export function LegacyContributionSection(props: {
  settings: EmailPrivacy | undefined;
  multiInbox: boolean;
  anyEnabled: boolean;
  /** The primary mailbox's stop is in flight. */
  stopping: boolean;
  /** The mailbox whose stop is in flight. */
  stoppingLinkId?: string;
  busy: boolean;
  policyUnavailable?: boolean;
  onConnectEmail?: () => void;
  onTogglePrimary: (returnFocus: () => HTMLElement | undefined) => void;
  onToggleMailbox: (
    linkId: string,
    currentlyEnabled: boolean,
    returnFocus: () => HTMLElement | undefined
  ) => void;
}) {
  let consentButton: HTMLButtonElement | undefined;
  return (
    <SettingsSection
      title={t('crm.privacyContributionTitle')}
      description={
        props.anyEnabled || props.stopping || props.stoppingLinkId
          ? t('crm.privacyStopDescription')
          : t('crm.privacyConsentDescription')
      }
    >
      <SettingsCard class="@container">
        <Show
          when={props.multiInbox}
          fallback={
            <SettingsRow
              label={
                <span class="wrap-anywhere">
                  {props.settings?.mailboxEmail ?? t('crm.privacyConnect')}
                </span>
              }
              description={
                props.stopping
                  ? t('crm.privacyStoppingStatus')
                  : props.settings?.enabled
                    ? t('crm.privacyOn')
                    : t('crm.privacyOff')
              }
              stackOnNarrow
            >
              <div class="flex flex-wrap gap-2 @[460px]:justify-end">
                <Show
                  when={
                    !props.settings?.enabled &&
                    !props.stopping &&
                    !props.settings?.mailboxLinkId
                  }
                >
                  <ConnectEmailButton onConnectEmail={props.onConnectEmail} />
                </Show>
                <Button
                  ref={consentButton}
                  variant={
                    props.settings?.enabled || props.stopping
                      ? 'secondary'
                      : 'primary'
                  }
                  size="sm"
                  disabled={
                    (!props.settings?.enabled &&
                      (!props.settings?.mailboxLinkId ||
                        props.policyUnavailable)) ||
                    props.busy ||
                    props.stopping
                  }
                  onClick={() => props.onTogglePrimary(() => consentButton)}
                >
                  {props.stopping
                    ? t('crm.privacyStopping')
                    : props.settings?.enabled
                      ? t('crm.privacyStop')
                      : t('crm.privacyShare')}
                </Button>
              </div>
            </SettingsRow>
          }
        >
          <For
            each={props.settings?.mailboxes}
            fallback={
              <SettingsRow
                label={
                  <span class="wrap-anywhere">{t('crm.privacyConnect')}</span>
                }
                description={t('crm.privacyOff')}
                stackOnNarrow
              >
                <div class="flex flex-wrap gap-2 @[460px]:justify-end">
                  <ConnectEmailButton onConnectEmail={props.onConnectEmail} />
                </div>
              </SettingsRow>
            }
          >
            {(mailbox) => {
              let rowButton: HTMLButtonElement | undefined;
              const stopping = () => props.stoppingLinkId === mailbox.linkId;
              const keptOff = () =>
                mailbox.canEnable &&
                !stopping() &&
                !props.policyUnavailable &&
                rulesKeepSharingOff(mailbox, false);
              return (
                <SettingsRow
                  label={
                    <span class="wrap-anywhere">{mailbox.emailAddress}</span>
                  }
                  description={
                    stopping()
                      ? t('crm.privacyStoppingStatus')
                      : keptOff()
                        ? t('crm.policyOffRulesKept')
                        : mailboxStatusText(mailbox, false)
                  }
                  stackOnNarrow
                >
                  <Show when={!keptOff()}>
                    <div class="flex flex-wrap gap-2 @[460px]:justify-end">
                      <Button
                        ref={rowButton}
                        variant={mailbox.enabled ? 'secondary' : 'primary'}
                        size="sm"
                        aria-label={
                          mailbox.enabled
                            ? t('crm.privacyStopMailboxLabel', {
                                mailbox: mailbox.emailAddress,
                              })
                            : t('crm.privacyShareMailboxLabel', {
                                mailbox: mailbox.emailAddress,
                              })
                        }
                        disabled={
                          (!mailbox.enabled &&
                            (!mailbox.canEnable || props.policyUnavailable)) ||
                          props.busy ||
                          !!props.stoppingLinkId
                        }
                        onClick={() =>
                          props.onToggleMailbox(
                            mailbox.linkId,
                            mailbox.enabled,
                            () => rowButton
                          )
                        }
                      >
                        {stopping()
                          ? t('crm.privacyStopping')
                          : mailbox.enabled
                            ? t('crm.privacyStopMailbox')
                            : t('crm.privacyShareMailbox')}
                      </Button>
                    </div>
                  </Show>
                </SettingsRow>
              );
            }}
          </For>
        </Show>
      </SettingsCard>
    </SettingsSection>
  );
}

export function SelectiveContributionSection(props: {
  settings: EmailPolicySettings;
  privacySettings: EmailPrivacy | undefined;
  multiInbox: boolean;
  anyEnabled: boolean;
  updatePending: boolean;
  onConnectEmail?: () => void;
  onShareAll: (linkId: string) => void;
  onOpenPrimaryMode: () => void;
  onOpenHistory: () => void;
  onStopPrimary: () => void;
  onSelectMailbox: (linkId: string, next: EmailPolicyPage) => void;
  onStopMailbox: (linkId: string) => void;
}) {
  const policy = () => props.settings.policy();
  const mode = props.settings.mode;
  const mailbox = () => policy()?.mailbox_email;
  // Opt-in keys on the linked mailbox, so Connect email does too.
  const needsMailbox = () =>
    !props.settings.state.stopping && !policy()?.enabled && !policy()?.link_id;
  const showHeaderHistory = () =>
    mode() !== 'selected' &&
    (props.settings.state.history.length > 0 ||
      Boolean(props.settings.state.historyError));
  const busy = () => props.updatePending || props.settings.state.busy;
  const stoppingPrimary = () =>
    props.settings.state.stopping &&
    (props.settings.state.stoppingLinkId ?? null) ===
      (policy()?.link_id ?? null);
  const primaryKeptOff = () => {
    const current = policy();
    return (
      !!current?.link_id &&
      !stoppingPrimary() &&
      rulesKeepSharingOff(current, props.settings.canAuthor())
    );
  };
  const primaryDescription = () => {
    if (stoppingPrimary()) {
      return mailbox()
        ? t('crm.policyStopping')
        : t('crm.privacyStoppingStatus');
    }
    if (primaryKeptOff()) return t('crm.policyOffRulesKept');
    if (mode() === 'off') {
      return mailbox() ? t('crm.policyOff') : t('crm.privacyOff');
    }
    if (mode() === 'selected') return t('crm.policySelected');
    return t('crm.policyAll');
  };
  return (
    <SettingsSection
      title={t('crm.privacyContributionTitle')}
      description={
        props.anyEnabled || props.settings.state.stopping
          ? t('crm.privacyStopDescription')
          : t('crm.privacyReviewBlacklists')
      }
    >
      <SettingsCard class="@container">
        <Show
          when={props.multiInbox}
          fallback={
            <SettingsRow
              label={
                <span class="wrap-anywhere">
                  {mailbox() ?? t('crm.privacyConnect')}
                </span>
              }
              description={primaryDescription()}
              stackOnNarrow
            >
              <div class="flex flex-wrap gap-2 @[460px]:justify-end">
                <Show when={needsMailbox()}>
                  <ConnectEmailButton onConnectEmail={props.onConnectEmail} />
                </Show>
                <Show
                  when={
                    !primaryKeptOff() &&
                    !props.settings.canAuthor() &&
                    !policy()?.enabled &&
                    policy()?.link_id
                  }
                >
                  {(linkId) => (
                    <Button
                      variant="primary"
                      size="sm"
                      disabled={busy()}
                      onClick={() => props.onShareAll(linkId())}
                    >
                      {t('crm.privacyShare')}
                    </Button>
                  )}
                </Show>
                <Show when={props.settings.canAuthor()}>
                  <Button
                    variant={
                      mode() === 'off' && !needsMailbox()
                        ? 'primary'
                        : 'secondary'
                    }
                    size="sm"
                    disabled={props.settings.state.busy}
                    onClick={props.onOpenPrimaryMode}
                  >
                    {t('crm.policyChange')}
                  </Button>
                </Show>
                <Show when={mode() !== 'off'}>
                  <Button
                    variant="secondary"
                    size="sm"
                    disabled={busy()}
                    onClick={props.onStopPrimary}
                  >
                    {stoppingPrimary()
                      ? t('crm.privacyStopping')
                      : t('crm.privacyStop')}
                  </Button>
                </Show>
                <Show when={showHeaderHistory()}>
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={props.settings.state.busy}
                    onClick={props.onOpenHistory}
                  >
                    {t('crm.policyHistory')}
                  </Button>
                </Show>
              </div>
            </SettingsRow>
          }
        >
          <For
            each={props.privacySettings?.mailboxes}
            fallback={
              <SettingsRow
                label={
                  <span class="wrap-anywhere">{t('crm.privacyConnect')}</span>
                }
                description={t('crm.policyOffMailbox')}
                stackOnNarrow
              >
                <div class="flex flex-wrap gap-2 @[460px]:justify-end">
                  <ConnectEmailButton onConnectEmail={props.onConnectEmail} />
                </div>
              </SettingsRow>
            }
          >
            {(item) => {
              const canAuthorItem = () =>
                props.settings.canAuthor() && item.canEnable;
              const stopping = () =>
                props.settings.state.stoppingLinkId === item.linkId;
              const keptOff = () =>
                item.canEnable &&
                !stopping() &&
                rulesKeepSharingOff(item, props.settings.canAuthor());
              return (
                <SettingsRow
                  label={<span class="wrap-anywhere">{item.emailAddress}</span>}
                  description={
                    stopping()
                      ? t('crm.privacyStoppingStatus')
                      : keptOff()
                        ? t('crm.policyOffRulesKept')
                        : mailboxStatusText(item, true)
                  }
                  stackOnNarrow
                >
                  <div class="flex flex-wrap gap-2 @[460px]:justify-end">
                    <Show
                      when={
                        !props.settings.canAuthor() &&
                        !item.enabled &&
                        !stopping() &&
                        item.canEnable &&
                        !keptOff()
                      }
                    >
                      <Button
                        variant="primary"
                        size="sm"
                        aria-label={t('crm.privacyShareMailboxLabel', {
                          mailbox: item.emailAddress,
                        })}
                        disabled={busy()}
                        onClick={() => props.onShareAll(item.linkId)}
                      >
                        {t('crm.privacyShareMailbox')}
                      </Button>
                    </Show>
                    <Show
                      when={
                        canAuthorItem() ||
                        ((item.enabled || stopping()) &&
                          item.mode === 'selected')
                      }
                    >
                      <Button
                        variant="secondary"
                        size="sm"
                        aria-label={
                          canAuthorItem()
                            ? t('crm.privacyChangeMailboxLabel', {
                                mailbox: item.emailAddress,
                              })
                            : t('crm.privacyViewRulesMailboxLabel', {
                                mailbox: item.emailAddress,
                              })
                        }
                        disabled={props.settings.state.busy}
                        onClick={() =>
                          props.onSelectMailbox(item.linkId, 'mode')
                        }
                      >
                        {canAuthorItem()
                          ? t('crm.policyChange')
                          : t('crm.policyViewRules')}
                      </Button>
                    </Show>
                    <Show when={item.enabled || stopping()}>
                      <Button
                        variant="secondary"
                        size="sm"
                        aria-label={t('crm.privacyStopMailboxLabel', {
                          mailbox: item.emailAddress,
                        })}
                        disabled={busy()}
                        onClick={() => props.onStopMailbox(item.linkId)}
                      >
                        {stopping()
                          ? t('crm.privacyStopping')
                          : t('crm.privacyStopMailbox')}
                      </Button>
                    </Show>
                  </div>
                </SettingsRow>
              );
            }}
          </For>
        </Show>
      </SettingsCard>
    </SettingsSection>
  );
}

export function SelectiveOverviewRulesSection(props: {
  settings: EmailPolicySettings;
  onGo: (next: EmailPolicyPage) => void;
  /** Opens the picker on the saved rules. */
  onEdit: () => void;
}) {
  const policy = () => props.settings.policy();
  const attribution = () =>
    props.settings.state.history.find(
      (event) =>
        event.entry.next_revision === policy()?.revision &&
        event.entry.action === 'rules_activated'
    );
  return (
    <Show when={props.settings.mode() === 'selected'}>
      <SettingsSection
        title={t('crm.policyRules')}
        description={t('crm.shareRuleDescription')}
        actions={
          <Show when={props.settings.canAuthor()}>
            <Button
              variant="secondary"
              size="sm"
              disabled={props.settings.state.busy}
              onClick={() => props.onEdit()}
            >
              {t('crm.shareEditRules')}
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
              createName={props.settings.createRuleName}
            />
          )}
        </Show>
        <Show when={!props.settings.canAuthor()}>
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
            <Show when={props.settings.canAuthor()}>
              <Button
                variant="ghost"
                size="sm"
                disabled={props.settings.state.busy}
                onClick={() => props.onGo('editor')}
              >
                {t('crm.policyEdit')}
              </Button>
            </Show>
            <Button
              variant="ghost"
              size="sm"
              disabled={props.settings.state.busy}
              onClick={() => props.onGo('history')}
            >
              {t('crm.policyHistory')}
            </Button>
            <Show when={props.settings.canAuthor()}>
              <Button
                variant="secondary"
                size="sm"
                disabled={props.settings.state.busy || !policy()?.token}
                onClick={() => props.onGo('preview')}
              >
                {t('crm.policyPreview')}
              </Button>
            </Show>
          </div>
        </div>
      </SettingsSection>
    </Show>
  );
}
