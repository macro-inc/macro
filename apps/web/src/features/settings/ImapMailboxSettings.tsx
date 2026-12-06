import { t } from '@app/lib/i18n';
import { TraceFlow, useFlow, usePending } from '@app/observability/flow';
import { startUiOperation } from '@app/observability/ui-operation';
import { ExternalHelpLink } from '@core/email-link/external-help-link';
import { imapHelpUrl } from '@core/email-link/help-url';
import { isMobile } from '@core/mobile/isMobile';
import { fireAndForget } from '@core/util/fireAndForget';
import GearIcon from '@icon/system/regular/gear-six.svg';
import {
  currentQueryAccount,
  isCurrentQueryAccount,
} from '@queries/auth/account-scope';
import { Button, Dialog, Panel, TextField, Tooltip } from '@ui';
import {
  createEffect,
  createSignal,
  createUniqueId,
  For,
  Show,
} from 'solid-js';
import {
  ImapFolderRow,
  ImapServerSummary,
  ImapSettingsSkeleton,
} from './components/imap-mailbox-parts';
import {
  MAX_SENDER_NAME_LENGTH,
  outsideSync,
  senderPreview,
} from './core/imap-folder-settings';
import { createImapMailboxSettings } from './primitives/imap-mailbox-settings';

function SettingsDialog(props: {
  linkId: string;
  emailAddress: string;
  close: () => void;
  onReconnect: () => void;
}) {
  const flow = useFlow();
  const viewer = currentQueryAccount();
  const mailbox = createImapMailboxSettings(() => props.linkId);
  const foldersHeadingId = createUniqueId();
  usePending(
    'email.imap.settings.read',
    () => !mailbox.settings() && !mailbox.loadFailed()
  );
  createEffect(() => {
    if (!isCurrentQueryAccount(viewer)) props.close();
  });

  async function save(event: Event) {
    const operation = flow.span.run(() =>
      startUiOperation('email.imap.settings.save', {
        event,
        attributes: { 'email.link_id': props.linkId },
      })
    );
    const saved = await mailbox.save(operation);
    if (!isCurrentQueryAccount(viewer)) {
      operation.cancel();
      return;
    }
    if (!saved) {
      operation.finish('error');
      return;
    }
    props.close();
    operation.afterPaint();
  }

  const unsyncedCount = () =>
    mailbox.settings()?.folders.filter(outsideSync).length ?? 0;

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) props.close();
      }}
      position="center"
      class={isMobile() ? undefined : 'w-128 max-w-[calc(100vw-2rem)]'}
    >
      <Panel
        depth={2}
        class={isMobile() ? undefined : 'max-h-[85dvh] rounded-xl'}
      >
        <Panel.Header class="px-5">
          <Dialog.Title class="font-semibold">
            {t('imap.mailboxSettings')}
          </Dialog.Title>
        </Panel.Header>
        <Panel.Body scroll={!isMobile()} class="p-5">
          <div class="flex flex-col gap-4">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <Dialog.Description class="ph-no-capture min-w-0 text-sm text-ink-muted [overflow-wrap:anywhere]">
                {props.emailAddress}
              </Dialog.Description>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => {
                  props.close();
                  props.onReconnect();
                }}
              >
                {t('emailConnect.reconnect')}
              </Button>
            </div>
            <Show
              when={mailbox.settings()}
              fallback={
                <Show when={!mailbox.loadFailed()}>
                  <ImapSettingsSkeleton />
                </Show>
              }
            >
              {(settings) => (
                <>
                  <TextField
                    value={mailbox.senderName()}
                    onChange={mailbox.setSenderName}
                    disabled={mailbox.saving()}
                  >
                    <TextField.Label>{t('imap.senderName')}</TextField.Label>
                    <TextField.Input
                      class="ph-no-capture"
                      placeholder={t('imap.senderNamePlaceholder')}
                      maxLength={MAX_SENDER_NAME_LENGTH}
                      autocomplete="name"
                    />
                    <TextField.Description class="ph-no-capture text-xs text-ink-muted [overflow-wrap:anywhere]">
                      {senderPreview(mailbox.senderName(), props.emailAddress)}
                    </TextField.Description>
                  </TextField>
                  <ImapServerSummary settings={settings()} />
                  <Show when={imapHelpUrl(settings().helpUrl)}>
                    {(url) => (
                      <ExternalHelpLink
                        url={url()}
                        label={t('imap.setupInstructions', {
                          provider:
                            settings().provider ?? t('imap.mailProvider'),
                        })}
                      />
                    )}
                  </Show>
                  <section
                    aria-labelledby={foldersHeadingId}
                    class="flex flex-col gap-2"
                  >
                    <h3 id={foldersHeadingId} class="text-sm font-semibold">
                      {t('imap.folders')}
                    </h3>
                    <Show
                      when={settings().folders.length}
                      fallback={
                        <p class="text-sm text-ink-muted">
                          {t('imap.foldersPending')}
                        </p>
                      }
                    >
                      <Show when={unsyncedCount()}>
                        {(count) => (
                          <p class="text-sm text-ink-muted">
                            {t('imap.unsyncedFolders', { count: count() })}
                          </p>
                        )}
                      </Show>
                      <div class="flex flex-col divide-y divide-edge-muted">
                        <For each={settings().folders}>
                          {(folder) => (
                            <ImapFolderRow
                              folder={folder}
                              roleOverride={mailbox.roleOverride(folder.id)}
                              included={mailbox.included(folder.id)}
                              disabled={mailbox.saving()}
                              onRole={(role) =>
                                mailbox.setRole(folder.id, role)
                              }
                              onIncluded={(included) =>
                                mailbox.setIncluded(folder.id, included)
                              }
                            />
                          )}
                        </For>
                      </div>
                    </Show>
                  </section>
                </>
              )}
            </Show>
            <Show when={mailbox.error()}>
              {(key) => (
                <p role="alert" class="text-sm text-failure">
                  {t(key())}
                </p>
              )}
            </Show>
            <Show when={mailbox.readFailed()}>
              <Button
                variant="secondary"
                size="sm"
                class="self-start"
                loading={mailbox.retrying()}
                onClick={() =>
                  fireAndForget(mailbox.retry(), 'imap-read-settings')
                }
              >
                {t('emailConnect.retry')}
              </Button>
            </Show>
          </div>
        </Panel.Body>
        <Dialog.Footer class="justify-end gap-2 px-5 py-3">
          <Button variant="ghost" onClick={props.close}>
            {t('common.close')}
          </Button>
          <Button
            variant="primary"
            loading={mailbox.saving()}
            disabled={!mailbox.canSave()}
            onClick={(event) =>
              fireAndForget(save(event), 'imap-save-settings')
            }
          >
            {t('imap.saveSettings')}
          </Button>
        </Dialog.Footer>
      </Panel>
    </Dialog>
  );
}

/** Owner-only action mounted by the connected IMAP inbox row. */
export function ImapMailboxSettings(props: {
  linkId: string;
  emailAddress: string;
  onReconnect: () => void;
}) {
  const [open, setOpen] = createSignal(false);
  return (
    <>
      <Tooltip label={t('imap.mailboxSettings')}>
        <Button
          variant="secondary"
          size="icon-sm"
          onClick={() => setOpen(true)}
          aria-label={t('imap.mailboxSettingsFor', {
            email: props.emailAddress,
          })}
        >
          <GearIcon class="size-4" />
        </Button>
      </Tooltip>
      <Show when={open()}>
        <TraceFlow
          name="email.imap.settings"
          attributes={{ 'email.link_id': props.linkId }}
        >
          <SettingsDialog
            linkId={props.linkId}
            emailAddress={props.emailAddress}
            close={() => setOpen(false)}
            onReconnect={props.onReconnect}
          />
        </TraceFlow>
      </Show>
    </>
  );
}
