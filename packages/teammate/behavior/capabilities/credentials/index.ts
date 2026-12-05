/**
 * Credentials: a vault item used as an API token by the agent's own code,
 * which never holds the value. A script calls these; the agent's running
 * process fetches the value with its own key, sends it only to the item's
 * pinned hosts, and gives back what the host answered, masked.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import { fill } from '../../prompt/fill.ts';
import { listeners } from './config.ts';
import type { CredentialsContext } from './context.ts';
import type { ListenerInfo } from './listeners.ts';
import docs from './prompt.md' with { type: 'text' };
import type {
  Connection,
  HttpAnswer,
  HttpRequest,
  SocketRequest,
} from './runtime.ts';
import type { ListenerSpec } from './wire.ts';

export type { CredentialUse } from './pin.ts';
export type { Credential, CredentialItem } from './runtime.ts';

type Needs = Pick<CredentialsContext, 'vaultCredentials'>;

/**
 * Calls an https API with a vault item's value, which you never see: as a
 * bearer token, or in the header the item is pinned to. Returns the status,
 * headers and body (parsed when JSON), with the value and other secrets
 * masked. Refused for a host the item isn't pinned to, plain http, a port, or
 * a redirect; an unpinned item is pinned to this request's host.
 */
export const httpRequest = (
  needs: Needs,
  input: HttpRequest
): Promise<HttpAnswer> => needs.vaultCredentials.request(input);

/**
 * Opens a wss socket with a vault item's value on its upgrade, to a host the
 * item is pinned to, for the length of your script. Read `frames` (each
 * message masked, then how it closed); `send` text; `close` when done.
 */
export const socketConnect = (
  needs: Needs,
  input: SocketRequest
): Promise<Connection> => needs.vaultCredentials.connect(input);

/**
 * Keeps a socket open in your running process between wakes, acks each
 * message as `ack` says, and wakes you once per message with a masked
 * summary. The same `name` replaces a listener. Returns your listeners.
 */
export const socketListen = (
  needs: Needs,
  spec: ListenerSpec
): Promise<readonly ListenerInfo[]> => needs.vaultCredentials.listen(spec);

/** Stops and forgets a listener by name. */
export const socketUnlisten = async (
  needs: Needs,
  { name }: { readonly name: string }
): Promise<'Removed' | 'No such listener'> =>
  (await needs.vaultCredentials.unlisten(name))
    ? 'Removed'
    : 'No such listener';

/** Your listeners: each one's name, the item it uses, and whether it runs now. */
export const socketListeners = (
  needs: Needs
): Promise<readonly ListenerInfo[]> => needs.vaultCredentials.listeners();

export const credentialsModule = module({
  name: 'vaultCredentials',
  summary:
    "Use a vault item as an API token in your own code without seeing it: https calls, sockets, and listeners that wake you per message. Your running process sends the value, only to the item's pinned hosts.",
  docs: fill(docs, {
    mostListeners: String(listeners.most),
    wakesPerDay: String(listeners.wakesPerDay),
  }),
  file: import.meta.path,
  functions: {
    httpRequest,
    socketConnect,
    socketListen,
    socketUnlisten,
    socketListeners,
  },
});

export const credentialsCapabilities =
  behavior<Needs>().capability(credentialsModule);
