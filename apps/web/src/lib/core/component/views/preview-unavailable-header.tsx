import {
  type FileOperation,
  SplitFileMenu,
} from '@components/app/split-layout/components/SplitFileMenu';
import { SplitHeaderLeft } from '@components/app/split-layout/components/SplitHeader';
import {
  EntitySplitLabel,
  SplitTitleFileMenu,
} from '@components/app/split-layout/components/SplitLabel';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import type { BlockAlias, BlockName } from '@core/block';
import { Permissions } from '@core/component/SharePermissions';
import { Show } from 'solid-js';
import { usePreviewUnavailableHeader } from './shared/preview-unavailable-parts';

const OPS: FileOperation[] = [
  { op: 'rename' },
  { op: 'moveToProject' },
  { op: 'delete' },
];

/**
 * The split title of a file that can't be shown, yet or at all: its name and
 * its menu, where its block's own header would put them.
 */
export function DesktopPreviewUnavailableHeader(props: {
  documentId: string;
  entityKind: BlockName | BlockAlias;
}) {
  const split = useSplitPanel();
  const header = usePreviewUnavailableHeader(props);
  const targetType = () =>
    props.entityKind === 'unknown'
      ? (header.document()?.fileType ?? props.entityKind)
      : props.entityKind;
  const hoverCard = () => {
    const loaded = header.document();
    if (!loaded) return undefined;
    return {
      documentId: loaded.documentId,
      ownerId: loaded.owner,
      createdAt: loaded.createdAt,
      updatedAt: loaded.updatedAt,
    };
  };

  return (
    <Show when={split}>
      <SplitHeaderLeft>
        <EntitySplitLabel
          targetType={targetType()}
          name={header.name()}
          document={hoverCard()}
          lockRename={header.permissions() !== Permissions.OWNER}
        />
      </SplitHeaderLeft>
      <SplitTitleFileMenu>
        <SplitFileMenu
          id={props.documentId}
          itemType="document"
          name={header.name()}
          ops={OPS}
          tools={[header.share]}
          entityKind={props.entityKind}
          permissions={header.permissions()}
          buttonClass="order-first"
        />
      </SplitTitleFileMenu>
    </Show>
  );
}
