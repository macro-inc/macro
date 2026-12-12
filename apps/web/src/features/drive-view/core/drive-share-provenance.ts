import { t } from '@app/lib/i18n';
import { match } from 'ts-pattern';

/** Shared with me's share-source filter: every share, or one kind. */
export type DriveShareScope = 'all' | 'direct' | 'team_or_channel';

/** How an item on Shared with me reached the viewer. */
export type DriveShareProvenanceKind = 'direct' | 'dm' | 'channel' | 'team';

export type DriveShareProvenance = {
  entityType: string;
  entityId: string;
  kind: DriveShareProvenanceKind;
  channelId?: string | null;
  channelName?: string | null;
  teamId?: string | null;
  teamName?: string | null;
};

export function driveShareProvenanceKey(
  entityType: string,
  entityId: string
): string {
  return `${entityType.toLowerCase()}:${entityId.toLowerCase()}`;
}

/**
 * The row label for a share that did not name the viewer: the channel or team
 * it went through. A direct share needs none.
 */
export function driveShareProvenanceLabel(
  provenance: DriveShareProvenance | undefined
): string | undefined {
  switch (provenance?.kind) {
    case 'channel':
      return provenance.channelName
        ? `#${provenance.channelName}`
        : t('drive.shareSourceChannel');
    case 'team':
      return provenance.teamName ?? t('drive.sharedBadgeTeamFallback');
    case 'dm':
      return t('drive.shareSourceDirectMessage');
    default:
      return undefined;
  }
}

/** The chip a redesign row shows for how it was shared. */
export type DriveShareProvenanceChip =
  | { kind: 'direct' }
  | { kind: 'channel'; name: string }
  | { kind: 'team'; name: string | undefined };

/**
 * The chip for a redesign row's share, or none. A direct message shows none,
 * and so does a group chat: a channel with no name of its own. An item shared
 * both in a direct message and a channel shows none either: the server
 * answers with the most direct grant, the direct message. A kind from a newer
 * server shows none.
 */
export function driveShareProvenanceChip(
  provenance: DriveShareProvenance | undefined
): DriveShareProvenanceChip | undefined {
  if (!provenance) return undefined;
  return match(provenance.kind)
    .returnType<DriveShareProvenanceChip | undefined>()
    .with('direct', () => ({ kind: 'direct' }))
    .with('dm', () => undefined)
    .with('channel', () => {
      const name = provenance.channelName?.trim();
      return name ? { kind: 'channel', name } : undefined;
    })
    .with('team', () => ({
      kind: 'team',
      name: provenance.teamName?.trim() || undefined,
    }))
    .exhaustive(() => undefined);
}

export const DRIVE_SHARE_SOURCE_FACET_ID = 'share-source';

export function isDriveShareSourceFilter(
  value: string | undefined
): value is Exclude<DriveShareScope, 'all'> {
  return value === 'direct' || value === 'team_or_channel';
}

export function driveShareScopeFromFacet(
  values: readonly string[] | undefined
): DriveShareScope {
  const first = values?.[0];
  return isDriveShareSourceFilter(first) ? first : 'all';
}

export function isDirectShareProvenance(
  provenance: Pick<DriveShareProvenance, 'kind'>
): boolean {
  return provenance.kind === 'direct' || provenance.kind === 'dm';
}

export function isTeamOrChannelShareProvenance(
  provenance: Pick<DriveShareProvenance, 'kind'>
): boolean {
  return provenance.kind === 'channel' || provenance.kind === 'team';
}

/**
 * Checks whether an entity with optional resolved `provenance` matches the
 * requested `scope`. When `provenance` is still loading (`undefined`),
 * `fallbackWhenUnresolved` lets server-filtered documents remain visible while
 * client-synthesized items wait safely.
 */
export function matchesDriveShareScope(
  scope: DriveShareScope,
  provenance: DriveShareProvenance | undefined,
  fallbackWhenUnresolved = true
): boolean {
  if (scope === 'all') return true;
  if (!provenance) return fallbackWhenUnresolved;
  if (scope === 'direct') return isDirectShareProvenance(provenance);
  return isTeamOrChannelShareProvenance(provenance);
}

export type SharedSectionBucketId = 'direct' | 'team_or_channel' | 'pending';

export type SharedSectionGroup<T> = {
  bucket: SharedSectionBucketId;
  items: T[];
};

/**
 * Splits items on Shared with me ("All" scope) into distinct sections:
 * - `direct`: shared directly with the viewer, via `@mention`, or in a DM
 * - `team_or_channel`: shared with a team or non-DM channel
 * - `pending`: items whose provenance has not resolved yet (never mislabeled as
 *   `team_or_channel`, so direct shares don't jump sections while loading)
 */
export function partitionSharedByProvenance<T>(
  items: readonly T[],
  getProvenance: (item: T) => DriveShareProvenance | undefined
): {
  groups: SharedSectionGroup<T>[];
  hasResolvedProvenance: boolean;
} {
  const direct: T[] = [];
  const teamOrChannel: T[] = [];
  const pending: T[] = [];
  let hasResolvedProvenance = false;

  for (const item of items) {
    const provenance = getProvenance(item);
    if (provenance) {
      hasResolvedProvenance = true;
      if (isDirectShareProvenance(provenance)) {
        direct.push(item);
      } else {
        teamOrChannel.push(item);
      }
    } else {
      pending.push(item);
    }
  }

  const groups: SharedSectionGroup<T>[] = [];
  if (direct.length > 0) {
    groups.push({ bucket: 'direct', items: direct });
  }
  if (teamOrChannel.length > 0) {
    groups.push({ bucket: 'team_or_channel', items: teamOrChannel });
  }
  if (pending.length > 0) {
    groups.push({ bucket: 'pending', items: pending });
  }

  return { groups, hasResolvedProvenance };
}

/**
 * Splits Shared with me (All) rows into the sections their own server queries
 * listed them in. `direct` and `team_or_channel` are always returned, so a
 * section keeps its place while its first page loads; `pending` holds rows no
 * section claims yet (shared folders before their provenance arrives) and is
 * returned only when it has any.
 */
export function partitionSharedBySection<T>(
  items: readonly T[],
  sectionOf: (item: T) => SharedSectionBucketId
): SharedSectionGroup<T>[] {
  const buckets: Record<SharedSectionBucketId, T[]> = {
    direct: [],
    team_or_channel: [],
    pending: [],
  };
  for (const item of items) buckets[sectionOf(item)].push(item);
  const groups: SharedSectionGroup<T>[] = [
    { bucket: 'direct', items: buckets.direct },
    { bucket: 'team_or_channel', items: buckets.team_or_channel },
  ];
  if (buckets.pending.length > 0)
    groups.push({ bucket: 'pending', items: buckets.pending });
  return groups;
}
