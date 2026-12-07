import { t } from '@app/lib/i18n';
import { isMobile } from '@core/mobile/isMobile';
import { fireAndForget } from '@core/util/fireAndForget';
import GmailIcon from '@icon/gmail-color.svg';
import OutlookIcon from '@icon/outlook-color.svg';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import EnvelopeIcon from '@icon/system/regular/envelope.svg?component-solid';
import { Telemetry } from '@macro-inc/observability';
import {
  cachedEmailConnectionProviders,
  fetchEmailConnectionProviders,
} from '@queries/auth/outlook-link';
import type { UserProvider } from '@service-email/generated/schemas/userProvider';
import {
  Button,
  Dialog,
  type DialogHandle,
  type ManagedDialogProps,
  openDialog,
  Panel,
  Skeleton,
} from '@ui';
import {
  createEffect,
  createResource,
  createSignal,
  For,
  type Owner,
  Show,
  untrack,
} from 'solid-js';
import { match } from 'ts-pattern';
import { BetaBadge } from './BetaBadge';

// Label widths of the rows the skeleton stands in for.
const LOADING_ROW_WIDTHS = [48, 184] as const;

/** What the person came to connect, named by the entry point they used. */
export type ConnectPurpose = 'email' | 'calendar';

/**
 * Shared provider choice for onboarding, empty states and additional inboxes.
 * Outlook appears only when the server offers it to this user. Opened from a
 * calendar entry point it is titled for the calendar; the body still says the
 * email comes with it.
 */
export function EmailProviderDialog(
  props: ManagedDialogProps & {
    onSelect: (provider: UserProvider) => void;
    disabled?: boolean;
    outlookAvailable: boolean;
    purpose?: ConnectPurpose;
    gmailAvailable?: boolean;
    imapAvailable?: boolean;
    loading?: boolean;
    failed?: boolean;
    onRetry?: () => void;
  }
) {
  return (
    <Dialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      position="center"
      class={isMobile() ? undefined : 'w-110 max-w-[calc(100vw-2rem)]'}
    >
      <Panel depth={2} class={isMobile() ? undefined : 'rounded-xl'}>
        <Panel.Header class="px-5">
          <Dialog.Title class="text-ink text-sm font-semibold">
            <Show
              when={props.purpose === 'calendar'}
              fallback={t('emailConnect.connectEmail')}
            >
              {t('emailConnect.connectCalendar')}
            </Show>
          </Dialog.Title>
        </Panel.Header>
        <Panel.Body scroll={!isMobile()} class="p-5 font-sans">
          <div class="flex flex-col gap-4">
            <Dialog.Description class="text-ink-muted text-sm/5">
              <Show
                when={props.imapAvailable || props.loading || props.failed}
                fallback={
                  props.outlookAvailable
                    ? t('emailConnect.googleOrMicrosoftDescription')
                    : t('emailConnect.googleDescription')
                }
              >
                {t('emailConnect.chooseProvider')}
              </Show>
            </Dialog.Description>
            <Show when={props.loading}>
              <Skeleton.Root
                label={t('emailConnect.loadingProviders')}
                class="flex flex-col gap-2"
              >
                <For each={LOADING_ROW_WIDTHS}>
                  {(width) => (
                    <span class="flex h-10 items-center gap-2 rounded-full border border-edge-muted px-4">
                      <Skeleton.Circle size={5} />
                      <Skeleton.Line size="base" width={width} />
                    </span>
                  )}
                </For>
              </Skeleton.Root>
            </Show>
            <Show when={props.failed}>
              <div class="flex flex-wrap items-center gap-x-3 gap-y-2 rounded-lg bg-failure/8 px-3 py-2 text-sm/5 text-failure">
                <span role="alert" class="min-w-0 flex-1 basis-40">
                  {t('emailConnect.loadProvidersFailed')}
                </span>
                <Button variant="secondary" size="sm" onClick={props.onRetry}>
                  {t('emailConnect.retry')}
                </Button>
              </div>
            </Show>
            <Show when={!props.loading && !props.failed}>
              <div class="flex flex-col gap-2">
                <Show when={props.gmailAvailable !== false}>
                  <Button
                    variant="secondary"
                    size="lg"
                    fullWidth
                    class="justify-start"
                    disabled={props.disabled}
                    onClick={() => props.onSelect('GMAIL')}
                  >
                    <span
                      aria-hidden="true"
                      class="flex size-5 shrink-0 items-center justify-center"
                    >
                      <GmailIcon class="size-5" />
                    </span>
                    {t('emailConnect.gmail')}
                    <CaretRightIcon
                      class="ml-auto size-4 shrink-0 text-ink-extra-muted"
                      aria-hidden="true"
                    />
                  </Button>
                </Show>
                <Show when={props.outlookAvailable}>
                  <Button
                    variant="secondary"
                    size="lg"
                    fullWidth
                    class="justify-start"
                    disabled={props.disabled}
                    onClick={() => props.onSelect('OUTLOOK')}
                  >
                    <span
                      aria-hidden="true"
                      class="flex size-5 shrink-0 items-center justify-center"
                    >
                      <OutlookIcon class="size-5" />
                    </span>
                    {t('emailConnect.outlook')}
                    <BetaBadge />
                    <CaretRightIcon
                      class="ml-auto size-4 shrink-0 text-ink-extra-muted"
                      aria-hidden="true"
                    />
                  </Button>
                </Show>
                <Show when={props.imapAvailable}>
                  <Button
                    variant="secondary"
                    size="lg"
                    fullWidth
                    class="justify-start"
                    disabled={props.disabled}
                    onClick={() => props.onSelect('IMAP')}
                  >
                    <span
                      aria-hidden="true"
                      class="flex size-5 shrink-0 items-center justify-center"
                    >
                      <EnvelopeIcon class="size-5" />
                    </span>
                    {t('emailConnect.otherProvider')}
                    <BetaBadge />
                    <CaretRightIcon
                      class="ml-auto size-4 shrink-0 text-ink-extra-muted"
                      aria-hidden="true"
                    />
                  </Button>
                </Show>
              </div>
            </Show>
            <Show when={!props.failed}>
              <p class="text-ink-subtle text-xs/4">
                {t('emailConnect.providerPermissions')}
              </p>
            </Show>
          </div>
        </Panel.Body>
        <Dialog.Footer class="justify-end px-5 py-3">
          <Button
            variant="ghost"
            disabled={props.disabled}
            onClick={() => props.onOpenChange(false)}
          >
            {t('common.cancel')}
          </Button>
        </Dialog.Footer>
      </Panel>
    </Dialog>
  );
}

/** Shared loading/error handling for settings, onboarding and another account. */
export function EmailProviderSelectionDialog(
  props: ManagedDialogProps & {
    onSelect: (provider: UserProvider) => void;
    mailOnly: boolean;
    disabled?: boolean;
    purpose?: ConnectPurpose;
  }
) {
  // Rows show from the last read at once; a provider starts only after this
  // dialog's own read confirms it.
  const [availability, { refetch }] = createResource(
    () => props.open,
    (open) => (open ? fetchEmailConnectionProviders() : undefined),
    { initialValue: cachedEmailConnectionProviders() }
  );
  const [pending, setPending] = createSignal<UserProvider>();
  const isOffered = (provider: UserProvider) => {
    if (availability.error) return false;
    const read = availability.latest;
    return match(provider)
      .with('GMAIL', () => read?.gmail !== false)
      .with('OUTLOOK', () => read?.outlook === true)
      .with('IMAP', () => props.mailOnly && read?.imap === true)
      .exhaustive();
  };
  createEffect(() => {
    const choice = pending();
    if (!choice || availability.loading) return;
    setPending(undefined);
    if (isOffered(choice)) untrack(() => props.onSelect(choice));
  });
  const choose = (provider: UserProvider) => {
    if (availability.loading) setPending(provider);
    else props.onSelect(provider);
  };
  let automaticallySelected = false;
  createEffect(() => {
    if (!props.open) {
      automaticallySelected = false;
      return;
    }
    if (
      availability.loading ||
      availability.error ||
      props.disabled ||
      automaticallySelected
    )
      return;
    const offered = availability();
    // A failed or pending read never authorizes a provider. IMAP keeps its
    // explicit chooser and server-confirmation flow even when it is alone.
    if (!offered || (props.mailOnly && offered.imap)) return;
    const choices: UserProvider[] = [];
    if (offered.gmail !== false) choices.push('GMAIL');
    if (offered.outlook) choices.push('OUTLOOK');
    const [single] = choices;
    if (choices.length !== 1 || !single) return;
    automaticallySelected = true;
    fireAndForget(
      untrack(() => props.onSelect(single)),
      'email-provider-selection'
    );
  });
  return (
    <EmailProviderDialog
      {...props}
      onSelect={choose}
      disabled={props.disabled || !!pending()}
      loading={
        !availability.error &&
        availability.loading &&
        availability.latest === undefined
      }
      failed={!!availability.error}
      onRetry={() => fireAndForget(refetch(), 'email-providers')}
      gmailAvailable={isOffered('GMAIL')}
      outlookAvailable={isOffered('OUTLOOK')}
      imapAvailable={isOffered('IMAP')}
    />
  );
}

/**
 * Cancellation and owner disposal resolve without starting an OAuth attempt.
 * A selection callback owns closing the chooser after its next dialog is ready.
 */
export async function selectEmailProvider(
  owner: Owner | null,
  mailOnly = true,
  onSelection?: (provider: UserProvider, dialog: DialogHandle) => void,
  purpose?: ConnectPurpose
): Promise<UserProvider | undefined> {
  const trace = Telemetry.captureContext();
  let selected: UserProvider | undefined;
  const handle = openDialog(
    EmailProviderSelectionDialog,
    {
      mailOnly,
      purpose,
      onSelect: (provider) => {
        if (selected !== undefined) return;
        selected = provider;
        if (onSelection) onSelection(provider, handle);
        else handle.close();
      },
    },
    { owner }
  );
  const closed = await handle.closed;
  trace.run(() => {
    const span = Telemetry.span('email.providers.close');
    span.setAttr(
      'dialog.close_reason',
      selected !== undefined && closed.reason === 'programmatic'
        ? 'completed'
        : closed.reason
    );
    span.end();
  });
  return selected;
}
