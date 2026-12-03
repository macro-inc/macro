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
      return provenance.channelName ? `#${provenance.channelName}` : 'Channel';
    case 'team':
      return provenance.teamName ?? 'Team';
    case 'dm':
      return 'Direct message';
    default:
      return undefined;
  }
}
