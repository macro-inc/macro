import {
  CollapsibleSection,
  useViewShell,
  ViewSidebar,
} from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import PlusIcon from '@icon/system/regular/plus.svg';
import TableIcon from '@icon/system/regular/table.svg';
import { Key } from '@solid-primitives/keyed';
import { createSignal, Show } from 'solid-js';
import type { Pipeline } from '../core/pipeline';
import { CrmListSkeleton } from './list-state';
import { type PipelineMenuActions, PipelineRowMenu } from './pipeline-menu';

export function PipelineSidebar(props: {
  pipelines: Pipeline[];
  activeId?: string;
  loading: boolean;
  error: boolean;
  /**
   * The member's CRM access is denied: no New pipeline, and no section unless
   * there are pipelines to list, a load under way or a failed load to retry.
   */
  denied: boolean;
  canCreate: boolean;
  onCreate(): void;
  onSelect(id: string, event: MouseEvent): void;
  onRetry(): void;
  /** Each pipeline's right-click menu and phone sheet. */
  menu: {
    actions: PipelineMenuActions;
    onOpen(pipeline: Pipeline): void;
    onOpenSheet(pipeline: Pipeline): void;
    onCloseAutoFocus(event: Event): void;
  };
}) {
  const [open, setOpen] = createSignal(true);
  const shell = useViewShell();
  // On a phone the sidebar is itself a sheet, which would take the first tap
  // in the action sheet to close; close it first, as choosing a row does.
  const openSheet = (pipeline: Pipeline) => {
    if (shell.aside.isSheet()) shell.aside.collapse();
    props.menu.onOpenSheet(pipeline);
  };
  const shown = () =>
    !props.denied || props.pipelines.length > 0 || props.loading || props.error;
  return (
    <Show when={shown()}>
      <CollapsibleSection.Root
        sectionId="pipelines"
        sectionLabel={t('crm.pipelines')}
        open={open()}
        onOpenChange={setOpen}
      >
        <CollapsibleSection.Header>
          <CollapsibleSection.Trigger>
            <span>{t('crm.pipelines')}</span>
            <CollapsibleSection.Indicator />
          </CollapsibleSection.Trigger>
        </CollapsibleSection.Header>
        <CollapsibleSection.Content>
          <ViewSidebar.Nav aria-label={t('crm.pipelinesNavigation')}>
            {/* By id, so a rename keeps the row and the focus a menu returns to it. */}
            <Key each={props.pipelines} by={(pipeline) => pipeline.id}>
              {(pipeline) => (
                <PipelineRowMenu
                  pipeline={pipeline()}
                  actions={props.menu.actions}
                  onOpen={props.menu.onOpen}
                  onOpenSheet={openSheet}
                  onCloseAutoFocus={props.menu.onCloseAutoFocus}
                >
                  <ViewSidebar.Item
                    active={props.activeId === pipeline().id}
                    title={pipeline().name}
                    onClick={(event) => props.onSelect(pipeline().id, event)}
                  >
                    <ViewSidebar.Icon>
                      <TableIcon class="size-4" />
                    </ViewSidebar.Icon>
                    <span class="min-w-0 flex-1 truncate">
                      {pipeline().name}
                    </span>
                    <span class="text-xs text-ink-extra-muted">
                      {pipeline().sharing === 'team'
                        ? t('crm.pipelineTeam')
                        : t('crm.pipelinePrivate')}
                    </span>
                  </ViewSidebar.Item>
                </PipelineRowMenu>
              )}
            </Key>
            <Show when={props.loading}>
              <CrmListSkeleton
                label={t('crm.loadingPipelines')}
                count={2}
                panel
              />
            </Show>
            <Show when={props.error}>
              <ViewSidebar.Item onClick={props.onRetry}>
                {t('crm.pipelinesLoadFailed')}
              </ViewSidebar.Item>
            </Show>
            <Show when={!props.denied}>
              <ViewSidebar.Item
                disabled={!props.canCreate}
                onClick={props.onCreate}
              >
                <ViewSidebar.Icon>
                  <PlusIcon class="size-4" />
                </ViewSidebar.Icon>
                <span>{t('crm.newPipeline')}</span>
              </ViewSidebar.Item>
            </Show>
          </ViewSidebar.Nav>
        </CollapsibleSection.Content>
      </CollapsibleSection.Root>
    </Show>
  );
}
