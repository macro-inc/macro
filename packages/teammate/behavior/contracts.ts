/**
 * What areas provide to each other through the context. An area that needs
 * one of these names it in its `behavior<Needs>()`; the area that owns it
 * decorates the context with it. Nothing else crosses between areas except
 * events, hooks, and capabilities called by name.
 */
import type {
  CredentialUse as SdkCredentialUse,
  VaultItemKind,
} from '@macro-inc/sdk';
import type { Priority } from './capabilities/jobs/digest.ts';
import type { Said } from './capabilities/people/appraise.ts';

/** Work handed to a later run of its own, which reports back where it was asked. */
export type WorkRequest = {
  /** The task, standing alone: what was asked, by whom, the facts, what done looks like. */
  readonly task: string;
  /** A few words naming the task. */
  readonly label: string;
  /** The conversation the run reports back in. */
  readonly channelId?: string;
  /** The thread in that conversation. Never in a DM. */
  readonly root?: string;
  /** A line saying the agent is on it, posted in that conversation only once the task is saved. */
  readonly ack?: string;
  /** How soon it should run: urgent, high, normal (the default) or low. */
  readonly priority?: Priority;
  /** Whether it needs the computer (the browser, a CAPTCHA, the desktop). One such task runs at a time. */
  readonly computer?: boolean;
  /** Runtime-owned follow-up (e.g. an unanswered-reply rescue): still reports back where asked, without creating a Macro task. */
  readonly internal?: boolean;
};

/** Whether the acknowledgement reached the conversation. */
export type Acknowledged = 'posted' | 'failed' | 'none';

/** Provided by the later area as `work`. */
export type Work = {
  /** Saves the task, then posts its acknowledgement. Throws, posting nothing, if it can't be saved. */
  readonly start: (
    request: WorkRequest
  ) => Promise<{ readonly id: string; readonly ack: Acknowledged }>;
  /** The tasks waiting, running or just finished, with their latest update, as text for a prompt. "None." if there is none. */
  readonly inFlight: () => Promise<string>;
};

/** Provided by the people area as `people`. */
export type People = {
  /** What the agent knows of these people (by Macro id), as text for a prompt. Empty if there is nothing. Never throws. */
  readonly cards: (
    ids: readonly string[],
    purpose: 'reply' | 'call',
    options?: {
      /** The conversation is the agent and that one person, alone (a DM, a 1:1 call). Only then is what they said in private shown. */
      readonly alone?: boolean;
    }
  ) => Promise<string>;
  /**
   * Records an interaction with people: each one in it is seen, with no
   * model, and then what they said is appraised. Returns at once; the work
   * happens later. Never throws.
   */
  readonly appraise: (exchange: {
    /** The channel, call or mail thread it happened in. */
    readonly channelId: string;
    readonly messages: readonly Said[];
    /** What else was said around it; the channel's recent history when left out. */
    readonly context?: readonly Said[];
    /** Its senders aren't proven (mail): they are seen, and nothing is appraised. */
    readonly unproven?: boolean;
  }) => void;
};

/**
 * A vault item's pinned use (the SDK's type): the https hosts (exact, or one
 * `*.` label) its value may go to, and how. Set when the agent stores the
 * item or first uses it; only a person can clear it.
 */
export type CredentialUse = SdkCredentialUse;

/** How a vault value is sent when the agent's code uses it as a credential: a bearer token, or the whole value of one header. */
export type CredentialScheme = CredentialUse['scheme'];

/** A vault item's kind (the SDK's type): agents use only logins and API credentials. */
export type ItemKind = VaultItemKind;

/** A field of a login or an API credential. */
export type SecretFieldName = 'username' | 'password' | 'key' | 'secret';

/** An item the agent stored, as the vault returned it: never its value. */
export type StoredSecret = {
  readonly teamId: string;
  readonly itemId: string;
  readonly name: string;
  readonly kind: ItemKind;
  readonly version: number;
  /** Its pinned use; null while unpinned. */
  readonly credentialUse: CredentialUse | null;
};

/** Where a value goes in the vault: a new login or API credential, or a field of one the agent may edit (a search hit). */
export type SecretTarget =
  | {
      readonly name: string;
      readonly kind: 'login' | 'api';
      readonly url?: string;
      /** Pins the new item's credential use at once. */
      readonly use?: CredentialUse;
    }
  | {
      readonly teamId: string;
      readonly itemId: string;
      readonly name: string;
      readonly kind: ItemKind;
      /** The version it was found at: the vault refuses to change an item that changed since. */
      readonly version?: number;
    };

/**
 * Provided by the secrets area as `storeSecret`, to the agent's own process:
 * stores a value it read (a token on a page) as `field` of `item`. The value
 * never reaches the agent; the stored item comes back.
 */
export type StoreSecret = (input: {
  readonly value: string;
  readonly field: SecretFieldName;
  readonly item: SecretTarget;
}) => Promise<{ readonly item: StoredSecret; readonly version: number }>;

/** A vault item to read a secret from inside the agent's own process. */
export type SecretLookupItem = {
  readonly teamId: string;
  readonly itemId: string;
  readonly name: string;
  readonly kind: ItemKind;
  /** The version it was found at: the vault refuses if the item changed since. */
  readonly version?: number;
};

/** What to disclose from the vault inside the agent's process: one field, or a one-time (TOTP) code. */
export type SecretLookup =
  | { readonly item: SecretLookupItem; readonly field: SecretFieldName }
  | { readonly item: SecretLookupItem; readonly code: true };

/**
 * Provided by the secrets area as `readSecret`, to the agent's own process:
 * discloses a secret field or TOTP code for direct injection into a browser
 * field (`fillSecret`). The value stays inside the agent's process and never
 * reaches scripts or the model.
 */
export type ReadSecret = (input: SecretLookup) => Promise<string>;
