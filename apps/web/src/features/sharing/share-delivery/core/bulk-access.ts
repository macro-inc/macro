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
  /**
   * `'when-on'`: the item's own dialog offers no link, but its service still
   * honours one set elsewhere, so the card shows it only while it is on.
   */
  readonly link: boolean | 'when-on';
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

// The single-item Share dialog offers the same controls per kind. A folder can
// still have a link (set by an agent or a team default), and anyone with it can
// open the folder. An email thread starts without one and its permissions read
// returns none, so the card can't show one.
const ACCESS_CONTROLS = {
  document: ALL_CONTROLS,
  chat: ALL_CONTROLS,
  call: ALL_CONTROLS,
  agent_session: ALL_CONTROLS,
  project: { ...ALL_CONTROLS, link: 'when-on' },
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

/**
 * A document's service removes everyone granted it directly when its link
 * sharing turns off, as the document's own Share dialog does.
 */
export function linkOffRemovesPeople(kind: ShareKind): boolean {
  return kind === 'document';
}

export function hasAccessControls(kind: ShareKind): boolean {
  const controls: AccessControls = ACCESS_CONTROLS[kind];
  return (
    controls.channels ||
    controls.people ||
    controls.link !== false ||
    controls.team
  );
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
    controls.link !== false &&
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
  | {
      readonly t: 'loaded';
      readonly access: ItemAccess;
      /** It is being read again, so it may be out of date. */
      readonly refreshing: boolean;
    };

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
  /**
   * Turning a document's link off removes everyone granted it directly when
   * the write runs: `documents` it would turn off, and of those the `items`
   * with `people` granted directly now.
   */
  readonly sweeps: {
    readonly documents: number;
    readonly items: number;
    readonly people: number;
  };
};

export type AccessSummary = {
  readonly total: number;
  /** Items whose access is known and can be changed. */
  readonly loaded: number;
  readonly loading: boolean;
  /** Some access is being read again; acting now could act on what has changed. */
  readonly refreshing: boolean;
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
  /**
   * Folders shared with anyone directly or with the team. Taking access away
   * from a folder also takes away what it gave everything in the folder, as
   * the folder's own Share dialog does.
   */
  readonly cascadingFolders: number;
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

  const linkable = loaded.filter(
    ({ item, access }) =>
      accessControls(item.kind).link === true || access.link !== undefined
  );
  const linked = linkable.flatMap(({ item, access }) =>
    access.link ? [{ key: itemKey(item), scope: access.link }] : []
  );
  const scopes = new Set(linked.map(({ scope }) => scope));
  const [onlyScope] = scopes;

  const teamable = loaded.filter(({ item }) => accessControls(item.kind).team);
  const linkOff = planAccessChange(items, { t: 'link-off' });
  const sweeping = linkOff.filter(({ people }) => people.length > 0);

  return {
    total: items.length,
    loaded: loaded.length,
    loading: items.some((item) => item.state.t === 'loading'),
    refreshing: items.some(
      (item) => item.state.t === 'loaded' && item.state.refreshing
    ),
    locked: items.filter(
      (item) => item.state.t === 'not-owner' || item.state.t === 'unsupported'
    ),
    failed: items.filter((item) => item.state.t === 'failed'),
    recipients,
    link: {
      applicable: linkable.length,
      on: linked.map(({ key }) => key),
      scope: scopes.size > 1 ? 'mixed' : onlyScope,
      sweeps: {
        documents: linkOff.filter(({ item }) => linkOffRemovesPeople(item.kind))
          .length,
        items: sweeping.length,
        people: new Set(sweeping.flatMap(({ people }) => people)).size,
      },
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
    cascadingFolders: loaded.filter(
      ({ item, access }) =>
        item.kind === 'project' &&
        (access.channels.size > 0 || access.people.size > 0 || access.team)
    ).length,
  };
}

export type AccessAction =
  | {
      readonly t: 'remove';
      readonly recipient: Recipient;
      /** Its name as shown when removed: the names read afterwards no longer include it. */
      readonly name: string;
    }
  /** On a document this removes the people granted it directly too. */
  | { readonly t: 'link-off' }
  | { readonly t: 'team-off' }
  /**
   * Removes every recipient and turns off link and team sharing. Access
   * through a parent folder stays.
   */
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

/** Each loaded item's part of `action`, skipping items it would not change. */
export function planAccessChange(
  items: readonly AccessItem[],
  action: AccessAction
): readonly ItemAccessChange[] {
  return items.flatMap((item): ItemAccessChange[] => {
    if (item.state.t !== 'loaded') return [];
    const { access } = item.state;
    const restrict = action.t === 'restrict';
    const linkOff =
      (restrict || action.t === 'link-off') && access.link !== undefined;
    const sweeps = linkOff && linkOffRemovesPeople(item.kind);
    const removing = (t: Recipient['t'], held: ReadonlyMap<string, unknown>) =>
      restrict || (sweeps && t === 'person')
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
      linkOff,
      teamOff: (restrict || action.t === 'team-off') && access.team,
    };
    return isEmptyChange(change) ? [] : [change];
  });
}

export type AccessRetryPlan = {
  /** What is still to do on the failed items. */
  readonly changes: readonly ItemAccessChange[];
  /** Failed items that could not be read again, so are not tried. */
  readonly unread: ReadonlySet<ItemKey>;
};

/**
 * The failed part of `outcome` that is still to do, by the items' access read
 * again since: what the first attempt set out to change and is still there.
 * Turning a document's link off still removes everyone added to it directly,
 * those added since included, so its people are everyone it has now. An item
 * that could not be read again is left out, like any change to an item the
 * card cannot show.
 */
export function planAccessRetry(
  items: readonly AccessItem[],
  outcome: AccessOutcome
): AccessRetryPlan {
  const states = new Map(items.map((item) => [itemKey(item), item.state]));
  const unread = new Set<ItemKey>();
  const changes = outcome.failed.flatMap(({ change }): ItemAccessChange[] => {
    const key = itemKey(change.item);
    const state = states.get(key);
    if (state?.t !== 'loaded') {
      unread.add(key);
      return [];
    }
    const { access } = state;
    const linkOff = change.linkOff && access.link !== undefined;
    const remaining: ItemAccessChange = {
      ...change,
      channels: change.channels.filter((id) => access.channels.has(id)),
      people:
        linkOff && linkOffRemovesPeople(change.item.kind)
          ? [...access.people.keys()]
          : change.people.filter((id) => access.people.has(id)),
      linkOff,
      teamOff: change.teamOff && access.team,
    };
    return isEmptyChange(remaining) ? [] : [remaining];
  });
  return { changes, unread };
}

/**
 * How many people trying `outcome` again removes that the first attempt did
 * not set out to: people added since to a document whose link it turns off.
 */
export function retrySweepsAdded(
  items: readonly AccessItem[],
  outcome: AccessOutcome
): number {
  const planned = new Map(
    outcome.failed.map(({ change }) => [
      itemKey(change.item),
      new Set(change.people),
    ])
  );
  const added = new Set(
    planAccessRetry(items, outcome).changes.flatMap(({ item, people }) =>
      people.filter((id) => !planned.get(itemKey(item))?.has(id))
    )
  );
  return added.size;
}

/**
 * People granted the item directly whom `change` would remove without having
 * planned to: turning a document's link off removes everyone granted it
 * directly, those added since the card read them included.
 */
export function unplannedLinkSweeps(
  change: ItemAccessChange,
  grants: readonly DirectGrantRead[]
): readonly string[] {
  if (!change.linkOff || !linkOffRemovesPeople(change.item.kind)) return [];
  const planned = new Set(change.people);
  return grants.flatMap(({ userId, accessLevel }) =>
    parseChannelAccessLevel(accessLevel) !== undefined && !planned.has(userId)
      ? [userId]
      : []
  );
}

/**
 * The people a change removes with their own request: turning a document's
 * link sharing off removes them already.
 */
export function directRemovals(change: ItemAccessChange): readonly string[] {
  return change.linkOff && linkOffRemovesPeople(change.item.kind)
    ? []
    : change.people;
}

function isEmptyChange(change: ItemAccessChange): boolean {
  return (
    change.channels.length === 0 &&
    change.people.length === 0 &&
    !change.linkOff &&
    !change.teamOff
  );
}

export type AccessChangeError = {
  /** `changed`: people were added since it was read, so nothing was sent. */
  readonly kind: 'not-allowed' | 'failed' | 'changed';
  /** Some of the item's writes went through before one failed. */
  readonly partly?: true;
};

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

/** Whether any item changed, even in part. */
export function anyAccessChanged(
  results: readonly AccessChangeResult[]
): boolean {
  return results.some(
    ({ result }) => result.isOk() || result.error.partly === true
  );
}

/**
 * Folds a retry of `previous`'s failed items, planned as `plan`, into it. A
 * failed item the retry had nothing left to do for already shows the change;
 * one it could not read stays failed.
 */
export function foldAccessRetry(
  previous: AccessOutcome,
  plan: AccessRetryPlan,
  results: readonly AccessChangeResult[]
): AccessOutcome {
  const retry = summarizeAccessChange(previous.action, results);
  const retried = new Set(results.map(({ change }) => itemKey(change.item)));
  const skipped = previous.failed.filter(
    ({ change }) => !retried.has(itemKey(change.item))
  );
  const unread = ({ change }: AccessOutcome['failed'][number]) =>
    plan.unread.has(itemKey(change.item));
  // An item counts once, as first planned, since a retry may hold only what
  // was left; with anyone the retry removed that the first plan did not.
  const planned = new Map(
    previous.failed.map(({ change }) => [itemKey(change.item), change])
  );
  const merged = (change: ItemAccessChange): ItemAccessChange => {
    const first = planned.get(itemKey(change.item));
    if (!first) return change;
    return {
      ...first,
      people: [...new Set([...first.people, ...change.people])],
    };
  };
  return {
    action: previous.action,
    changed: [
      ...previous.changed,
      ...skipped.flatMap((failure) =>
        unread(failure) ? [] : [failure.change]
      ),
      ...retry.changed.map(merged),
    ],
    failed: [...skipped.filter(unread), ...retry.failed],
    attempted: previous.attempted,
  };
}
