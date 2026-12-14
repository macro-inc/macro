import { t } from '@app/lib/i18n';
import { TraceFlow, useFlow } from '@app/observability/flow';
import {
  startUiOperation,
  type UiOperation,
} from '@app/observability/ui-operation';
import { useEmail } from '@core/context/user';
import { isMobile } from '@core/mobile/isMobile';
import { fireAndForget } from '@core/util/fireAndForget';
import { catchToResult } from '@core/util/result';
import GoogleIcon from '@icon/macro-google.svg';
import MicrosoftIcon from '@icon/microsoft-color.svg';
import CaretUpIcon from '@icon/system/regular/caret-up.svg';
import { Collapsible } from '@kobalte/core/collapsible';
import { createSolidMachine } from '@macro-inc/machine/solid';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  currentQueryAccount,
  isCurrentQueryAccount,
} from '@queries/auth/account-scope';
import { fetchEmailConnectionProviders } from '@queries/auth/outlook-link';
import {
  getImapMailboxSettings,
  imapConnect,
  imapDiscover,
  imapRefusalCode,
} from '@queries/email/imap';
import { useEmailLinksQuery } from '@queries/email/link';
import { queryReadyGate } from '@queries/gate';
import type { Discovery, Endpoint } from '@service-email/generated/schemas';
import { ImapConnectionErrorCode } from '@service-email/generated/schemas/imapConnectionErrorCode';
import { UserProvider } from '@service-email/generated/schemas/userProvider';
import {
  Button,
  Card,
  Checkbox,
  Dialog,
  Input,
  Item,
  type ManagedDialogProps,
  openDialog,
  Panel,
  SecretInput,
  Select,
  SelectFieldTrigger,
} from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  type JSX,
  type Owner,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import { match } from 'ts-pattern';
import { ExternalHelpLink } from './external-help-link';
import { imapHelpUrl } from './help-url';
import {
  type ConnectOutcome,
  type ConnectRefusal,
  type ImapConnectCommand,
  type ImapConnectEvent,
  type ImapConnectState,
  imapConnectDef,
} from './imap-connect-machine';

function consentProvider(steer: Discovery['steer']) {
  return match(steer ?? undefined)
    .with(
      'gmail',
      () =>
        ({
          code: UserProvider.GMAIL,
          name: 'Google',
          capability: 'gmail',
        }) as const
    )
    .with(
      'outlook',
      () =>
        ({
          code: UserProvider.OUTLOOK,
          name: 'Microsoft',
          capability: 'outlook',
        }) as const
    )
    .with('none', () => undefined)
    .with(undefined, () => undefined)
    .exhaustive(() => undefined);
}

function blankEndpoint(email: string, port: number): Endpoint {
  return { host: '', port, tls: 'implicit', username: email };
}

function EndpointFields(props: {
  protocol: 'IMAP' | 'SMTP';
  endpoint: Endpoint;
  discoveredEndpoint?: Endpoint;
  disabled?: boolean;
  onChange: (endpoint: Endpoint) => void;
  children?: JSX.Element;
}) {
  const implicit = props.protocol === 'IMAP' ? 993 : 465;
  const startTls = props.protocol === 'IMAP' ? 143 : 587;
  const tlsForPort = (port: number) => {
    if (port === implicit) return 'implicit';
    if (port === startTls) return 'start_tls';
    return props.discoveredEndpoint?.tls ?? props.endpoint.tls;
  };
  const ports = createMemo(() =>
    [
      ...new Set([
        implicit,
        startTls,
        props.discoveredEndpoint?.port ?? implicit,
      ]),
    ].map((port) => ({
      port,
      tls: tlsForPort(port),
      label: t(
        tlsForPort(port) === 'implicit' ? 'imap.tlsPort' : 'imap.startTlsPort',
        { port: String(port) }
      ),
    }))
  );
  const headingId = createUniqueId();
  return (
    <div
      role="group"
      aria-labelledby={headingId}
      class="flex min-w-0 flex-col gap-3"
    >
      <span id={headingId} class="text-sm font-semibold">
        {props.protocol === 'IMAP' ? t('imap.incoming') : t('imap.outgoing')}
      </span>
      <div class="grid gap-3 sm:grid-cols-[minmax(0,1fr)_10rem]">
        <label class="grid gap-1.5 text-sm">
          <span class="font-medium">{t('imap.serverName')}</span>
          <Input
            required
            autocapitalize="none"
            spellcheck={false}
            value={props.endpoint.host}
            onInput={(event) =>
              props.onChange({
                ...props.endpoint,
                host: event.currentTarget.value.trim(),
              })
            }
          />
        </label>
        <Select<{ port: number; tls: Endpoint['tls']; label: string }>
          class="grid gap-1.5 text-sm"
          options={ports()}
          value={ports().find((option) => option.port === props.endpoint.port)}
          optionValue="port"
          optionTextValue="label"
          disabled={props.disabled}
          disallowEmptySelection
          onChange={(option) => {
            if (!option) return;
            const { port, tls } = option;
            // Kobalte can re-emit a controlled selection when options change.
            if (port === props.endpoint.port && tls === props.endpoint.tls)
              return;
            props.onChange({ ...props.endpoint, port, tls });
          }}
        >
          <Select.Label class="font-medium">
            {t('imap.connection')}
          </Select.Label>
          <Select.Trigger as={SelectFieldTrigger}>
            <Select.Value<{
              port: number;
              tls: Endpoint['tls'];
              label: string;
            }>>
              {(state) => state.selectedOption().label}
            </Select.Value>
            <Select.Icon />
          </Select.Trigger>
          <Select.Content portalScope="local">
            <Select.Listbox />
          </Select.Content>
        </Select>
      </div>
      <label class="grid gap-1.5 text-sm">
        <span class="font-medium">{t('imap.username')}</span>
        <Input
          required
          autocapitalize="none"
          spellcheck={false}
          value={props.endpoint.username}
          onInput={(event) =>
            props.onChange({
              ...props.endpoint,
              username: event.currentTarget.value,
            })
          }
        />
      </label>
      {props.children}
    </div>
  );
}

function connectionRefusal(code?: ImapConnectionErrorCode) {
  return match(code)
    .returnType<ConnectRefusal>()
    .with(ImapConnectionErrorCode.person_required, () => ({
      message: 'imap.personRequired',
    }))
    .with(ImapConnectionErrorCode.address_unverified, () => ({
      message: 'imap.addressUnverified',
    }))
    .with(ImapConnectionErrorCode.provider_conflict, () => ({
      message: 'imap.providerConflict',
    }))
    .with(ImapConnectionErrorCode.connection_changed, () => ({
      message: 'imap.connectionChanged',
    }))
    .with(ImapConnectionErrorCode.disabled, () => ({
      message: 'imap.disabled',
    }))
    .with(ImapConnectionErrorCode.credentials_rejected, () => ({
      message: 'imap.credentialsRejected',
    }))
    .with(
      ImapConnectionErrorCode.invalid,
      ImapConnectionErrorCode.forbidden,
      () => ({ message: 'imap.invalidSettings' })
    )
    .with(ImapConnectionErrorCode.throttled, () => ({
      message: 'imap.throttled',
    }))
    .with(ImapConnectionErrorCode.dns_unavailable, () => ({
      message: 'imap.dnsUnavailable',
      retrySameRequest: true,
    }))
    .with(ImapConnectionErrorCode.tcp_unavailable, () => ({
      message: 'imap.tcpUnavailable',
      retrySameRequest: true,
    }))
    .with(ImapConnectionErrorCode.tls_unavailable, () => ({
      message: 'imap.tlsUnavailable',
      retrySameRequest: true,
    }))
    .with(ImapConnectionErrorCode.connection_timed_out, () => ({
      message: 'imap.timedOut',
      retrySameRequest: true,
    }))
    .with(
      ImapConnectionErrorCode.conflict,
      ImapConnectionErrorCode.credentials_unavailable,
      () => ({
        message: 'imap.connectionUnavailable',
      })
    )
    .with(ImapConnectionErrorCode.payment_required, () => ({
      message: 'imap.connectionUnavailable',
      requiresPayment: true,
    }))
    .with(
      ImapConnectionErrorCode.connection_unavailable,
      ImapConnectionErrorCode.credentials_unreadable,
      ImapConnectionErrorCode.not_found,
      undefined,
      () => ({
        message: 'imap.connectionUnavailable',
        retrySameRequest: true,
      })
    )
    .exhaustive();
}

// The connect request's limit for a sender name.
const SENDER_NAME_LIMIT = 100;
const DISCOVERY_BUDGET_MS = 20_000;
// The internal client caps verification at 90 seconds.
const VERIFICATION_BUDGET_MS = 95_000;
const INACCESSIBLE_SETTINGS: readonly string[] = [
  ImapConnectionErrorCode.forbidden,
  ImapConnectionErrorCode.person_required,
  ImapConnectionErrorCode.not_found,
  ImapConnectionErrorCode.connection_changed,
  'UNAUTHORIZED',
];

type ImapConnectProps = ManagedDialogProps & {
  /** A reconnect's link address, fixed; else the editable starting address. */
  emailAddress?: string;
  linkId?: string;
  /** Run discovery immediately for `emailAddress` on open. */
  autoDiscover?: boolean;
  /** Seeds the name shown to recipients; the person can change or clear it. */
  senderName?: string;
  onSetupFlow?: (span: Span) => void;
  onResult: (value: ConnectOutcome) => void;
};

export function ImapConnectDialog(props: ImapConnectProps) {
  return (
    <TraceFlow
      name="email.imap.setup"
      attributes={props.linkId ? { 'email.link_id': props.linkId } : undefined}
    >
      <ConnectForm {...props} />
    </TraceFlow>
  );
}

function ConnectForm(props: ImapConnectProps) {
  const flow = useFlow();
  const viewer = currentQueryAccount();
  const viewerEmail = useEmail();
  const links = useEmailLinksQuery();
  // A new connection starts at the sign-in address once the connected
  // inboxes show it is not one of them, and follows them until edited.
  const startAddress = () => {
    if (props.emailAddress !== undefined) return props.emailAddress;
    if (!queryReadyGate(links)) return '';
    const login = viewerEmail() ?? '';
    const connected = links.data.links.some(
      (link) => link.email_address.toLowerCase() === login.toLowerCase()
    );
    return connected ? '' : login;
  };
  const [typed, setTyped] = createSignal<string>();
  const address = () => typed() ?? startAddress();
  const [passwordSelected, setPasswordSelected] = createSignal(false);
  const [imap, setImap] = createSignal(blankEndpoint(address(), 993));
  const [smtp, setSmtp] = createSignal(blankEndpoint(address(), 465));
  const [separatePassword, setSeparatePassword] = createSignal(false);
  const [manual, setManual] = createSignal(false);
  const formId = createUniqueId();
  const addressId = createUniqueId();
  const passwordId = createUniqueId();
  const passwordHelpId = createUniqueId();
  const nameId = createUniqueId();
  const nameHintId = createUniqueId();
  const smtpPasswordId = createUniqueId();
  // The name on sent mail starts as the profile name until edited.
  const [senderName, setSenderName] = createSignal(props.senderName ?? '');
  const [password, setPassword] = createSignal('');
  const [smtpPassword, setSmtpPassword] = createSignal('');

  function clearPasswords() {
    setPassword('');
    setSmtpPassword('');
  }

  async function readSettings(
    email: string,
    signal: AbortSignal,
    parent: Span
  ): Promise<ImapConnectEvent<UiOperation> | undefined> {
    const result = props.linkId
      ? (await getImapMailboxSettings(props.linkId, signal, parent)).map(
          ({ imap, smtp, provider, helpUrl }): Discovery => ({
            imap,
            smtp,
            provider,
            helpUrl,
            hostConfirmationRequired: true,
          })
        )
      : await imapDiscover({ emailAddress: email }, signal, parent);
    if (signal.aborted) return;
    if (result.isErr()) {
      parent.error('discovery_failed');
      const inaccessible = result.error.some(({ code }) =>
        INACCESSIBLE_SETTINGS.includes(code)
      );
      return {
        t: 'discovery-failed',
        error: connectionRefusal(imapRefusalCode(result.error)).message,
        manual: !!props.linkId && !inaccessible,
      };
    }
    const discovery = result.value;
    const provider = consentProvider(discovery?.steer);
    if (props.linkId || !provider)
      return { t: 'discovered', servers: { discovery, oauthAvailable: false } };
    const providers = await catchToResult(() =>
      fetchEmailConnectionProviders()
    );
    if (providers.isErr()) {
      // Provider consent is optional here; an unavailable capability read
      // keeps the app-password route without authorizing an OAuth flow.
      parent.setAttr('email.oauth_capability', 'unavailable');
      return { t: 'discovered', servers: { discovery, oauthAvailable: false } };
    }
    return {
      t: 'discovered',
      servers: {
        discovery,
        oauthAvailable: providers.value[provider.capability],
      },
    };
  }

  const initialEmail = props.emailAddress?.trim() ?? '';
  const startsDiscovering =
    !!props.linkId || (!!props.autoDiscover && initialEmail.length > 0);
  const machine = createSolidMachine<
    ImapConnectState<UiOperation>,
    ImapConnectEvent<UiOperation>,
    ImapConnectCommand<UiOperation>
  >({
    initial: startsDiscovering
      ? {
          t: 'discovering',
          requestId: crypto.randomUUID(),
          email: props.linkId ? address() : initialEmail,
        }
      : { t: 'addressing', requestId: crypto.randomUUID() },
    def: imapConnectDef<UiOperation>({ reconnect: !!props.linkId }),
    scopes: {
      discovering: (state, dispatch) => {
        const request = new AbortController();
        const timer = setTimeout(() => {
          request.abort();
          flow.span.error('request_timeout');
          dispatch({
            t: 'discovery-failed',
            error: 'imap.timedOut',
            manual: !!props.linkId,
          });
        }, DISCOVERY_BUDGET_MS);
        const discover = async () => {
          const event = await flow.task('email.imap.discover', (span) =>
            readSettings(state.email, request.signal, span)
          );
          if (event && !request.signal.aborted) dispatch(event);
        };
        fireAndForget(discover(), 'imap-discovery');
        return () => {
          clearTimeout(timer);
          request.abort();
        };
      },
      verifying: (state, dispatch) => {
        const request = new AbortController();
        const span = state.operation.span;
        const timer = setTimeout(() => {
          request.abort();
          span.error('request_timeout');
          dispatch({ t: 'timed-out' });
        }, VERIFICATION_BUDGET_MS);
        const verify = async () => {
          const result = await state.operation.run(() =>
            imapConnect(
              {
                requestId: state.requestId,
                linkId: props.linkId,
                emailAddress: state.email,
                ...state.submission,
              },
              request.signal,
              span
            )
          );
          if (request.signal.aborted) return;
          if (result.isOk()) {
            span.setAttr('email.link_id', result.value.linkId);
            dispatch({ t: 'connected', linkId: result.value.linkId });
            return;
          }
          dispatch({
            t: 'refused',
            refusal: connectionRefusal(imapRefusalCode(result.error)),
            requestId: crypto.randomUUID(),
          });
        };
        fireAndForget(verify(), 'imap-connection');
        return () => {
          clearTimeout(timer);
          request.abort();
        };
      },
    },
    execute: (command) =>
      match(command)
        .with({ t: 'fill' }, ({ email, discovery }) => {
          setPasswordSelected(false);
          setImap(discovery?.imap ?? blankEndpoint(email, 993));
          setSmtp(discovery?.smtp ?? blankEndpoint(email, 465));
          setManual(!discovery?.imap || !discovery?.smtp);
        })
        .with({ t: 'clear-passwords' }, clearPasswords)
        .with({ t: 'settle' }, ({ operation, outcome }) =>
          match(outcome)
            .with('success', () => operation.afterPaint())
            .with('error', () => operation.finish('error'))
            .with('cancelled', () => operation.cancel())
            .exhaustive()
        )
        .with({ t: 'result' }, ({ outcome }) => props.onResult(outcome))
        .with({ t: 'close' }, () => props.onOpenChange(false))
        .exhaustive(),
  });

  onCleanup(clearPasswords);
  createEffect(() => {
    if (!isCurrentQueryAccount(viewer)) machine.dispatch({ t: 'cancel' });
  });
  onMount(() => props.onSetupFlow?.(flow.span));

  const busy = () =>
    !!machine.matches('discovering') || !!machine.matches('verifying');
  const servers = () => {
    const state = machine.state();
    return state.t === 'editing' ||
      state.t === 'verifying' ||
      state.t === 'finished'
      ? state.servers
      : undefined;
  };
  const error = () => {
    const state = machine.state();
    return state.t === 'editing' || state.t === 'unavailable'
      ? state.error
      : undefined;
  };
  const discoveredEmail = () => {
    const state = machine.state();
    return state.t === 'editing' || state.t === 'verifying'
      ? state.email
      : address();
  };
  const discovery = () => servers()?.discovery;
  const steer = () => discovery()?.steer;
  const oauthProvider = () => {
    if (props.linkId || !servers()?.oauthAvailable) return;
    return consentProvider(steer());
  };
  const canUsePassword = () =>
    !!servers() &&
    steer() !== 'none' &&
    (!oauthProvider() || passwordSelected());
  const hosts = () => [...new Set([imap().host, smtp().host])];
  // Shown on the password field, so only while that field is.
  const passwordRejected = () =>
    !!machine.matches('editing') &&
    canUsePassword() &&
    error() === 'imap.credentialsRejected';
  // A new connection keeps its primary button through the lookup.
  const continuing = () =>
    !!machine.matches('addressing') ||
    (!props.linkId && !!machine.matches('discovering'));

  function changeSettings() {
    machine.dispatch({ t: 'edit', requestId: crypto.randomUUID() });
  }

  function changeAddress(value: string) {
    setTyped(value);
    if (!machine.matches('addressing'))
      machine.dispatch({ t: 'readdress', requestId: crypto.randomUUID() });
  }

  function submit(event: SubmitEvent) {
    if (!isCurrentQueryAccount(viewer)) return;
    if (machine.matches('addressing')) {
      machine.dispatch({ t: 'discover', email: address().trim() });
      return;
    }
    if (!machine.matches('editing')) return;
    const operation = flow.span.run(() =>
      startUiOperation('email.imap.connect', {
        event,
        attributes: props.linkId
          ? { 'email.link_id': props.linkId }
          : undefined,
      })
    );
    machine.dispatch({
      t: 'submit',
      operation,
      submission: {
        imap: { endpoint: imap(), password: password() },
        smtp: {
          endpoint: smtp(),
          password: separatePassword() ? smtpPassword() : password(),
        },
        // Submitting with the hosts shown confirms them.
        confirmedHosts: hosts(),
        displayName: props.linkId
          ? undefined
          : senderName().trim() || undefined,
      },
    });
  }

  const actions = () => (
    <div class="flex justify-end gap-2">
      <Button
        type="button"
        variant="ghost"
        onClick={() => machine.dispatch({ t: 'cancel' })}
      >
        {t('common.cancel')}
      </Button>
      <Show when={continuing()}>
        <Button
          type="submit"
          form={formId}
          variant="primary"
          loading={!!machine.matches('discovering')}
        >
          {t('imap.continue')}
        </Button>
      </Show>
      <Show when={canUsePassword()}>
        <Button
          type="submit"
          form={formId}
          variant="primary"
          loading={!!machine.matches('verifying')}
        >
          {t(props.linkId ? 'imap.reconnectAction' : 'imap.connectInbox')}
        </Button>
      </Show>
    </div>
  );

  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => {
        if (open || !busy()) props.onOpenChange(open);
      }}
      position="center"
      class={isMobile() ? undefined : 'w-110 max-w-[calc(100vw-2rem)]'}
    >
      <Panel
        depth={2}
        class={isMobile() ? undefined : 'max-h-[85dvh] rounded-xl'}
      >
        <Panel.Header class="px-5">
          <Dialog.Title class="text-ink text-sm font-semibold">
            {props.linkId
              ? t('imap.reconnect')
              : t('emailConnect.connectEmail')}
          </Dialog.Title>
        </Panel.Header>
        <Panel.Body scroll={!isMobile()} class="p-5 font-sans">
          <form
            id={formId}
            class="ph-no-capture flex flex-col"
            onSubmit={(event) => {
              event.preventDefault();
              submit(event);
            }}
          >
            <fieldset disabled={busy()} class="flex flex-col gap-4">
              <Show when={machine.matches('addressing')}>
                <Dialog.Description class="text-ink-muted text-sm/5">
                  {t('imap.addressHint')}
                </Dialog.Description>
              </Show>
              <div class="grid gap-1.5">
                <label for={addressId} class="text-sm font-medium">
                  {t('imap.emailAddress')}
                </label>
                <Input
                  id={addressId}
                  type="email"
                  required
                  autocomplete="email"
                  autocapitalize="none"
                  spellcheck={false}
                  readOnly={!!props.linkId}
                  value={address()}
                  onInput={(event) => changeAddress(event.currentTarget.value)}
                />
                <Show when={machine.matches('discovering')}>
                  <div role="status" class="text-xs/4 text-ink-subtle">
                    {t('imap.discovering')}
                  </div>
                </Show>
              </div>
              <Show when={machine.matches('unavailable') && error()}>
                {(key) => (
                  <FormAlert
                    action={
                      <Button
                        type="button"
                        variant="secondary"
                        size="sm"
                        onClick={() => machine.dispatch({ t: 'retry' })}
                      >
                        {t('emailConnect.retry')}
                      </Button>
                    }
                  >
                    {t(key())}
                  </FormAlert>
                )}
              </Show>
              <Show when={servers()}>
                <Show when={oauthProvider()}>
                  {(provider) => (
                    <div class="flex flex-col gap-2">
                      <Show when={steer() === 'gmail'}>
                        <p class="pb-1 text-sm/5 text-ink-muted">
                          {t('imap.googlePermissions')}
                        </p>
                      </Show>
                      <Button
                        type="button"
                        variant={passwordSelected() ? 'secondary' : 'primary'}
                        size="lg"
                        fullWidth
                        onClick={() =>
                          props.onResult({
                            type: 'oauth',
                            provider: provider().code,
                            emailAddress: discoveredEmail(),
                          })
                        }
                      >
                        <Show
                          when={provider().code === UserProvider.GMAIL}
                          fallback={
                            <MicrosoftIcon
                              class="size-4 shrink-0"
                              aria-hidden="true"
                            />
                          }
                        >
                          <GoogleIcon
                            viewBox="0 0 24 24"
                            class="size-4 shrink-0"
                            fill="currentColor"
                            stroke="none"
                            aria-hidden="true"
                          />
                        </Show>
                        {t('imap.continueWith', { provider: provider().name })}
                      </Button>
                      <Show when={!passwordSelected()}>
                        <Button
                          type="button"
                          variant="secondary"
                          size="lg"
                          fullWidth
                          onClick={() => {
                            changeSettings();
                            setPasswordSelected(true);
                          }}
                        >
                          {t('imap.useAppPassword')}
                        </Button>
                      </Show>
                    </div>
                  )}
                </Show>
                <Show when={steer() === 'none'}>
                  <p class="text-sm/5 text-ink-muted">
                    {t('imap.noMailbox', {
                      provider: discovery()?.provider ?? '',
                    })}
                  </p>
                </Show>
                <Show when={canUsePassword()}>
                  <Collapsible
                    forceMount
                    open={manual()}
                    onOpenChange={setManual}
                  >
                    <Card variant="filled" offset={1}>
                      <Card.Header>
                        <Item class="p-0">
                          <Item.Content class="gap-0.5">
                            <Item.Title class="font-medium">
                              {discovery()?.provider ?? t('imap.mailServers')}
                            </Item.Title>
                            <Show when={imap().host && smtp().host}>
                              <Item.Description class="text-xs/4 text-ink-subtle wrap-anywhere">
                                <Show
                                  when={hosts().length > 1}
                                  fallback={imap().host}
                                >
                                  <span class="grid grid-cols-[auto_minmax(0,1fr)] gap-x-2 gap-y-0.5">
                                    <span>{t('imap.incomingShort')}</span>
                                    <span class="text-ink-muted">
                                      {imap().host}
                                    </span>
                                    <span>{t('imap.outgoingShort')}</span>
                                    <span class="text-ink-muted">
                                      {smtp().host}
                                    </span>
                                  </span>
                                </Show>
                              </Item.Description>
                            </Show>
                          </Item.Content>
                          <Item.Actions>
                            <Collapsible.Trigger
                              as={Button}
                              type="button"
                              variant="ghost"
                              size="icon-sm"
                              class="group"
                              aria-label={t('imap.serverSettings')}
                              tooltip={t('imap.serverSettings')}
                            >
                              <CaretUpIcon
                                class="size-3.5 transition-transform group-aria-expanded:rotate-180 motion-reduce:transition-none"
                                aria-hidden="true"
                              />
                            </Collapsible.Trigger>
                          </Item.Actions>
                        </Item>
                      </Card.Header>
                      <Collapsible.Content class="data-closed:hidden">
                        <div class="grid gap-5 border-t border-edge-muted p-3">
                          <EndpointFields
                            disabled={busy()}
                            protocol="IMAP"
                            discoveredEndpoint={discovery()?.imap ?? undefined}
                            endpoint={imap()}
                            onChange={(value) => {
                              changeSettings();
                              setImap(value);
                            }}
                          />
                          <EndpointFields
                            disabled={busy()}
                            protocol="SMTP"
                            discoveredEndpoint={discovery()?.smtp ?? undefined}
                            endpoint={smtp()}
                            onChange={(value) => {
                              changeSettings();
                              setSmtp(value);
                            }}
                          >
                            <Checkbox
                              disabled={busy()}
                              checked={separatePassword()}
                              onChange={(checked) => {
                                setSmtpPassword('');
                                setSeparatePassword(checked);
                              }}
                              class="text-sm"
                            >
                              <Checkbox.Control />
                              <Checkbox.Label>
                                {t('imap.separatePassword')}
                              </Checkbox.Label>
                            </Checkbox>
                            <Show when={separatePassword()}>
                              <div class="grid gap-1.5">
                                <label
                                  for={smtpPasswordId}
                                  class="text-sm font-medium"
                                >
                                  {t('imap.outgoingPassword')}
                                </label>
                                <SecretInput
                                  id={smtpPasswordId}
                                  required
                                  disabled={busy()}
                                  autocomplete="off"
                                  value={smtpPassword()}
                                  onValueChange={setSmtpPassword}
                                />
                              </div>
                            </Show>
                          </EndpointFields>
                        </div>
                      </Collapsible.Content>
                    </Card>
                  </Collapsible>
                  <div class="grid gap-1.5">
                    <label for={passwordId} class="text-sm font-medium">
                      {t('imap.password')}
                    </label>
                    <SecretInput
                      id={passwordId}
                      required
                      disabled={busy()}
                      autocomplete="off"
                      aria-invalid={passwordRejected() || undefined}
                      aria-describedby={passwordHelpId}
                      value={password()}
                      onValueChange={setPassword}
                    />
                    <div id={passwordHelpId} class="grid gap-1 text-xs/4">
                      <Show when={passwordRejected() && error()}>
                        {(key) => (
                          <p role="alert" class="text-failure">
                            {t(key())}
                          </p>
                        )}
                      </Show>
                      <Show when={imapHelpUrl(discovery()?.helpUrl)}>
                        {(url) => (
                          <ExternalHelpLink
                            url={url()}
                            label={t('imap.appPasswordHelp')}
                            size="xs"
                          />
                        )}
                      </Show>
                    </div>
                  </div>
                  <Show when={!props.linkId}>
                    <div class="grid gap-1.5">
                      <label for={nameId} class="text-sm font-medium">
                        {t('imap.yourName')}
                      </label>
                      <Input
                        id={nameId}
                        autocomplete="name"
                        maxLength={SENDER_NAME_LIMIT}
                        aria-describedby={nameHintId}
                        value={senderName()}
                        onInput={(event) =>
                          setSenderName(event.currentTarget.value)
                        }
                      />
                      <p id={nameHintId} class="text-xs/4 text-ink-subtle">
                        {t('imap.yourNameHint')}
                      </p>
                    </div>
                  </Show>
                </Show>
              </Show>
              <Show
                when={
                  machine.matches('editing') && !passwordRejected() && error()
                }
              >
                {(key) => <FormAlert>{t(key())}</FormAlert>}
              </Show>
            </fieldset>
          </form>
        </Panel.Body>
        <Dialog.Footer class="justify-end px-5 py-3">{actions()}</Dialog.Footer>
      </Panel>
    </Dialog>
  );
}

/** A failure for the whole step, with its recovery beside the message. */
function FormAlert(props: { children: JSX.Element; action?: JSX.Element }) {
  return (
    <div class="flex flex-wrap items-center gap-x-3 gap-y-2 rounded-lg bg-failure/8 px-3 py-2 text-sm/5 text-failure">
      <span role="alert" class="min-w-0 flex-1 basis-40">
        {props.children}
      </span>
      {props.action}
    </div>
  );
}

export async function openImapConnection(
  owner: Owner | null,
  emailAddress?: string,
  linkId?: string,
  senderName?: string,
  autoDiscover?: boolean
) {
  let flowSpan: Span | undefined;
  let outcome: ConnectOutcome | undefined;
  const dialog = openDialog(
    ImapConnectDialog,
    {
      emailAddress,
      linkId,
      autoDiscover,
      senderName,
      onSetupFlow(span) {
        flowSpan = span;
      },
      onResult(value) {
        outcome = value;
        dialog.close();
      },
    },
    { owner }
  );
  const closed = await dialog.closed;
  const close = flowSpan
    ? flowSpan.span('email.imap.setup.close')
    : Telemetry.span('email.imap.setup.close');
  const completedLinkId =
    outcome?.type === 'connected' ? outcome.linkId : linkId;
  if (completedLinkId) close.setAttr('email.link_id', completedLinkId);
  close.setAttr('dialog.close_reason', outcome ? 'completed' : closed.reason);
  close.end();
  return outcome;
}
