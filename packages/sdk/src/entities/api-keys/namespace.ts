import { MacroError, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { rejectUnknownOptions } from '../../utils/options';
import { UserApiKey } from './api-key';

/** Options for minting a user API key. */
export interface CreateUserApiKeyOptions {
  /** User-facing name for the key. */
  name: string;
  /** Optional expiration timestamp (ISO-8601 string or Date). Omit for a key that never expires. */
  expiresAt?: Date | string;
}

const CREATE_API_KEY_OPTIONS = {
  name: true,
  expiresAt: true,
} as const;

function serializeExpiresAt(
  value: Date | string | undefined,
): string | undefined {
  if (value === undefined) return undefined;
  if (value instanceof Date) {
    if (Number.isNaN(value.getTime())) {
      throw new MacroError('apiKeys.create: `expiresAt` must be a valid Date.');
    }
    return value.toISOString();
  }
  return value;
}

/**
 * User API key management.
 *
 * @routing Use when creating, listing or revoking the user's API keys; not bot credentials.
 */
export class ApiKeyNamespace {
  constructor(private readonly client: MacroClient) {}

  /** Construct a lazy key handle. */
  byId(id: string): UserApiKey {
    return UserApiKey.byId(this.client, id);
  }

  /**
   * List metadata for the caller's API keys.
   *
   * @readonly
   */
  async list(): Promise<UserApiKey[]> {
    return unwrap(await this.client.storage.listUserApiKeys()).keys.map((k) =>
      UserApiKey.from(this.client, k),
    );
  }

  /**
   * Create a key; refused to an agent's program (ExecuteCode, a routine), so
   * there have the user create one in Macro's settings. Save the secret now;
   * it cannot be retrieved later.
   *
   * @write
   */
  async create(
    input: string | CreateUserApiKeyOptions,
  ): Promise<{ key: UserApiKey; secret: string }> {
    let name: string;
    let expiresAt: string | undefined;
    if (typeof input === 'string') {
      name = input;
    } else if (input !== null && typeof input === 'object') {
      rejectUnknownOptions('apiKeys.create', input, CREATE_API_KEY_OPTIONS);
      name = input.name;
      expiresAt = serializeExpiresAt(input.expiresAt);
    } else {
      throw new MacroError(
        'apiKeys.create: expected a key name string or { name, expiresAt } options object.',
      );
    }
    const record = unwrap(
      await this.client.storage.createUserApiKey({
        body: { name, ...(expiresAt !== undefined ? { expiresAt } : {}) },
      }),
    );
    return { key: UserApiKey.from(this.client, record), secret: record.key };
  }

  /**
   * Exchange an email address for a Macro API token, subject to server
   * authorization; refused to an agent's program (ExecuteCode, a routine).
   *
   * @write
   */
  async tokenForEmail(email: string) {
    return unwrap(await this.client.auth.macroApiToken({ query: { email } }));
  }
}
