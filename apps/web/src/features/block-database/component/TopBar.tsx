import { EntityAppearanceTrigger } from '@app/features/entity-appearance/entity-appearance';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import {
  SplitHeaderLeft,
  SplitHeaderRight,
} from '@components/app/split-layout/components/SplitHeader';
import {
  BlockItemSplitLabel,
  SplitPermissionsBadge,
} from '@components/app/split-layout/components/SplitLabel';
import { BlockLiveIndicators } from '@core/component/LiveIndicators';
import { ShareTrigger } from '@core/component/TopBar/ShareButton';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { ButtonGroup } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { Show } from 'solid-js';
import { DatabaseTitle } from '../../database/components/database-title';
import { DatabasePageActions } from '../views/database-page-actions';
import {
  createDatabaseHeader,
  type DatabaseHeaderProps,
} from '../views/shared/database-header';
import { TableTabs } from './TableTabs';

/** The database page's desktop header. */
export function TopBar(props: DatabaseHeaderProps) {
  const databaseId = props.databaseId;
  const { name, openShare, entity, entityActions, rename } =
    createDatabaseHeader(props);
  let editTitle: (() => void) | undefined;

  return (
    <>
      <SplitHeaderLeft>
        <BlockItemSplitLabel
          name={name}
          icon={
            <Show
              when={props.detail}
              fallback={
                <Skeleton.Root label="Loading database">
                  <Skeleton.Box radius="sm" class="size-4" />
                </Skeleton.Root>
              }
            >
              {(detail) => (
                <EntityAppearanceTrigger
                  entity={entity(detail())}
                  editable={props.canEdit}
                />
              )}
            </Show>
          }
          title={
            <Show
              when={props.detail}
              fallback={
                <Skeleton.Root label="Loading database">
                  <Skeleton.Line size="sm" width={120} />
                </Skeleton.Root>
              }
            >
              <DatabaseTitle
                name={name()}
                canEdit={props.canEdit}
                onEditReady={(edit) => (editTitle = edit)}
                onRename={rename}
              />
            </Show>
          }
        />
        <Show when={props.detail} fallback={<TabsSkeleton />}>
          {(detail) => (
            <>
              <DatabasePageActions
                detail={detail()}
                table={props.activeTable}
                entityActions={entityActions(detail())}
                onRename={() => editTitle?.()}
                onDelete={props.onDelete}
                onImported={props.onSelectTable}
              />
              <div class="ml-2 min-w-0 max-w-xl shrink">
                <TableTabs
                  databaseId={databaseId}
                  tables={detail().tables}
                  activeTableId={props.activeTable?.table.id}
                  canEdit={props.canEdit}
                  onSelect={props.onSelectTable}
                  menuItems={props.tableMenuItems}
                />
              </div>
            </>
          )}
        </Show>
      </SplitHeaderLeft>
      <SplitHeaderRight>
        <BlockLiveIndicators />
        <div class="order-[1000] flex items-center gap-2">
          <ShareTrigger onClick={openShare} />
        </div>
      </SplitHeaderRight>
      <SplitHeaderRight>
        <SplitPermissionsBadge />
      </SplitHeaderRight>
      <SplitHeaderRight>
        <HeaderActionGroup label="Database actions">
          <ButtonGroup.Button
            variant="ghost"
            size="sm"
            class="gap-1.5"
            disabled={props.openingChat || !props.detail}
            aria-label="Database AI"
            aria-busy={props.openingChat}
            onClick={props.onOpenChat}
          >
            <SparkleIcon class="size-4" />
            <span>AI</span>
          </ButtonGroup.Button>
        </HeaderActionGroup>
      </SplitHeaderRight>
    </>
  );
}

/** The table tabs before the database's tables are known. */
function TabsSkeleton() {
  return (
    <Skeleton.Root
      label="Loading tables"
      class="ml-2 flex items-center gap-1.5"
    >
      <Skeleton.Box radius="full" class="h-7 w-20" />
      <Skeleton.Box radius="full" class="h-7 w-16" />
    </Skeleton.Root>
  );
}
