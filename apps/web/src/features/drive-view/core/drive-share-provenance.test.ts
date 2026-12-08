import { describe, expect, it } from 'vitest';
import {
  type DriveShareProvenance,
  driveShareProvenanceChip,
  driveShareProvenanceKey,
  driveShareScopeFromFacet,
  isDirectShareProvenance,
  matchesDriveShareScope,
  partitionSharedByProvenance,
  partitionSharedBySection,
} from './drive-share-provenance';

describe('drive-share-provenance', () => {
  const makeProv = (
    id: string,
    kind: DriveShareProvenance['kind'],
    extra: Partial<DriveShareProvenance> = {}
  ): DriveShareProvenance => ({
    entityType: 'document',
    entityId: id,
    kind,
    ...extra,
  });

  it('normalizes facet values to a share scope', () => {
    expect(driveShareScopeFromFacet(undefined)).toBe('all');
    expect(driveShareScopeFromFacet([])).toBe('all');
    expect(driveShareScopeFromFacet(['direct'])).toBe('direct');
    expect(driveShareScopeFromFacet(['team_or_channel'])).toBe(
      'team_or_channel'
    );
    expect(driveShareScopeFromFacet(['unknown'])).toBe('all');
  });

  it('builds case-insensitive provenance lookup keys', () => {
    expect(driveShareProvenanceKey('DOCUMENT', 'ABC-123')).toBe(
      'document:abc-123'
    );
    expect(driveShareProvenanceKey('document', 'abc-123')).toBe(
      'document:abc-123'
    );
  });

  it('classifies direct and DM shares separately from team and channel shares', () => {
    const direct = makeProv('1', 'direct');
    const dm = makeProv('2', 'dm');
    const channel = makeProv('3', 'channel', { channelName: 'design' });
    const team = makeProv('4', 'team', { teamName: 'Core' });

    expect(isDirectShareProvenance(direct)).toBe(true);
    expect(isDirectShareProvenance(dm)).toBe(true);
    expect(isDirectShareProvenance(channel)).toBe(false);
    expect(isDirectShareProvenance(team)).toBe(false);

    expect(matchesDriveShareScope('direct', direct)).toBe(true);
    expect(matchesDriveShareScope('direct', dm)).toBe(true);
    expect(matchesDriveShareScope('direct', channel)).toBe(false);
    expect(matchesDriveShareScope('team_or_channel', channel)).toBe(true);
    expect(matchesDriveShareScope('team_or_channel', team)).toBe(true);
    expect(matchesDriveShareScope('team_or_channel', dm)).toBe(false);
    expect(matchesDriveShareScope('direct', undefined, false)).toBe(false);
    expect(matchesDriveShareScope('direct', undefined, true)).toBe(true);
  });

  it('shows a chip only for a direct share, a named channel, or a team', () => {
    expect(driveShareProvenanceChip(makeProv('1', 'direct'))).toEqual({
      kind: 'direct',
    });
    expect(
      driveShareProvenanceChip(
        makeProv('2', 'channel', { channelId: 'c', channelName: ' design ' })
      )
    ).toEqual({ kind: 'channel', name: 'design' });
    expect(
      driveShareProvenanceChip(makeProv('3', 'team', { teamName: 'Core' }))
    ).toEqual({ kind: 'team', name: 'Core' });
    expect(
      driveShareProvenanceChip(makeProv('4', 'team', { teamName: null }))
    ).toEqual({ kind: 'team', name: undefined });

    // A direct message (also what an item shared both in a DM and a channel
    // resolves to) and a group chat, a channel with no name, show none.
    expect(
      driveShareProvenanceChip(makeProv('5', 'dm', { channelId: 'd' }))
    ).toBe(undefined);
    expect(
      driveShareProvenanceChip(
        makeProv('6', 'channel', { channelId: 'g', channelName: null })
      )
    ).toBe(undefined);
    expect(
      driveShareProvenanceChip(
        makeProv('7', 'channel', { channelId: 'g', channelName: '  ' })
      )
    ).toBe(undefined);
    expect(driveShareProvenanceChip(undefined)).toBe(undefined);

    // A kind this client doesn't know yet shows no chip instead of throwing.
    const fromNewerServer: DriveShareProvenance = JSON.parse(
      '{"entityType":"document","entityId":"8","kind":"group_dm"}'
    );
    expect(driveShareProvenanceChip(fromNewerServer)).toBe(undefined);
  });

  it('keeps chipless direct messages and group chats in their share sources', () => {
    const dm = makeProv('1', 'dm', { channelId: 'd' });
    const groupChat = makeProv('2', 'channel', { channelId: 'g' });
    expect(matchesDriveShareScope('direct', dm)).toBe(true);
    expect(matchesDriveShareScope('team_or_channel', groupChat)).toBe(true);
    expect(
      partitionSharedByProvenance([dm, groupChat], (item) => item).groups.map(
        (group) => [group.bucket, group.items.map((item) => item.entityId)]
      )
    ).toEqual([
      ['direct', ['1']],
      ['team_or_channel', ['2']],
    ]);
  });

  it('partitions shared items into Shared directly and Team & Channels sections', () => {
    const items = [
      { id: '1', name: 'Direct Doc' },
      { id: '2', name: 'Channel Doc' },
      { id: '3', name: 'DM Doc' },
      { id: '4', name: 'Team Doc' },
    ];
    const map = new Map<string, DriveShareProvenance>([
      ['1', makeProv('1', 'direct')],
      ['2', makeProv('2', 'channel', { channelName: 'engineering' })],
      ['3', makeProv('3', 'dm')],
      ['4', makeProv('4', 'team', { teamName: 'Acme' })],
    ]);

    const result = partitionSharedByProvenance(items, (item) =>
      map.get(item.id)
    );
    expect(result.hasResolvedProvenance).toBe(true);
    expect(result.groups.map((g) => g.bucket)).toEqual([
      'direct',
      'team_or_channel',
    ]);
    expect(result.groups[0].items.map((i) => i.id)).toEqual(['1', '3']);
    expect(result.groups[1].items.map((i) => i.id)).toEqual(['2', '4']);
  });

  it('reports hasResolvedProvenance=false and isolates unresolved rows in pending', () => {
    const result = partitionSharedByProvenance([{ id: '1' }], () => undefined);
    expect(result.hasResolvedProvenance).toBe(false);
    expect(result.groups).toHaveLength(1);
    expect(result.groups[0].bucket).toBe('pending');
  });

  it('keeps unresolved rows out of team_or_channel when mixed with resolved items', () => {
    const items = [{ id: '1' }, { id: '2' }];
    const map = new Map<string, DriveShareProvenance>([
      ['1', makeProv('1', 'direct')],
    ]);
    const result = partitionSharedByProvenance(items, (item) =>
      map.get(item.id)
    );
    expect(result.hasResolvedProvenance).toBe(true);
    expect(result.groups.map((g) => g.bucket)).toEqual(['direct', 'pending']);
    expect(result.groups[1].items.map((i) => i.id)).toEqual(['2']);
  });

  it('keeps both server sections in place and adds pending only when needed', () => {
    const sectionOf = (item: { id: string; section: string }) =>
      item.section === 'direct'
        ? ('direct' as const)
        : item.section === 'team'
          ? ('team_or_channel' as const)
          : ('pending' as const);

    expect(
      partitionSharedBySection([], sectionOf).map((group) => group.bucket)
    ).toEqual(['direct', 'team_or_channel']);

    const groups = partitionSharedBySection(
      [
        { id: '1', section: 'team' },
        { id: '2', section: 'direct' },
        { id: '3', section: 'none' },
        { id: '4', section: 'direct' },
      ],
      sectionOf
    );
    expect(
      groups.map((group) => [group.bucket, group.items.map((i) => i.id)])
    ).toEqual([
      ['direct', ['2', '4']],
      ['team_or_channel', ['1']],
      ['pending', ['3']],
    ]);
  });
});
