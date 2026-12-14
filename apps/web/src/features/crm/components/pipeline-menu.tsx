import { SoupEntityActionDrawer } from '@app/features/soup/SoupEntityActionDrawer';
import { t } from '@app/lib/i18n';
import {
  ContextMenuContent,
  ContextMenuTrigger,
  CopyMenuItem,
  MenuItem,
  MenuSeparator,
} from '@core/component/ContextMenu';
import { touchHandler } from '@core/directive/touchHandler';
import { isMobile } from '@core/mobile/isMobile';
import ShareIcon from '@icon/share.svg';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import SplitIcon from '@icon/system/regular/columns.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import PencilIcon from '@icon/system/regular/pencil-line.svg';
import TableIcon from '@icon/system/regular/table.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import { ContextMenu } from '@kobalte/core/context-menu';
import {
  type Component,
  For,
  type JSX,
  type ParentProps,
  Show,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';
import type { Pipeline } from '../core/pipeline';
import {
  type PipelineMenuItem,
  pipelineMenuItems,
} from '../core/pipeline-menu';

/** What a pipeline's menu offers; the host decides what each one does. */
export type PipelineMenuActions = {
  /** Whether there is room for another split. */
  canOpenInNewSplit(): boolean;
  openInNewSplit(pipeline: Pipeline): void;
  /** Whether the app has tabs to open a pipeline in. */
  canOpenInNewTab(): boolean;
  openInNewTab(pipeline: Pipeline): void;
  rename(pipeline: Pipeline): void;
  share(pipeline: Pipeline): void;
  /** Resolves to whether the link was copied. */
  copyLink(pipeline: Pipeline): Promise<boolean>;
  trash(pipeline: Pipeline): void;
};

type PipelineMenuAction = {
  id: PipelineMenuItem;
  label: string;
  icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
  run(): void | Promise<unknown>;
  disabled?: boolean;
  copy?: boolean;
  destructive?: boolean;
};

function menuAction(
  item: PipelineMenuItem,
  pipeline: Pipeline,
  actions: PipelineMenuActions
): PipelineMenuAction {
  return match(item)
    .with('open-in-split', (id) => ({
      id,
      label: t('entityActions.openInNewSplit'),
      icon: SplitIcon,
      // Without room for another split the open would replace this one.
      disabled: !actions.canOpenInNewSplit(),
      run: () => actions.openInNewSplit(pipeline),
    }))
    .with('open-in-tab', (id) => ({
      id,
      label: t('entityActions.openInNewTab'),
      icon: ArrowSquareOutIcon,
      run: () => actions.openInNewTab(pipeline),
    }))
    .with('rename', (id) => ({
      id,
      label: t('entityActions.rename'),
      icon: PencilIcon,
      run: () => actions.rename(pipeline),
    }))
    .with('copy-link', (id) => ({
      id,
      label: t('entityActions.copyLink'),
      icon: LinkIcon,
      copy: true,
      run: () => actions.copyLink(pipeline),
    }))
    .with('share', (id) => ({
      id,
      label: t('entityActions.share'),
      icon: ShareIcon,
      run: () => actions.share(pipeline),
    }))
    .with('trash', (id) => ({
      id,
      label: t('crm.pipelineTrashAction'),
      icon: TrashIcon,
      destructive: true,
      run: () => actions.trash(pipeline),
    }))
    .exhaustive();
}

function pipelineMenuGroups(
  pipeline: Pipeline,
  actions: PipelineMenuActions,
  splits: boolean
): PipelineMenuAction[][] {
  return pipelineMenuItems(pipeline, {
    splits,
    tabs: actions.canOpenInNewTab(),
  }).map((group) => group.map((item) => menuAction(item, pipeline, actions)));
}

/**
 * A pipeline row's actions: a right-click menu and, on a phone, a long press
 * that asks the host for its action sheet instead, as project rows do.
 */
export function PipelineRowMenu(
  props: ParentProps<{
    pipeline: Pipeline;
    actions: PipelineMenuActions;
    onOpen(pipeline: Pipeline): void;
    onOpenSheet(pipeline: Pipeline): void;
    onCloseAutoFocus?(event: Event): void;
  }>
) {
  return (
    <ContextMenu
      onOpenChange={(open) => {
        if (open) props.onOpen(props.pipeline);
      }}
    >
      <ContextMenuTrigger
        class="w-full"
        data-pipeline-id={props.pipeline.id}
        disabled={isMobile()}
        ref={(element: HTMLElement) => {
          // A tablet keeps Kobalte's own long press; the handler would cancel it.
          if (isMobile())
            touchHandler(element, () => ({
              onLongPress: () => props.onOpenSheet(props.pipeline),
            }));
        }}
      >
        {props.children}
      </ContextMenuTrigger>
      <ContextMenu.Portal>
        <ContextMenuContent
          class="min-w-48 text-xs text-ink-muted"
          onCloseAutoFocus={props.onCloseAutoFocus}
        >
          <PipelineMenuItems
            pipeline={props.pipeline}
            actions={props.actions}
          />
        </ContextMenuContent>
      </ContextMenu.Portal>
    </ContextMenu>
  );
}

function PipelineMenuItems(props: {
  pipeline: Pipeline;
  actions: PipelineMenuActions;
}) {
  const groups = () => pipelineMenuGroups(props.pipeline, props.actions, true);
  return (
    <For each={groups()}>
      {(group, index) => (
        <>
          <Show when={index() > 0}>
            <MenuSeparator />
          </Show>
          <For each={group}>
            {(action) => (
              <Dynamic
                component={action.copy ? CopyMenuItem : MenuItem}
                text={action.label}
                icon={action.icon}
                disabled={action.disabled}
                class={
                  action.destructive
                    ? 'text-failure-ink data-highlighted:text-failure-ink'
                    : undefined
                }
                onClick={action.run}
                onCopy={async () => (await action.run()) !== false}
              />
            )}
          </For>
        </>
      )}
    </For>
  );
}

/** A phone's sheet of a pipeline's actions, opened by a long press. */
export function PipelineActionSheet(props: {
  pipeline: Pipeline;
  actions: PipelineMenuActions;
  onClose(): void;
}) {
  return (
    <SoupEntityActionDrawer
      entity={undefined}
      leading={
        <div class="flex min-w-0 items-center gap-2 px-4 pb-4 text-sm font-medium text-ink-muted">
          <TableIcon class="size-4 shrink-0" />
          <span class="truncate">{props.pipeline.name}</span>
        </div>
      }
      groups={pipelineMenuGroups(props.pipeline, props.actions, false).map(
        (group) => ({
          items: group.map((action) => ({
            id: action.id,
            label: action.label,
            icon: action.icon,
            disabled: action.disabled,
            destructive: action.destructive,
            copy: action.copy,
            onClick: action.run,
          })),
        })
      )}
      open
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
    />
  );
}
