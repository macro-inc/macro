import type { Result } from 'neverthrow';
import {
  type Accessor,
  createContext,
  type JSX,
  type ParentProps,
  useContext,
} from 'solid-js';
import type { PasswordDraft, PasswordItem } from '../../passwords/core/types';
import type { CredentialRequestState } from '../core/request';

/**
 * Why a request call failed. `forbidden`: the viewer may not answer (the
 * server's 403). `gone`: the request no longer exists. `failed`: anything
 * else, worth trying again.
 */
/**
 * Why an answer or a decline didn't land: not the viewer's to answer (or the
 * agent is no longer on the team), gone, already settled (answered with
 * another item, declined or expired: the card reads its state again), or
 * anything else.
 */
export type RequestFailure = 'forbidden' | 'gone' | 'conflict' | 'failed';

/** A read made under the consuming owner. */
export type Read<T> =
  | { t: 'loading' }
  | { t: 'failed' }
  | { t: 'ready'; value: T };

/** The item a new vault entry became: its id and name, never its values. */
type SavedItem = { id: string; name: string };

/**
 * What an agent request card needs from the app. Requests are answered with
 * vault item ids; no value ever passes through here.
 */
export type AgentRequestsContext = {
  /** The request's live state for the viewer; call under the consuming owner. */
  createRequestState(
    requestId: Accessor<string>
  ): Accessor<Read<CredentialRequestState>>;
  /**
   * The viewer's vault items, metadata only, read while `enabled`; call under
   * the consuming owner.
   */
  createVaultItems(enabled: Accessor<boolean>): Accessor<Read<PasswordItem[]>>;
  /**
   * Answer with an item the viewer can see. The server shares it if the
   * viewer may manage it, else sends it to its reviewers. Repeating it is safe.
   */
  answer(
    requestId: string,
    itemId: string
  ): Promise<Result<CredentialRequestState, RequestFailure>>;
  decline(
    requestId: string
  ): Promise<Result<CredentialRequestState, RequestFailure>>;
  /**
   * Create a vault item through the vault's own create route. The same
   * `operationId` never creates a second item.
   */
  createItem(
    draft: PasswordDraft,
    operationId: string
  ): Promise<Result<SavedItem, 'failed'>>;
  /** Enroll a verification-code seed on an item just created. */
  setTotp(itemId: string, key: string): Promise<Result<void, 'failed'>>;
  loadLogo(domain: string): Promise<string | undefined>;
  displayName(userId: string): string;
  /** The agent's face, sized by its container. */
  agentFace(userId: string): JSX.Element;
  showFailure(message: string): void;
  now(): number;
};

const Context = createContext<AgentRequestsContext>();

export function AgentRequestsProvider(
  props: ParentProps<{ value: AgentRequestsContext }>
) {
  return (
    <Context.Provider value={props.value}>{props.children}</Context.Provider>
  );
}

export function useAgentRequestsContext(): AgentRequestsContext {
  const context = useContext(Context);
  if (!context) throw new Error('AgentRequestsProvider is required');
  return context;
}
