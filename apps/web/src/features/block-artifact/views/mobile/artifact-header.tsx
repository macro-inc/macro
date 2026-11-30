import { MobileBlockHeader } from '@components/app/mobile-header/mobile-block-header';
import { SplitPermissionsBadge } from '@components/app/split-layout/components/SplitLabel';
import { useBlockAliasedName, useBlockId } from '@core/block';
import { useGetPermissions } from '@core/signal/permissions';
import { useBlockDocumentName } from '@core/util/currentBlockDocumentName';
import {
  type ArtifactHeaderProps,
  useArtifactHeaderTools,
} from '../shared/artifact-header-parts';

/**
 * The artifact block's header on touch: the title with its menu, where
 * versions and scenes are rows.
 */
export function MobileArtifactHeader(props: ArtifactHeaderProps) {
  const entityKind = useBlockAliasedName();
  const permissions = useGetPermissions();
  const blockId = useBlockId();
  const name = useBlockDocumentName();
  const tools = useArtifactHeaderTools(props);

  return (
    <MobileBlockHeader
      entityKind={entityKind}
      permissions={permissions()}
      badge={<SplitPermissionsBadge />}
      id={blockId}
      name={name() ?? ''}
      iconType="artifact"
      menuTools={[tools.actions.share]}
      ops={tools.ops()}
    />
  );
}
