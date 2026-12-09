import type { Result } from 'neverthrow';
import {
  type Accessor,
  createContext,
  type JSX,
  type ParentProps,
  useContext,
} from 'solid-js';
import type { PasswordDraft } from '../../passwords/core/types';
import type { ApprovalRequestState } from '../core/approval';
import type {
  CredentialRequestState,
  VaultPickerPage,
  VaultPickerQuery,
} from '../core/request';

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
   * The first page of the viewer's vault items that can answer a request,
   * metadata only, read while `query` is defined; call under the consuming
   * owner.
   */
  createPickerItems(
    query: Accessor<VaultPickerQuery | undefined>
  ): Accessor<Read<VaultPickerPage>>;
  /**
   * A vault item's name, read while `itemId` is set; undefined until it is
   * known, or when the viewer cannot see the item.
   */
  createItemName(itemId: Accessor<string | null>): Accessor<string | undefined>;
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
  /** An approval request's live state for the viewer; call under the consuming owner. */
  createApprovalState(
    requestId: Accessor<string>
  ): Accessor<Read<ApprovalRequestState>>;
  /** Approve what the agent asked to do. Repeating it is safe. */
  approve(
    requestId: string
  ): Promise<Result<ApprovalRequestState, RequestFailure>>;
  declineApproval(
    requestId: string
  ): Promise<Result<ApprovalRequestState, RequestFailure>>;
  /** Where an approval's screenshot loads from, at the card's size. */
  screenshotUrl(fileId: string): string;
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
