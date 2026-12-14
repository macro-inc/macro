/**
 * Secrets: the team's vault in Macro, as the agent may use it. It finds
 * items by name, puts one field of one on the clipboard, makes and changes
 * its own, and asks the owner for the rest. No function here gives a value
 * back: a value goes from the vault to the clipboard, or from the clipboard
 * (or the agent's own input) to the vault, inside the script's process.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import { match } from 'ts-pattern';
import type { Base } from '../../context/index.ts';
import type {
  CredentialUse,
  SecretFieldName,
  SecretLookup,
  SecretTarget,
  StoredSecret,
} from '../../contracts.ts';
import { newPassword } from '../tools/secrets.ts';
import { logSeen } from '../work-log/index.ts';
import { addPending } from './access.ts';
import {
  clipboard as clipboardLimits,
  code,
  logStream,
  searchLimit,
} from './config.ts';
import type { SecretsPorts } from './ports.ts';
import { addAsked } from './requests.ts';
import type { Refusal } from './vault.ts';
import {
  type AccessStatus,
  type AgentKind,
  type AgentSearchHit,
  type CredentialNeed,
  type CredentialRequestState,
  fieldsOf,
  type ItemKind,
  type ItemSecret,
  type ItemSecretPatch,
  isAgentKind,
  kindFields,
  type Permission,
  type SecretField,
  selectorFor,
} from './wire.ts';

export type { SecretsPorts } from './ports.ts';

/** The parts of the context the secrets functions read. */
export type Needs = { readonly secrets: SecretsPorts } & Pick<
  Base,
  'disk' | 'join' | 'state' | 'log'
>;

/** An item in the team's vault, as a search finds it: never a value. */
export type SecretHit = {
  readonly teamId: string;
  readonly itemId: string;
  readonly name: string;
  readonly kind: ItemKind;
  readonly url: string | null;
  /** `usable`: copy away. `request_access`: ask with requestSecretAccess. `pending`: asked; you'll be woken. */
  readonly access: AccessStatus;
  readonly canUpdate: boolean;
  /** Its version when it was found: a copy or update of a changed item is refused, so search again. */
  readonly version: number;
  /** The fields copySecret can copy from it: a login's username and password, an API credential's key and secret, nothing of any other kind. */
  readonly fields: readonly SecretField[];
  /** The hosts its value may be sent to as a credential (httpRequest), and how; null until it is pinned. */
  readonly credentialUse: CredentialUse | null;
};

/** An item to act on: a search hit, or at least its ids, name and kind. */
export type SecretItem = Pick<
  SecretHit,
  'teamId' | 'itemId' | 'name' | 'kind'
> &
  Partial<Omit<SecretHit, 'teamId' | 'itemId' | 'name' | 'kind'>>;

/**
 * A secret to write: the text itself, which you then see; what is on the
 * clipboard, which you never do; or a new strong password made in your
 * running process, which you never see either.
 */
export type SecretInput =
  | string
  | { readonly fromClipboard: true }
  | { readonly generated: true };

const kindNames: Record<ItemKind, string> = {
  login: 'a login',
  api: 'an API credential',
  note: 'a note',
  card: 'a card',
  identity: 'an identity',
  verification_code: 'a verification code',
};

const agentKinds = 'only logins and API credentials';

/** What the agent is told when the vault refuses. Never anything the vault sent but its code. */
export const refusal = (
  refused: Refusal,
  {
    name,
    scope,
    doing,
    field,
    retryAfterMs,
  }: {
    readonly name: string;
    readonly scope: 'team' | 'item';
    readonly doing: string;
    readonly field?: SecretField;
    readonly retryAfterMs?: number;
  }
): string => {
  const minutes =
    retryAfterMs === undefined
      ? undefined
      : Math.max(1, Math.ceil(retryAfterMs / 60_000));
  const messages: Record<Refusal, string> = {
    unauthorized: 'the vault refused your Macro key',
    invalid_agent: "the vault doesn't admit you as an agent of your team",
    invalid_session_attribution:
      "the vault refused this wake's id, which the running agent sets: a bug in the agent, not something to retry",
    // The vault answers a feature that is off as it answers a missing item.
    not_found:
      scope === 'team'
        ? "secrets aren't turned on for this team"
        : `no secret "${name}" in your team's vault, or secrets aren't turned on for this team`,
    not_granted: `you have no access to "${name}": ask your owner for it with requestSecretAccess`,
    pending: `access to "${name}" is waiting on your owner's approval: you are woken when it is decided`,
    forbidden: `you may not ${doing} "${name}"`,
    invalid_request: `the vault refused the request to ${doing} "${name}" as malformed`,
    unsupported_kind: `agents can't use "${name}": ${agentKinds}`,
    credential_use_required: `"${name}" isn't pinned to any host yet: pin it with \`use\` on updateSecret, or use it once with httpRequest`,
    field_not_set: `"${name}" has no ${field ?? 'value in that field'}`,
    rate_limited: `you have asked for access too often: you can ask for "${name}" again ${minutes === undefined ? 'later' : `in about ${minutes} min`}`,
    version_conflict: `"${name}" changed since you last saw it: search for it again, and use the new hit`,
    vault_busy: 'the vault is busy: try again in a minute',
    vault_unavailable: 'the vault is unavailable right now: try again later',
    vault_not_provisioned:
      "your team's vault isn't set up yet: ask your owner to set it up, retrying won't help",
    vault_setting_up:
      "your team's vault is being set up: try again in a minute",
    vault_setup_failed:
      "your team's vault couldn't be set up: tell your owner, retrying won't help",
    vault_needs_recovery:
      "your team's vault needs repair: tell your owner, retrying won't help",
    unexpected: "the vault answered in a way this agent doesn't understand",
    unreachable: "the vault couldn't be reached",
  };
  return messages[refused];
};

const hitOf = (teamId: string, hit: AgentSearchHit): SecretHit => ({
  teamId,
  itemId: hit.id,
  name: hit.name,
  kind: hit.kind,
  url: hit.url,
  access: hit.access.status,
  canUpdate: hit.access.canUpdate,
  version: hit.version,
  fields: fieldsOf(hit.kind),
  credentialUse: hit.credentialUse ?? null,
});

/** One line in the secrets log: opaque ids, the selector and the outcome, never a name or value. */
const record = (
  context: Pick<Needs, 'log'>,
  entry: {
    readonly op: string;
    readonly item?: string;
    readonly selector?: string;
    readonly wake: string;
    readonly outcome: string;
  }
): Promise<void> => context.log.event(logStream, entry);

const unusableKind = (kind: ItemKind, doing: string): string =>
  `you can't ${doing} ${kindNames[kind]}: ${agentKinds}`;

const noSuchField = (kind: AgentKind, field: string): string =>
  `${kindNames[kind]} has no ${field}: its fields are ${kindFields[kind].join(', ')}`;

/**
 * The text of each field given, the clipboard's for the one that asks for
 * it, and a new password (`newPassword`, the one generator) for one that
 * asks to be generated. The clipboard holds one value, so at most one field
 * can come from it.
 */
const resolved = async <Field extends string>(
  { clipboard, random }: SecretsPorts,
  given: Readonly<Partial<Record<Field, SecretInput>>>,
  empty: (field: Field) => string
): Promise<Partial<Record<Field, string>>> => {
  const entries = Object.entries(given).filter(
    (entry): entry is [Field, SecretInput] => entry[1] !== undefined
  );
  const fromClipboard = entries.filter(
    ([, input]) => typeof input !== 'string' && 'fromClipboard' in input
  );
  if (fromClipboard.length > 1)
    throw new Error(
      'only one field can come from the clipboard: it holds one value'
    );
  const texts: Partial<Record<Field, string>> = {};
  for (const [field, input] of entries) {
    const text =
      typeof input === 'string'
        ? input
        : 'generated' in input
          ? newPassword(random)
          : await clipboard.take();
    if (text === '') throw new Error(empty(field));
    texts[field] = text;
  }
  return texts;
};

/**
 * Finds items in your team's vault by name: never their values.
 *
 * Each hit says whether you can use it (`access`): `usable` (copy it),
 * `request_access` (ask your owner with requestSecretAccess) or `pending`
 * (asked; you are woken when it is decided), and which `fields` copySecret
 * can copy. Pass a hit as `item` to the other functions. `query` matches
 * names; leave it out to list them. `limit` is 1 to 100, 50 by default.
 */
export const searchSecrets = async (
  context: Needs,
  { query, limit }: { readonly query?: string; readonly limit?: number } = {}
): Promise<readonly SecretHit[]> => {
  const most = limit ?? searchLimit.default;
  if (!Number.isInteger(most) || most < 1 || most > searchLimit.most)
    throw new Error(`limit: a whole number from 1 to ${searchLimit.most}`);
  const { vault } = context.secrets;
  const teamId = await vault.team();
  const answer = await vault.search(teamId, {
    query: (query ?? '').trim(),
    limit: most,
  });
  await record(context, {
    op: 'search',
    wake: answer.wake,
    outcome: answer.kind === 'ok' ? 'found' : answer.code,
  });
  if (answer.kind === 'refused')
    throw new Error(
      refusal(answer.code, { name: '', scope: 'team', doing: 'search' })
    );
  return answer.value.items.map((hit) => hitOf(teamId, hit));
};

/**
 * Discloses one field of a vault item inside the agent's process: validates
 * the kind and field, asks the vault, and records refusals. Callers finish by
 * logging the outcome and any `signIn` work-log entry via `noteDisclosed`.
 */
const discloseField = async (
  context: Needs,
  {
    item,
    field,
    op,
    doing,
  }: {
    readonly item: SecretItem;
    readonly field: SecretField;
    readonly op: 'copy' | 'fill';
    readonly doing: string;
  }
): Promise<{
  readonly value: string;
  readonly wake: string;
  readonly selector: string;
}> => {
  const { kind } = item;
  if (!isAgentKind(kind)) throw new Error(unusableKind(kind, `${doing} from`));
  const selector = selectorFor(kind, field);
  if (selector === undefined) throw new Error(noSuchField(kind, field));
  const { vault } = context.secrets;
  const answer = await vault.disclose(item.teamId, item.itemId, {
    selector,
    ...(item.version === undefined ? {} : { expectedVersion: item.version }),
  });
  const selectorText = `${selector.kind}.${selector.field}`;
  if (answer.kind === 'refused') {
    await record(context, {
      op,
      item: item.itemId,
      selector: selectorText,
      wake: answer.wake,
      outcome: answer.code,
    });
    throw new Error(
      refusal(answer.code, {
        name: item.name,
        scope: 'item',
        doing,
        field,
      })
    );
  }
  return {
    value: answer.value.value,
    wake: answer.wake,
    selector: selectorText,
  };
};

/**
 * Records a login password disclosure in the work log, written by this code,
 * never the model. A failed write is logged by the work log.
 */
const logSignInIfPassword = async (
  context: Needs,
  item: SecretItem,
  field: SecretField
): Promise<void> => {
  if (item.kind === 'login' && field === 'password')
    await logSeen(context.secrets.workLog, {
      kind: 'signIn',
      summary: `Used the saved login for ${item.name}`,
      detail: { item: item.itemId },
    });
};

/**
 * Discloses an item's current one-time (TOTP) code with enough remaining
 * validity (`code.spareMs`) to use immediately, retrying up to `code.attempts`.
 */
const discloseTotpCode = async (
  context: Needs,
  {
    item,
    op,
  }: {
    readonly item: SecretItem;
    readonly op: 'code' | 'fill_code';
  }
): Promise<{
  readonly code: string;
  readonly wake: string;
  readonly ttlMs: number;
}> => {
  const { vault, monotonic } = context.secrets;
  const entry = { op, item: item.itemId };
  // Timed from the first request, through every retry: the vault's validForMs
  // is as of its answer, and this side's share of the round trip is unknown.
  const sent = monotonic();
  let wake = '';
  for (let attempt = 0; attempt < code.attempts; attempt += 1) {
    const answer = await vault.totpCode(item.teamId, item.itemId);
    wake = answer.wake;
    if (answer.kind === 'refused') {
      await record(context, { ...entry, wake, outcome: answer.code });
      throw new Error(
        refusal(answer.code, {
          name: item.name,
          scope: 'item',
          doing: 'get a code for',
        })
      );
    }
    const elapsed = Math.ceil(monotonic() - sent);
    const left = answer.value.validForMs - elapsed;
    if (left < code.spareMs) continue;
    const ttlMs = Math.min(clipboardLimits.seconds * 1000, left - code.spareMs);
    return { code: answer.value.code, wake, ttlMs };
  }
  await record(context, { ...entry, wake, outcome: 'too_late' });
  throw new Error(
    `the code for "${item.name}" was too close to expiring to paste: try again`
  );
};

/**
 * Puts one field of an item on the computer's clipboard, to paste where it
 * is needed (for browser fields, prefer the browser's `fillSecret`). You never
 * see the value; this returns only "Copied <name> <field>".
 *
 * `field` is one of the item's `fields`: a login's `username` or `password`,
 * an API credential's `key` or `secret`. Nothing else can be copied. The
 * clipboard holds it for 20 seconds or until another copy replaces it. Paste
 * it with the computer's paste keys (ctrl+v) into the focused field. An item
 * you created is always usable; any other needs your owner's approval once
 * (requestSecretAccess).
 */
export const copySecret = async (
  context: Needs,
  { item, field }: { readonly item: SecretItem; readonly field: SecretField }
): Promise<`Copied ${string}`> => {
  const { value, wake, selector } = await discloseField(context, {
    item,
    field,
    op: 'copy',
    doing: 'copy',
  });
  await context.secrets.clipboard.put(value);
  await record(context, {
    op: 'copy',
    item: item.itemId,
    selector,
    wake,
    outcome: 'copied',
  });
  await logSignInIfPassword(context, item, field);
  return `Copied ${item.name} ${field}`;
};

/**
 * Puts an item's current one-time (TOTP) code on the clipboard, as
 * copySecret does a field (for browser fields, prefer the browser's
 * `fillSecret`). You never see the code or its seed; this returns
 * "Copied code for <name>, valid for about N s": the clipboard holds it that
 * long (or until replaced), and no longer than the code is good for,
 * so paste it straight away.
 */
export const copySecretCode = async (
  context: Needs,
  { item }: { readonly item: SecretItem }
): Promise<`Copied code for ${string}`> => {
  const disclosed = await discloseTotpCode(context, { item, op: 'code' });
  await context.secrets.clipboard.put(disclosed.code, disclosed.ttlMs);
  await record(context, {
    op: 'code',
    item: item.itemId,
    wake: disclosed.wake,
    outcome: 'copied',
  });
  return `Copied code for ${item.name}, valid for about ${Math.floor(disclosed.ttlMs / 1000)} s`;
};

/** A new item's kind and secret: a login's password (and username), or an API credential's secret (and key). */
export type NewSecret =
  | {
      readonly kind: 'login';
      readonly username?: SecretInput;
      readonly password: SecretInput;
    }
  | {
      readonly kind: 'api';
      readonly key?: SecretInput;
      readonly secret: SecretInput;
    };

/**
 * Stores a new item in your team's vault, which you can use at once.
 *
 * `kind` is `login` (a `password`, and a `username` if it has one) or `api`
 * (a `secret`, and a `key` if it has one). Each is the text itself, which
 * is then visible to you and in your transcript; `{ generated: true }` for
 * a new strong password made for you (signing up somewhere: create the
 * login first, then copySecret its password and paste it into the form);
 * or `{ fromClipboard: true }` for what is on the clipboard (a password a
 * page generated, copied there), one field at most. Neither of the last
 * two passes through you. Returns the new item and its version, never a
 * value.
 */
export const createSecret = async (
  context: Needs,
  input: {
    readonly name: string;
    readonly url?: string;
    /** Pins the hosts (and scheme) its value may be sent to as a credential: httpRequest uses it at once. */
    readonly use?: CredentialUse;
  } & NewSecret
): Promise<{ readonly item: SecretHit; readonly version: number }> => {
  const named = input.name.trim();
  if (named === '') throw new Error('name: empty');
  const empty = (field: string) => `${field}: empty`;
  const secret: ItemSecret =
    input.kind === 'login'
      ? await (async () => {
          const { username, password } = await resolved(
            context.secrets,
            { username: input.username, password: input.password },
            empty
          );
          if (password === undefined) throw new Error(empty('password'));
          return {
            kind: 'login' as const,
            ...(username === undefined ? {} : { username }),
            password,
          };
        })()
      : await (async () => {
          const { key, secret } = await resolved(
            context.secrets,
            { key: input.key, secret: input.secret },
            empty
          );
          if (secret === undefined) throw new Error(empty('secret'));
          return {
            kind: 'api' as const,
            ...(key === undefined ? {} : { key }),
            secret,
          };
        })();
  const { vault } = context.secrets;
  const teamId = await vault.team();
  const answer = await vault.create(teamId, {
    name: named,
    url: input.url ?? null,
    secret,
    ...(input.use === undefined ? {} : { use: input.use }),
  });
  if (answer.kind === 'refused') {
    await record(context, {
      op: 'create',
      wake: answer.wake,
      outcome: answer.code,
    });
    throw new Error(
      refusal(answer.code, { name: named, scope: 'team', doing: 'create' })
    );
  }
  const item = hitOf(teamId, answer.value.item);
  await record(context, {
    op: 'create',
    item: item.itemId,
    wake: answer.wake,
    outcome: 'created',
  });
  return { item, version: answer.value.version };
};

/**
 * Changes an item you may edit: one you created, or one your owner gave you
 * edit access to.
 *
 * Give any of its fields (a login's `username` and `password`, an API
 * credential's `key` and `secret`), each as in createSecret, and a new
 * `name` or `url`. A field you leave out stays as it is; none can be
 * cleared. `item` is a hit from searchSecrets (or what createSecret or
 * updateSecret returned): its `version` is the one you saw, and the vault
 * refuses to change an item that has changed since, so search again.
 * Returns the item at its new version.
 */
export const updateSecret = async (
  context: Needs,
  {
    item,
    name,
    url,
    use,
    ...fields
  }: {
    readonly item: SecretItem;
    readonly username?: SecretInput;
    readonly password?: SecretInput;
    readonly key?: SecretInput;
    readonly secret?: SecretInput;
    readonly name?: string;
    readonly url?: string | null;
    /** Pins the hosts (and scheme) its value may be sent to as a credential; a pin can't be changed once set. */
    readonly use?: CredentialUse;
  }
): Promise<{ readonly item: SecretHit; readonly version: number }> => {
  const { kind, version: expectedVersion } = item;
  if (!isAgentKind(kind)) throw new Error(unusableKind(kind, 'change'));
  const own: readonly string[] = kindFields[kind];
  const given = Object.entries(fields).filter(
    ([, input]) => input !== undefined
  );
  const foreign = given.find(([field]) => !own.includes(field));
  if (foreign !== undefined) throw new Error(noSuchField(kind, foreign[0]));
  if (
    given.length === 0 &&
    name === undefined &&
    url === undefined &&
    use === undefined
  )
    throw new Error(
      `nothing to change: give ${[...own, 'name', 'url'].join(', ')} or use`
    );
  if (name !== undefined && name.trim() === '') throw new Error('name: empty');
  if (expectedVersion === undefined)
    throw new Error(
      `search for "${item.name}" first: an update says which version it changes, so it can't overwrite a change you haven't seen`
    );
  const texts = await resolved(
    context.secrets,
    fields,
    (field) => `${field}: empty (a field can't be cleared)`
  );
  const secretPatch: ItemSecretPatch | undefined =
    Object.keys(texts).length === 0
      ? undefined
      : kind === 'login'
        ? {
            kind,
            ...(texts.username === undefined
              ? {}
              : { username: texts.username }),
            ...(texts.password === undefined
              ? {}
              : { password: texts.password }),
          }
        : {
            kind,
            ...(texts.key === undefined ? {} : { key: texts.key }),
            ...(texts.secret === undefined ? {} : { secret: texts.secret }),
          };
  const metadataPatch =
    name === undefined && url === undefined
      ? undefined
      : {
          ...(name === undefined ? {} : { name: name.trim() }),
          ...(url === undefined ? {} : { url }),
        };
  const answer = await context.secrets.vault.update(item.teamId, item.itemId, {
    expectedVersion,
    ...(secretPatch === undefined ? {} : { secretPatch }),
    ...(metadataPatch === undefined ? {} : { metadataPatch }),
    ...(use === undefined ? {} : { use }),
  });
  const entry = { op: 'update', item: item.itemId };
  if (answer.kind === 'refused') {
    await record(context, {
      ...entry,
      wake: answer.wake,
      outcome: answer.code,
    });
    throw new Error(
      refusal(answer.code, { name: item.name, scope: 'item', doing: 'change' })
    );
  }
  await record(context, { ...entry, wake: answer.wake, outcome: 'updated' });
  return {
    item: hitOf(item.teamId, answer.value.item),
    version: answer.value.version,
  };
};

/**
 * Asks your owner for an item you can't use yet: they get a one-click
 * approval, and you are woken when they decide. Returns "Requested" (also
 * when you had already asked), or "Already usable".
 *
 * `permission` is `view` (copy it; the default) or `edit` (also change it).
 * Say in the conversation what you need it for, so your owner knows.
 */
export const requestSecretAccess = async (
  context: Needs,
  {
    item,
    permission,
  }: { readonly item: SecretItem; readonly permission?: Permission }
): Promise<'Requested' | 'Already usable'> => {
  const { vault, polling } = context.secrets;
  const answer = await vault.requestAccess(
    item.teamId,
    item.itemId,
    permission ?? 'view'
  );
  const entry = { op: 'request', item: item.itemId };
  if (answer.kind === 'refused') {
    await record(context, {
      ...entry,
      wake: answer.wake,
      outcome: answer.code,
    });
    throw new Error(
      refusal(answer.code, {
        name: item.name,
        scope: 'item',
        doing: 'ask for',
        retryAfterMs: answer.retryAfterMs,
      })
    );
  }
  if (answer.value.access.status === 'usable') {
    await record(context, { ...entry, wake: answer.wake, outcome: 'usable' });
    return 'Already usable';
  }
  await addPending(context, {
    teamId: item.teamId,
    itemId: item.itemId,
    name: item.name,
    revision: answer.value.revision,
  });
  await polling.ensure();
  await record(context, { ...entry, wake: answer.wake, outcome: 'requested' });
  return 'Requested';
};

/** The longest purpose a request card shows. */
const purposeMost = 500;

/** A site as the host a credential is for: a URL's host, or a host as given. */
const hostOf = (site: string | undefined): string | null => {
  const given = site?.trim() ?? '';
  if (given === '') return null;
  const host = URL.canParse(given)
    ? new URL(given).hostname
    : URL.canParse(`https://${given}`)
      ? new URL(`https://${given}`).hostname
      : '';
  if (host === '' || !host.includes('.'))
    throw new Error('site: not a website or host');
  return host.toLowerCase();
};

/** What a request card came to when it was posted. */
export type Requested = {
  readonly requestId: string;
  /**
   * `open`: posted; you are woken when someone answers. `answered`: already
   * answered (`item` is usable now). `pending_review`: picked, waiting on the
   * item's reviewers. `declined` or `expired`: ask again only if you still need it.
   */
  readonly status: CredentialRequestState['status'];
  /** The answer's vault item, never its value. */
  readonly item: CredentialRequestState['item'];
  readonly expiresAt: string;
  /** The conversation the card is in, as a link to give people. */
  readonly link: string;
};

/**
 * Asks the people in a conversation for something only a person can give
 * you, with a card in `channelId` (the channel or DM you are talking in).
 * `kind` is `credential`: a login, a payment card, a one-time code or an API
 * key (`need`) for `site`, saved in your team's vault. People pick an item
 * or enter a new one on the card; you never see its value, only the item,
 * which you then use through your vault functions. `purpose` is shown on the
 * card as your words (at most 500 characters): say plainly what it is for.
 *
 * It returns at once, with the request's id, its status and the
 * conversation's link: you are woken when someone answers, declines, or the
 * card expires (a day), and then tell that conversation what came of it. Asking again for the same need and site in the same
 * conversation answers with the card already open.
 */
export const requestFromPeople = async (
  context: Needs,
  {
    kind,
    need,
    site,
    purpose,
    channelId,
  }: {
    readonly kind: 'credential';
    readonly need: CredentialNeed;
    readonly site?: string;
    readonly purpose: string;
    readonly channelId: string;
  }
): Promise<Requested> => {
  if (kind !== 'credential') throw new Error('kind: only credential');
  const said = purpose.trim();
  if (said === '') throw new Error('purpose: say what it is for');
  if (said.length > purposeMost)
    throw new Error(`purpose: at most ${purposeMost} characters`);
  if (channelId.trim() === '') throw new Error('channelId: empty');
  const host = hostOf(site);
  const { vault, polling } = context.secrets;
  const teamId = await vault.team();
  const answer = await vault.requestCredential(teamId, {
    channelId,
    need,
    host,
    purpose: said,
  });
  if (answer.kind === 'refused') {
    await record(context, {
      op: 'credential_request',
      wake: answer.wake,
      outcome: answer.code,
    });
    throw new Error(
      match(answer.code)
        .with(
          'not_found',
          () =>
            "you aren't in that conversation, or secrets aren't turned on for this team: ask where you are a member"
        )
        .with('rate_limited', () => {
          const minutes = Math.max(
            1,
            Math.ceil((answer.retryAfterMs ?? 60_000) / 60_000)
          );
          return `you have posted too many request cards: try again in about ${minutes} min`;
        })
        .otherwise((code) =>
          refusal(code, {
            name: 'a request card',
            scope: 'team',
            doing: 'post',
          })
        )
    );
  }
  const { requestId, status, item, expiresAt } = answer.value;
  const link = await context.secrets.link(channelId);
  if (status === 'open' || status === 'pending_review') {
    await addAsked(context, {
      teamId,
      requestId,
      channelId,
      need,
      host,
      purpose: said,
      link,
    });
    await polling.ensure();
  }
  await record(context, {
    op: 'credential_request',
    item: requestId,
    wake: answer.wake,
    outcome: status,
  });
  return { requestId, status, item, expiresAt, link };
};

/**
 * Stores a value the agent's own process read (a token on a page, by its
 * ref) as `field` of a new item or of one the agent may edit, through
 * createSecret or updateSecret. The value never reaches the agent; this is
 * not a capability function, since a script would have to hold the value.
 */
export const storeSecret = async (
  context: Needs,
  {
    value,
    field,
    item,
  }: {
    readonly value: string;
    readonly field: SecretFieldName;
    readonly item: SecretTarget;
  }
): Promise<{ readonly item: StoredSecret; readonly version: number }> => {
  if (value === '') throw new Error('that element holds no value to store');
  if ('itemId' in item)
    return updateSecret(context, {
      item: {
        teamId: item.teamId,
        itemId: item.itemId,
        name: item.name,
        kind: item.kind,
        ...(item.version === undefined ? {} : { version: item.version }),
      },
      ...match(field)
        .with('username', () => ({ username: value }))
        .with('password', () => ({ password: value }))
        .with('key', () => ({ key: value }))
        .with('secret', () => ({ secret: value }))
        .exhaustive(),
    });
  const named = { name: item.name, url: item.url, use: item.use };
  return match({ kind: item.kind, field })
    .with({ kind: 'api', field: 'secret' }, () =>
      createSecret(context, { ...named, kind: 'api', secret: value })
    )
    .with({ kind: 'login', field: 'password' }, () =>
      createSecret(context, { ...named, kind: 'login', password: value })
    )
    .otherwise(() => {
      throw new Error(
        `a new ${item.kind === 'api' ? 'API credential is created with its secret' : 'login is created with its password'}: save that first, then the ${field} into the item it returns`
      );
    });
};

/**
 * Discloses a secret field or one-time (TOTP) code inside the agent's own
 * process so the browser can inject it directly (`fillSecret`) without the
 * value ever reaching a script, the model, or the clipboard. Not a capability
 * function: scripts call `fillSecret` in the browser module instead.
 */
export const readSecret = async (
  context: Needs,
  input: SecretLookup
): Promise<string> => {
  if ('code' in input) {
    const disclosed = await discloseTotpCode(context, {
      item: input.item,
      op: 'fill_code',
    });
    await record(context, {
      op: 'fill_code',
      item: input.item.itemId,
      wake: disclosed.wake,
      outcome: 'disclosed',
    });
    return disclosed.code;
  }
  const { value, wake, selector } = await discloseField(context, {
    item: input.item,
    field: input.field,
    op: 'fill',
    doing: 'fill',
  });
  await record(context, {
    op: 'fill',
    item: input.item.itemId,
    selector,
    wake,
    outcome: 'disclosed',
  });
  await logSignInIfPassword(context, input.item, input.field);
  return value;
};

export const secretsModule = module({
  name: 'secrets',
  summary:
    "Your team's vault: find items by name, fill them into browser fields (fillSecret) or copy a field or code to the clipboard, store and change your own, and ask your owner for the rest. You never see a value.",
  docs: [
    "Search first, and pass a hit as `item`. Only logins (username, password) and API credentials (key, secret) can be filled, copied or written; other kinds show in search only. Nothing returns a value: for browser fields, prefer the browser capability's `fillSecret` directly. For non-browser desktop fields, `copySecret` and `copySecretCode` put it on the computer clipboard for 20 seconds (a code for less, as it says, or until replaced), so copy right before you paste with ctrl+v into the field that needs it.",
    "Items you create are usable at once. Anything else needs your owner's approval once: requestSecretAccess, and you are woken when they decide.",
    'No item to find? requestFromPeople posts a card in the conversation asking for a login, card, code or API key; you are woken with the item they pick or enter, never its value.',
    'A new login (signing up somewhere) gets its password as { generated: true }: made for you, never seen, and never improvised by you or a page of yours. Create the login first, then use `fillSecret` (or `copySecret` outside the browser) for its password in the form. To store a secret a page showed or generated, use `saveToVault` by ref in the browser, or copy it there and give that field as { fromClipboard: true }, so it never passes through you.',
  ].join('\n\n'),
  file: import.meta.path,
  functions: {
    searchSecrets,
    copySecret,
    copySecretCode,
    createSecret,
    updateSecret,
    requestSecretAccess,
    requestFromPeople,
  },
});

export const secretsCapabilities = behavior<Needs>().capability(secretsModule);
