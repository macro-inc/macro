import { v7 as uuidv7 } from 'uuid';
import type {
  PasswordAgentAccessRequestState,
  PasswordAgentCredential,
  PasswordAgentErrorCode,
  PasswordAgentItemAccess,
  PasswordAgentSearchHit,
  PasswordAgentSecretPatch,
  PasswordAgentSecretSelector,
  PasswordCredentialUse,
  PasswordItemKind,
  PasswordPermission,
} from '../../../generated/storage/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { Team } from '../teams/team';

/**
 * The one agent wake (a single agent query) a vault call is attributed to:
 * a UUIDv7 the agent's runtime mints per wake. It is untrusted correlation for
 * audit, never authorization, and is never kept across wakes.
 */
export interface AgentWake {
  /** The wake's UUIDv7. */
  wake: string;
}

/**
 * The agent process a credential fetch is attributed to, between wakes: a
 * UUIDv7 the agent's runtime mints once per process start. The vault accepts
 * it on the credential fetch only, for up to 30 days.
 */
export interface AgentRun {
  /** The process's UUIDv7. */
  runId: string;
}

/** What an agent vault call is attributed to: a wake, or the agent process. */
export type AgentAttribution = AgentWake | AgentRun;

/**
 * Where and how an item's value may be sent when the agent's runtime uses it
 * as a credential: one to five https hosts, and bearer or one named header.
 * Pinned once per item; an agent cannot change it.
 */
export type CredentialUse = PasswordCredentialUse;

/** Why the vault refused an agent call: the error body's `code`. */
export type VaultRefusalCode = PasswordAgentErrorCode;

/** An item's stored kind; agents use only `login` and `api`. */
export type VaultItemKind = PasswordItemKind;

/** A credential value for the agent runtime's in-memory cache; never for model context, logs or disk. */
export type FetchedCredential = PasswordAgentCredential;

/** One field of a login or API credential an agent may copy. */
export type SecretSelector = PasswordAgentSecretSelector;

/** One disclosed field, for the agent's clipboard; never for model context. */
export interface DisclosedSecret {
  /** The field's value. */
  value: string;
  /** The committed version it was read from. */
  version: number;
  /** The field that was disclosed. */
  selector: SecretSelector;
}

/** A verification code with its conservative remaining lifetime. */
export interface VerificationCode {
  /** The current code. */
  code: string;
  /** Conservative usable-until time on the server clock. */
  expiresAt: string;
  /** Code period in seconds. */
  periodSeconds: number;
  /**
   * Milliseconds the server measured until `expiresAt`. Subtract the whole
   * time since the request was sent, rounded up, before using the code.
   */
  validForMs: number;
}

/** An agent's access request on one item. */
export interface AgentAccessRequest {
  /** Request lifecycle; `none` when the agent has never requested. */
  status: PasswordAgentAccessRequestState['status'];
  /** Requested permission, when a request exists. */
  permission?: PasswordPermission;
  /** Request revision; 0 when none exists. */
  revision: number;
  /** The agent's current access to the item. */
  access: PasswordAgentItemAccess;
  /** Last transition time, when a request exists. */
  updatedAt?: string;
}

/** The wire headers of every agent vault call; mutations also carry the CSRF header. */
export function vaultHeaders(attribution: AgentWake): {
  'X-Macro-Agent-Session-Id': string;
  'X-Macro-Passwords': string;
} {
  return {
    'X-Macro-Agent-Session-Id': attribution.wake,
    'X-Macro-Passwords': '1',
  };
}

/**
 * The wire headers of a credential fetch: the delivery header, which the
 * agent's relay strips so that no script can send it, and either the wake or
 * the run it belongs to.
 */
export function credentialHeaders(attribution: AgentAttribution): {
  'X-Macro-Credential-Delivery': string;
  'X-Macro-Passwords': string;
  'X-Macro-Agent-Session-Id'?: string;
  'X-Macro-Agent-Run-Id'?: string;
} {
  const attributed =
    'wake' in attribution
      ? { 'X-Macro-Agent-Session-Id': attribution.wake }
      : { 'X-Macro-Agent-Run-Id': attribution.runId };
  return {
    'X-Macro-Credential-Delivery': '1',
    'X-Macro-Passwords': '1',
    ...attributed,
  };
}

/**
 * A team vault item as seen by the authenticated agent, for one wake (or, for
 * a credential fetch only, one agent process). Search hits carry metadata
 * only; values are disclosed one field at a time.
 *
 * @mcp-exclude Agent vault values must reach only the agent's secrets capability, never model context.
 */
export class PasswordItem<Attribution extends AgentAttribution = AgentWake> {
  private constructor(
    private readonly client: MacroClient,
    /** The team that owns the item. */
    readonly team: Team,
    private readonly attribution: Attribution,
    /** The item's id. */
    readonly id: string,
    private hit?: PasswordAgentSearchHit,
  ) {}

  /** A handle to an item from a search hit or write result. */
  static fromHit<Attribution extends AgentAttribution>(
    client: MacroClient,
    team: Team,
    attribution: Attribution,
    hit: PasswordAgentSearchHit,
  ): PasswordItem<Attribution> {
    return new PasswordItem(client, team, attribution, hit.id, hit);
  }

  /**
   * A handle to an item by id, without metadata until a write returns it. A
   * handle attributed to a run has no wake-only method: it can only be given
   * to `fetchCredential`.
   */
  static byId<Attribution extends AgentAttribution>(
    client: MacroClient,
    team: Team,
    attribution: Attribution,
    id: string,
  ): PasswordItem<Attribution> {
    return new PasswordItem(client, team, attribution, id);
  }

  /** Display name, when this handle came from a search or write. */
  get name(): string | undefined {
    return this.hit?.name;
  }

  /** Stored kind, when known. */
  get kind(): PasswordItemKind | undefined {
    return this.hit?.kind;
  }

  /** Website URL, when known. */
  get url(): string | undefined {
    return this.hit?.url ?? undefined;
  }

  /** Committed version, when known. */
  get version(): number | undefined {
    return this.hit?.version;
  }

  /** The agent's access when this handle was read; recomputed by every call. */
  get access(): PasswordAgentItemAccess | undefined {
    return this.hit?.access;
  }

  /**
   * The item's pinned credential use when this handle was read: `null` while
   * it is unpinned, `undefined` when not known.
   */
  get credentialUse(): CredentialUse | null | undefined {
    return this.hit === undefined
      ? undefined
      : (this.hit.credentialUse ?? null);
  }

  private path(): { team: string; item: string } {
    return { team: this.team.id, item: this.id };
  }

  /**
   * Disclose one field for copying. Values never belong in model context.
   *
   * @experimental enable-passwords-v1
   * @experimental enable-agent-teammates
   * @readonly
   */
  async disclose(
    this: PasswordItem<AgentWake>,
    selector: SecretSelector,
    opts?: {
      /** Fail with `version_conflict` unless this is the committed version. */
      expectedVersion?: number;
    },
  ): Promise<DisclosedSecret> {
    return unwrap(
      await this.client.storage.passwordsAgentDisclose({
        path: this.path(),
        headers: vaultHeaders(this.attribution),
        body: {
          selector,
          purpose: 'copy',
          expectedVersion: opts?.expectedVersion ?? null,
        },
      }),
    );
  }

  /**
   * The current verification code of a login or verification-code item.
   *
   * @experimental enable-passwords-v1
   * @experimental enable-agent-teammates
   * @readonly
   */
  async verificationCode(
    this: PasswordItem<AgentWake>,
  ): Promise<VerificationCode> {
    return unwrap(
      await this.client.storage.passwordsAgentTotpCode({
        path: this.path(),
        headers: vaultHeaders(this.attribution),
        body: { purpose: 'copy' },
      }),
    );
  }

  /**
   * Replace supplied fields of a login or API item at `expectedVersion`.
   * Notes and custom fields are kept exactly. A retry with the same
   * `operationId` returns the accepted result.
   *
   * @experimental enable-passwords-v1
   * @experimental enable-agent-teammates
   * @destructive
   */
  async update(
    this: PasswordItem<AgentWake>,
    opts: {
      expectedVersion: number;
      secret?: PasswordAgentSecretPatch;
      name?: string;
      /** `null` clears the URL. */
      url?: string | null;
      /**
       * Pins where and how the item may be used as a credential. Refused with
       * `forbidden` when the item is pinned to a different use; the same use is
       * a no-op.
       */
      use?: CredentialUse;
      /** UUIDv7 stable across retries of this update; generated when omitted. */
      operationId?: string;
    },
  ): Promise<PasswordItem> {
    const metadata =
      opts.name === undefined && opts.url === undefined
        ? null
        : { name: opts.name ?? null, url: opts.url };
    const result = unwrap(
      await this.client.storage.passwordsAgentUpdate({
        path: this.path(),
        headers: vaultHeaders(this.attribution),
        body: {
          operationId: opts.operationId ?? uuidv7(),
          expectedVersion: opts.expectedVersion,
          secretPatch: opts.secret ?? null,
          metadataPatch: metadata,
          use: opts.use ?? null,
        },
      }),
    );
    this.hit = result.item;
    return this;
  }

  /**
   * Enroll a base32 verification-code seed on a login item this agent created.
   *
   * @experimental enable-passwords-v1
   * @experimental enable-agent-teammates
   * @write
   */
  async setVerificationSeed(
    this: PasswordItem<AgentWake>,
    opts: {
      seed: string;
      expectedVersion: number;
      /** UUIDv7 naming this enrollment, stable across retries; generated when omitted. */
      operationId?: string;
    },
  ): Promise<void> {
    unwrap(
      await this.client.storage.passwordsAgentSetTotp({
        path: this.path(),
        headers: vaultHeaders(this.attribution),
        body: {
          operationId: opts.operationId ?? uuidv7(),
          expectedVersion: opts.expectedVersion,
          seed: opts.seed,
        },
      }),
    );
  }

  /**
   * Ask the item's managers for access; deduplicated while pending.
   *
   * @experimental enable-passwords-v1
   * @experimental enable-agent-teammates
   * @write
   */
  async requestAccess(
    this: PasswordItem<AgentWake>,
    permission: PasswordPermission,
  ): Promise<AgentAccessRequest> {
    return toRequest(
      unwrap(
        await this.client.storage.passwordsAgentRequestAccess({
          path: this.path(),
          headers: vaultHeaders(this.attribution),
          body: { permission },
        }),
      ),
    );
  }

  /**
   * This agent's own request state for the item.
   *
   * @experimental enable-passwords-v1
   * @experimental enable-agent-teammates
   * @readonly
   */
  async accessRequest(
    this: PasswordItem<AgentWake>,
  ): Promise<AgentAccessRequest> {
    return toRequest(
      unwrap(
        await this.client.storage.passwordsAgentMyRequest({
          path: this.path(),
          headers: { 'X-Macro-Agent-Session-Id': this.attribution.wake },
        }),
      ),
    );
  }
}

function toRequest(state: PasswordAgentAccessRequestState): AgentAccessRequest {
  return {
    status: state.status,
    permission: state.permission ?? undefined,
    revision: state.revision,
    access: state.access,
    updatedAt: state.updatedAt ?? undefined,
  };
}
