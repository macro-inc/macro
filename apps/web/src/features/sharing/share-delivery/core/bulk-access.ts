import type { Result } from 'neverthrow';
import {
  type ChannelAccessLevel,
  type ItemKey,
  itemKey,
  parseChannelAccessLevel,
  type ShareItemRef,
  type ShareKind,
} from './share-item';

/** Who an item is shared with: a channel (a DM is one) or a person granted it directly. */
export type Recipient =
  | { readonly t: 'channel'; readonly id: string }
  | { readonly t: 'person'; readonly id: string };

declare const recipientKeyBrand: unique symbol;

export type RecipientKey = string & { readonly [recipientKeyBrand]: true };

export function recipientKey(recipient: Recipient): RecipientKey {
  return `${recipient.t}:${recipient.id}` as RecipientKey;
}

export type LinkScope = 'PUBLIC' | 'TEAM';

/** The parts of an item's sharing a bulk change can turn off. */
export type ItemAccess = {
  readonly channels: ReadonlyMap<string, ChannelAccessLevel>;
  readonly people: ReadonlyMap<string, ChannelAccessLevel>;
  readonly link: LinkScope | undefined;
  readonly team: boolean;
};

type AccessControls = {
  readonly channels: boolean;
  /** People granted access directly, as an approved access request does. */
  readonly people: boolean;
  readonly link: boolean;
  readonly team: boolean;
};

const ALL_CONTROLS = {
  channels: true,
  people: true,
  link: true,
  team: true,
} as const satisfies AccessControls;

const NO_CONTROLS = {
  channels: false,
  people: false,
  link: false,
  team: false,
} as const satisfies AccessControls;

// The single-item Share dialog offers the same controls per kind.
const ACCESS_CONTROLS = {
  document: ALL_CONTROLS,
  chat: ALL_CONTROLS,
  call: ALL_CONTROLS,
  agent_session: ALL_CONTROLS,
  project: { ...ALL_CONTROLS, link: false },
  database: { ...ALL_CONTROLS, link: false },
  email: { ...ALL_CONTROLS, link: false, team: false },
  // A form's public link is its audience, set on the form.
  form: { ...NO_CONTROLS, channels: true },
  initiative: NO_CONTROLS,
  crm_pipeline: NO_CONTROLS,
  foreign: NO_CONTROLS,
} as const satisfies Record<ShareKind, AccessControls>;

export function accessControls(kind: ShareKind): AccessControls {
  return ACCESS_CONTROLS[kind];
}

export function hasAccessControls(kind: ShareKind): boolean {
  const controls: AccessControls = ACCESS_CONTROLS[kind];
  return controls.channels || controls.people || controls.link || controls.team;
}

/** An item's share settings as its owning service returns them. */
export type SharePolicyRead = {
  readonly channelSharePermissions?:
    | readonly {
        readonly channel_id: string;
        readonly access_level: string;
      }[]
    | null;
  readonly linkShare?: string | null;
  readonly teamShareAccessLevel?: string | null;
};

export type DirectGrantRead = {
  readonly userId: string;
  readonly accessLevel: string;
};

/** Keeps the settings `kind` lets a bulk change turn off; the owner is never a recipient. */
export function readItemAccess(
  kind: ShareKind,
  policy: SharePolicyRead | null | undefined,
  grants: readonly DirectGrantRead[] | undefined,
  ownerId: string
): ItemAccess {
  const controls = accessControls(kind);
  const channels = controls.channels
    ? (policy?.channelSharePermissions ?? []).flatMap(
        ({ channel_id, access_level }): [string, ChannelAccessLevel][] => {
          const level = parseChannelAccessLevel(access_level);
          return level ? [[channel_id, level]] : [];
        }
      )
    : [];
  const people = controls.people
    ? (grants ?? []).flatMap(
        ({ userId, accessLevel }): [string, ChannelAccessLevel][] => {
          const level = parseChannelAccessLevel(accessLevel);
          return level && userId !== ownerId ? [[userId, level]] : [];
        }
      )
    : [];
  const link =
    controls.link &&
    (policy?.linkShare === 'PUBLIC' || policy?.linkShare === 'TEAM')
      ? policy.linkShare
      : undefined;
  const team =
    controls.team &&
    parseChannelAccessLevel(policy?.teamShareAccessLevel ?? '') !== undefined;
  return { channels: new Map(channels), people: new Map(people), link, team };
}

export type ItemAccessState =
  /** The viewer does not own the item, so cannot change who has it. */
  | { readonly t: 'not-owner' }
  /** Its kind has no access controls here. */
  | { readonly t: 'unsupported' }
  | { readonly t: 'loading' }
  | { readonly t: 'failed' }
  | { readonly t: 'loaded'; readonly access: ItemAccess };

export type AccessItem = ShareItemRef & {
  readonly name: string;
  readonly state: ItemAccessState;
};

export type RecipientSummary = {
  readonly recipient: Recipient;
  readonly key: RecipientKey;
  readonly items: readonly ItemKey[];
  /** Their level on every item that has them, or `mixed`. */
  readonly level: ChannelAccessLevel | 'mixed';
};

export type SettingSummary = {
  /** Loaded items whose kind has this setting. */
  readonly applicable: number;
  /** Of those, the items where it is on. */
  readonly on: readonly ItemKey[];
};

export type LinkSummary = SettingSummary & {
  /** The scope every linked item shares, or `mixed`; none when no item is linked. */
  readonly scope: LinkScope | 'mixed' | undefined;
};

export type AccessSummary = {
  readonly total: number;
  /** Items whose access is known and can be changed. */
  readonly loaded: number;
  readonly loading: boolean;
  /** Items the viewer cannot change here. */
  readonly locked: readonly AccessItem[];
  /** Items whose access could not be read. */
  readonly failed: readonly AccessItem[];
  /** Most widely shared first. */
  readonly recipients: readonly RecipientSummary[];
  readonly link: LinkSummary;
  readonly team: SettingSummary;
  /** Items anyone but their owner has, which restricting changes. */
  readonly shared: readonly ItemKey[];
};

type RecipientTally = {
  recipient: Recipient;
  items: ItemKey[];
  levels: Set<ChannelAccessLevel>;
};

export function summarizeAccess(items: readonly AccessItem[]): AccessSummary {
  const tallies = new Map<RecipientKey, RecipientTally>();
  const tally = (
    recipient: Recipient,
    item: ItemKey,
    level: ChannelAccessLevel
  ) => {
    const key = recipientKey(recipient);
    const entry = tallies.get(key) ?? {
      recipient,
      items: [],
      levels: new Set(),
    };
    entry.items.push(item);
    entry.levels.add(level);
    tallies.set(key, entry);
  };

  const loaded = items.flatMap((item) =>
    item.state.t === 'loaded' ? [{ item, access: item.state.access }] : []
  );
  for (const { item, access } of loaded) {
    const key = itemKey(item);
    for (const [id, level] of access.channels)
      tally({ t: 'channel', id }, key, level);
    for (const [id, level] of access.people)
      tally({ t: 'person', id }, key, level);
  }

  const recipients = [...tallies.entries()]
    .map(([key, { recipient, items: holding, levels }]) => {
      const [only] = levels;
      return {
        recipient,
        key,
        items: holding,
        level: levels.size === 1 && only !== undefined ? only : 'mixed',
      } satisfies RecipientSummary;
    })
    .sort((a, b) => b.items.length - a.items.length);

  const linkable = loaded.filter(({ item }) => accessControls(item.kind).link);
  const linked = linkable.flatMap(({ item, access }) =>
    access.link ? [{ key: itemKey(item), scope: access.link }] : []
  );
  const scopes = new Set(linked.map(({ scope }) => scope));
  const [onlyScope] = scopes;

  const teamable = loaded.filter(({ item }) => accessControls(item.kind).team);

  return {
    total: items.length,
    loaded: loaded.length,
    loading: items.some((item) => item.state.t === 'loading'),
    locked: items.filter(
      (item) => item.state.t === 'not-owner' || item.state.t === 'unsupported'
    ),
    failed: items.filter((item) => item.state.t === 'failed'),
    recipients,
    link: {
      applicable: linkable.length,
      on: linked.map(({ key }) => key),
      scope: scopes.size > 1 ? 'mixed' : onlyScope,
    },
    team: {
      applicable: teamable.length,
      on: teamable.flatMap(({ item, access }) =>
        access.team ? [itemKey(item)] : []
      ),
    },
    shared: planAccessChange(items, { t: 'restrict' }).map(({ item }) =>
      itemKey(item)
    ),
  };
}

export type AccessAction =
  | {
      readonly t: 'remove';
      readonly recipient: Recipient;
      /** Its name as shown when removed: the names read afterwards no longer include it. */
      readonly name: string;
    }
  | { readonly t: 'link-off' }
  | { readonly t: 'team-off' }
  /** Removes every recipient and turns off link and team sharing. */
  | { readonly t: 'restrict' };

/** What one item needs for an action; it holds only what is on now. */
export type ItemAccessChange = {
  readonly item: ShareItemRef;
  readonly name: string;
  readonly channels: readonly string[];
  readonly people: readonly string[];
  readonly linkOff: boolean;
  readonly teamOff: boolean;
};

/**
 * Each loaded item's part of `action`, skipping items it would not change.
 * `only` limits it to those items, as a retry of the failed ones does.
 */
export function planAccessChange(
  items: readonly AccessItem[],
  action: AccessAction,
  only?: ReadonlySet<ItemKey>
): readonly ItemAccessChange[] {
  return items.flatMap((item): ItemAccessChange[] => {
    if (item.state.t !== 'loaded') return [];
    if (only && !only.has(itemKey(item))) return [];
    const { access } = item.state;
    const restrict = action.t === 'restrict';
    const removing = (t: Recipient['t'], held: ReadonlyMap<string, unknown>) =>
      restrict
        ? [...held.keys()]
        : action.t === 'remove' &&
            action.recipient.t === t &&
            held.has(action.recipient.id)
          ? [action.recipient.id]
          : [];
    const change: ItemAccessChange = {
      item: { kind: item.kind, id: item.id },
      name: item.name,
      channels: removing('channel', access.channels),
      people: removing('person', access.people),
      linkOff:
        (restrict || action.t === 'link-off') && access.link !== undefined,
      teamOff: (restrict || action.t === 'team-off') && access.team,
    };
    return isEmptyChange(change) ? [] : [change];
  });
}

function isEmptyChange(change: ItemAccessChange): boolean {
  return (
    change.channels.length === 0 &&
    change.people.length === 0 &&
    !change.linkOff &&
    !change.teamOff
  );
}

export type AccessChangeError =
  | { readonly kind: 'not-allowed' }
  | { readonly kind: 'failed' };

export type AccessChangeResult = {
  readonly change: ItemAccessChange;
  readonly result: Result<void, AccessChangeError>;
};

export type AccessOutcome = {
  readonly action: AccessAction;
  readonly changed: readonly ItemAccessChange[];
  readonly failed: readonly {
    readonly change: ItemAccessChange;
    readonly error: AccessChangeError;
  }[];
  /** Items the first attempt set out to change. */
  readonly attempted: number;
};

/** Where the card is: nothing done yet, an action running, or its outcome. */
export type BulkAccessStatus =
  | { readonly t: 'idle' }
  | {
      readonly t: 'applying';
      readonly action: AccessAction;
      readonly previous: AccessOutcome | undefined;
    }
  | { readonly t: 'done'; readonly outcome: AccessOutcome };

export function summarizeAccessChange(
  action: AccessAction,
  results: readonly AccessChangeResult[]
): AccessOutcome {
  return {
    action,
    changed: results.flatMap(({ change, result }) =>
      result.isOk() ? [change] : []
    ),
    failed: results.flatMap(({ change, result }) =>
      result.isErr() ? [{ change, error: result.error }] : []
    ),
    attempted: results.length,
  };
}

/** The failed items of an outcome, to retry them alone. */
export function failedItems(outcome: AccessOutcome): ReadonlySet<ItemKey> {
  return new Set(outcome.failed.map(({ change }) => itemKey(change.item)));
}

/**
 * Folds a retry of `previous`'s failed items into it. `items` is their access
 * read again before the retry: a failed item it had nothing left to do for
 * already shows the change, and one whose access could not be read stays
 * failed.
 */
export function foldAccessRetry(
  previous: AccessOutcome,
  results: readonly AccessChangeResult[],
  items: readonly AccessItem[]
): AccessOutcome {
  const retry = summarizeAccessChange(previous.action, results);
  const retried = new Set(results.map(({ change }) => itemKey(change.item)));
  const loaded = new Set(
    items.flatMap((item) => (item.state.t === 'loaded' ? [itemKey(item)] : []))
  );
  const skipped = previous.failed.filter(
    ({ change }) => !retried.has(itemKey(change.item))
  );
  return {
    action: previous.action,
    changed: [
      ...previous.changed,
      ...skipped.flatMap(({ change }) =>
        loaded.has(itemKey(change.item)) ? [change] : []
      ),
      ...retry.changed,
    ],
    failed: [
      ...skipped.filter(({ change }) => !loaded.has(itemKey(change.item))),
      ...retry.failed,
    ],
    attempted: previous.attempted,
  };
}
