import type { TranslationKey } from '@app/lib/i18n';
import type { MachineDef, Transition } from '@macro-inc/machine';
import type { Discovery, Endpoint } from '@service-email/generated/schemas';
import type { UserProvider } from '@service-email/generated/schemas/userProvider';

/** How the connect dialog ends, for the caller that opened it. */
export type ConnectOutcome =
  | { type: 'connected'; linkId: string }
  | { type: 'payment_required' }
  | {
      type: 'oauth';
      provider: Exclude<UserProvider, typeof UserProvider.IMAP>;
      emailAddress: string;
    };

/**
 * A new connection's starting address: the sign-in address once the connected
 * inboxes are known not to include it, else blank. A reconnect's or caller's
 * address wins.
 */
export function defaultImapAddress(options: {
  given?: string;
  login?: string;
  /** Undefined while the connected inboxes are loading. */
  connected?: readonly string[];
}): string {
  if (options.given !== undefined) return options.given;
  if (!options.connected || !options.login) return '';
  const login = options.login.toLowerCase();
  return options.connected.some((address) => address.toLowerCase() === login)
    ? ''
    : options.login;
}

/** One verification attempt. Its passwords leave with the attempt. */
export type ImapSubmission = {
  imap: { endpoint: Endpoint; password: string };
  smtp: { endpoint: Endpoint; password: string };
  confirmedHosts: string[];
};

/** What discovery found, fixed until the dialog discovers again. */
export type DiscoveredServers = {
  discovery?: Discovery;
  oauthAvailable: boolean;
};

/** Why a verification did not connect, as the form reports it. */
export type ConnectRefusal = {
  message: TranslationKey;
  /** The attempt may have completed: retry with the same request id. */
  retrySameRequest?: boolean;
  requiresPayment?: boolean;
};

/**
 * The request id survives an ambiguous failure so a retry can recover a
 * completed connect, and changes when the settings or a definitive refusal
 * make the next submit a new verification. `email` is the address discovery
 * ran for; editing it discovers again.
 */
export type ImapConnectState<Operation> =
  /** A new connection's address, before discovery. */
  | { t: 'addressing'; requestId: string }
  | { t: 'discovering'; requestId: string; email: string }
  | {
      t: 'unavailable';
      requestId: string;
      email: string;
      error: TranslationKey;
    }
  | {
      t: 'editing';
      requestId: string;
      email: string;
      servers: DiscoveredServers;
      error?: TranslationKey;
    }
  | {
      t: 'verifying';
      requestId: string;
      email: string;
      servers: DiscoveredServers;
      submission: ImapSubmission;
      operation: Operation;
    }
  /** Keeps what the form showed while the dialog closes. */
  | { t: 'finished'; servers?: DiscoveredServers };

export type ImapConnectEvent<Operation> =
  /** Continue with this address. */
  | { t: 'discover'; email: string }
  /** The address changed; a reconnect's address never does. */
  | { t: 'readdress'; requestId: string }
  | { t: 'discovered'; servers: DiscoveredServers }
  /** `manual` opens empty server fields instead of a dead end. */
  | { t: 'discovery-failed'; error: TranslationKey; manual: boolean }
  | { t: 'retry' }
  /** A server setting changed; `requestId` is the next attempt's id. */
  | { t: 'edit'; requestId: string }
  | { t: 'submit'; submission: ImapSubmission; operation: Operation }
  | { t: 'connected'; linkId: string }
  /** `requestId` is used when the refusal is definitive. */
  | { t: 'refused'; refusal: ConnectRefusal; requestId: string }
  | { t: 'timed-out' }
  | { t: 'cancel' };

export type ImapConnectCommand<Operation> =
  /** Puts discovered endpoints, or blank ones for `email`, in the fields. */
  | { t: 'fill'; email: string; discovery?: Discovery }
  | { t: 'clear-passwords' }
  | {
      t: 'settle';
      operation: Operation;
      outcome: 'success' | 'error' | 'cancelled';
    }
  | { t: 'result'; outcome: ConnectOutcome }
  | { t: 'close' };

type Step<Operation> =
  | Transition<ImapConnectState<Operation>, ImapConnectCommand<Operation>>
  | undefined;

function close<Operation>(
  servers: DiscoveredServers | undefined,
  ...commands: ImapConnectCommand<Operation>[]
): Step<Operation> {
  return {
    state: { t: 'finished', servers },
    commands: [...commands, { t: 'clear-passwords' }, { t: 'close' }],
  };
}

/**
 * The address, discovery, the password form, and verification of IMAP / SMTP
 * settings. A reconnect starts discovering its link's address and keeps it.
 */
export function imapConnectDef<Operation>(options: {
  reconnect: boolean;
}): MachineDef<
  ImapConnectState<Operation>,
  ImapConnectEvent<Operation>,
  ImapConnectCommand<Operation>
> {
  const readdress = (
    event: ImapConnectEvent<Operation>
  ): Step<Operation> | false => {
    if (event.t !== 'readdress' || options.reconnect) return false;
    return {
      state: { t: 'addressing', requestId: event.requestId },
      commands: [{ t: 'clear-passwords' }],
    };
  };
  return {
    addressing: {
      on: (state, event): Step<Operation> => {
        if (event.t === 'cancel') return close(undefined);
        if (event.t === 'discover' && !options.reconnect)
          return {
            state: {
              t: 'discovering',
              requestId: state.requestId,
              email: event.email,
            },
          };
      },
    },
    discovering: {
      on: (state, event): Step<Operation> => {
        if (event.t === 'cancel') return close(undefined);
        if (event.t === 'discovered')
          return {
            state: {
              t: 'editing',
              requestId: state.requestId,
              email: state.email,
              servers: event.servers,
            },
            commands: [
              {
                t: 'fill',
                email: state.email,
                discovery: event.servers.discovery,
              },
            ],
          };
        if (event.t !== 'discovery-failed') return;
        if (!event.manual)
          return {
            state: {
              t: 'unavailable',
              requestId: state.requestId,
              email: state.email,
              error: event.error,
            },
          };
        return {
          state: {
            t: 'editing',
            requestId: state.requestId,
            email: state.email,
            servers: { oauthAvailable: false },
            error: event.error,
          },
          commands: [{ t: 'fill', email: state.email }],
        };
      },
    },
    unavailable: {
      on: (state, event): Step<Operation> => {
        if (event.t === 'cancel') return close(undefined);
        const changed = readdress(event);
        if (changed) return changed;
        if (event.t === 'retry')
          return {
            state: {
              t: 'discovering',
              requestId: state.requestId,
              email: state.email,
            },
          };
      },
    },
    editing: {
      on: (state, event): Step<Operation> => {
        if (event.t === 'cancel') return close(state.servers);
        const changed = readdress(event);
        if (changed) return changed;
        if (event.t === 'edit')
          return {
            state: {
              t: 'editing',
              requestId: event.requestId,
              email: state.email,
              servers: state.servers,
            },
            commands: [{ t: 'clear-passwords' }],
          };
        if (event.t === 'submit')
          return {
            state: {
              t: 'verifying',
              requestId: state.requestId,
              email: state.email,
              servers: state.servers,
              submission: event.submission,
              operation: event.operation,
            },
          };
      },
    },
    verifying: {
      on: (state, event): Step<Operation> => {
        const settle = (
          outcome: 'success' | 'error' | 'cancelled'
        ): ImapConnectCommand<Operation> => ({
          t: 'settle',
          operation: state.operation,
          outcome,
        });
        if (event.t === 'cancel')
          return close(state.servers, settle('cancelled'));
        if (event.t === 'connected')
          return {
            state: { t: 'finished', servers: state.servers },
            commands: [
              { t: 'clear-passwords' },
              {
                t: 'result',
                outcome: { type: 'connected', linkId: event.linkId },
              },
              settle('success'),
            ],
          };
        if (event.t === 'refused' && event.refusal.requiresPayment)
          return {
            state: { t: 'finished', servers: state.servers },
            commands: [
              { t: 'clear-passwords' },
              settle('error'),
              { t: 'result', outcome: { type: 'payment_required' } },
            ],
          };
        if (event.t !== 'refused' && event.t !== 'timed-out') return;
        const error =
          event.t === 'refused' ? event.refusal.message : 'imap.timedOut';
        const requestId =
          event.t === 'refused' && !event.refusal.retrySameRequest
            ? event.requestId
            : state.requestId;
        return {
          state: {
            t: 'editing',
            requestId,
            email: state.email,
            servers: state.servers,
            error,
          },
          commands: [{ t: 'clear-passwords' }, settle('error')],
        };
      },
    },
    finished: { on: () => undefined },
  };
}
