import { DocumentTitleHoverCard } from '@app/components/entity-detail/DocumentTitleHoverCard';
import { ViewBreadcrumbs } from '@app/components/view-shell';
import { useBlockEntityCommands } from '@app/features/next-soup/actions';
import { FileDownloadHeader } from '@components/app/FileDownloadHeader';
import { useSplitHeaderScope } from '@components/app/SplitHeaderScope';
import type { FileOperation } from '@components/app/split-layout/components/SplitFileMenu';
import { SplitFileMenu } from '@components/app/split-layout/components/SplitFileMenu';
import {
  useSplitDisplayName,
  useSplitPanelOrThrow,
} from '@components/app/split-layout/layoutUtils';
import type { BlockAlias, BlockName } from '@core/block';
import { EntityIcon } from '@core/component/EntityIcon';
import { getPermissions } from '@core/component/SharePermissions';
import type { FileDownloadController } from '@core/util/createFileDownload';
import { buildEntityData } from '@entity';
import { useItemIdentity } from '@queries/preview';
import { useLiveDocumentMetadata } from '@queries/storage/document-metadata';
import type { AccessLevel } from '@service-storage/generated/schemas/accessLevel';
import type { DocumentMetadata } from '@service-storage/generated/schemas/documentMetadata';
import { Show } from 'solid-js';

export function FileDetailBreadcrumbItem(props: {
  value: string;
  metadata: unknown;
  order: number;
  documentMetadata: DocumentMetadata;
  userAccessLevel: AccessLevel;
  blockType: BlockName | BlockAlias;
  fallbackName?: string;
  operations?: FileOperation[];
  download?: FileDownloadController;
  onClose: () => void;
  onDuplicate: (id: string, name: string) => void;
}) {
  const panel = useSplitPanelOrThrow();
  const hostedHeader = useSplitHeaderScope();
  const fileOperations = (): FileOperation[] => [
    { op: 'copy' },
    { op: 'rename' },
    { op: 'moveToProject' },
    ...(props.operations ?? []),
    { op: 'delete' },
  ];
  const documentId = () => props.documentMetadata.documentId;
  const accessible = useItemIdentity(() => ({
    id: documentId(),
    type: 'document',
  }));
  const documentName = () =>
    accessible()?.rawName ??
    props.documentMetadata.documentName ??
    props.fallbackName ??
    'Untitled';
  useSplitDisplayName(documentName);
  const appearance = () =>
    accessible()?.appearance === undefined
      ? props.documentMetadata.appearance
      : accessible()?.appearance;
  // Built from the metadata, so the menu and the commands know the folder the
  // file is in even when Quick Access hasn't loaded it, and learn of a move.
  const metadata = useLiveDocumentMetadata(() => props.documentMetadata);
  const entity = () =>
    buildEntityData({
      id: documentId(),
      name: documentName(),
      blockName: props.blockType,
      ownerId: props.documentMetadata.owner,
      projectId: metadata().projectId ?? undefined,
      appearance: appearance(),
    });

  useBlockEntityCommands({
    id: documentId(),
    scopeId: panel.splitHotkeyScope,
    onDeleted: props.onClose,
    resolveEntity: entity,
  });

  return (
    <>
      {/* A hosted split header places download as the standalone file does. */}
      <Show when={!hostedHeader && props.download}>
        {(download) => <FileDownloadHeader download={download()} />}
      </Show>
      <ViewBreadcrumbs.Item
        value={props.value}
        metadata={props.metadata}
        order={props.order}
      >
        {(item) => (
          <div class="flex min-w-0 items-center motion-safe:animate-[dialog-overlay-open_150ms_ease-out]">
            <DocumentTitleHoverCard
              documentId={documentId()}
              name={documentName()}
              ownerId={props.documentMetadata.owner}
              createdAt={props.documentMetadata.createdAt}
              updatedAt={props.documentMetadata.updatedAt}
            >
              <ViewBreadcrumbs.Button
                class="gap-1.5"
                isActive={item.isActive()}
                onClick={item.onSelect}
              >
                <EntityIcon
                  targetType={
                    props.blockType === 'unknown'
                      ? (props.documentMetadata.fileType ?? props.blockType)
                      : props.blockType
                  }
                  size="xs"
                  appearance={appearance()}
                  class="shrink-0"
                />
                <span class="truncate">{documentName()}</span>
              </ViewBreadcrumbs.Button>
            </DocumentTitleHoverCard>
            <div class="shrink-0">
              <SplitFileMenu
                id={documentId()}
                itemType="document"
                name={documentName()}
                ops={fileOperations()}
                entityKind={props.blockType}
                entity={entity()}
                permissions={getPermissions(props.userAccessLevel)}
                onDuplicate={(id) => props.onDuplicate(id, documentName())}
                onDelete={props.onClose}
              />
            </div>
          </div>
        )}
      </ViewBreadcrumbs.Item>
    </>
  );
}
