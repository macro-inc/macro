import { t } from '@app/lib/i18n';
import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import LinkBreakIcon from '@icon/system/regular/link-break.svg';
import PushPinSlashIcon from '@icon/system/regular/push-pin-slash.svg';
import { PropertyValuePill } from '@property/component/PropertyValuePill';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import { usePropertiesContext } from '@property/context/PropertiesContext';
import { openPropertyEditor } from '@property/editor/state/propertyEditor';
import type { Property as PropertyT } from '@property/types';
import { getSelectValues, hasValue, toPropertyApiValue } from '@property/utils';
import { TaskDependencyHoverCard } from '@property/views/task-dependency-hover-card';
import { createTaskDependencyQuery } from '@queries/properties/graphql/task-dependency-source';
import { Button } from '@ui';
import {
  type Component,
  type ComponentProps,
  createSignal,
  type JSX,
  Show,
} from 'solid-js';

type InlinePropertyValueProps = {
  property: PropertyT;
  /** Owning entity ID; a composer has no entity yet, so it passes none. */
  entityId?: string;
  /** Label rendered when the property is empty. Defaults to "None". */
  emptyLabel?: JSX.Element;
  class?: string;
  iconClass?: string;
  showLabel?: boolean;
  canManage?: boolean;
  /** The editor the pill opens; see `PropertyValuePill`. */
  editor?: ComponentProps<typeof PropertyValuePill>['editor'];
  /** Text shown in place of the value; see `PropertyValuePill`. */
  valueText?: string;
  /**
   * Unlink for a pill that shows more than `property`, such as the dates pill:
   * when it is offered and what it clears, in place of clearing `property`.
   */
  unlink?: { available: () => boolean; clear: () => Promise<unknown> };
};

/**
 * Inline property pill shown beneath a task title when the side panel is
 * closed. Built from @property primitives — same visual surface as before,
 * but routes through Property.Root / Tooltip / Pill so any property
 * type renders correctly without bespoke per-type components.
 */
export const InlinePropertyValue: Component<InlinePropertyValueProps> = (
  props
) => {
  const ctx = usePropertiesContext();
  const isTaskStatus = () =>
    ctx.entityType === 'TASK' &&
    props.property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS;
  const dependency = createTaskDependencyQuery(() =>
    isTaskStatus() ? (props.entityId ?? '') : ''
  );
  const statusIcon = () => (
    <TaskStatusIcon
      statusId={getSelectValues(props.property)[0]}
      blocked={dependency.data?.taskDependencies?.isBlocked}
      badgeSize={isTouchDevice() ? 16 : 12}
      badgeHover={(hover) => (
        <TaskDependencyHoverCard taskId={props.entityId ?? ''}>
          {hover.children}
        </TaskDependencyHoverCard>
      )}
      size="xs"
      decorative
      class="size-3 shrink-0 touch:size-4"
    />
  );
  const usesInlineEditor = () =>
    ['STRING', 'NUMBER', 'BOOLEAN', 'LINK'].includes(props.property.valueType);
  const canManage = () =>
    props.canManage && ctx.canEdit && !props.property.isMetadata;
  const canUnlink = () => {
    if (!canManage()) return false;
    if (props.unlink) return props.unlink.available();
    return (
      !props.property.isRequired &&
      !props.property.propertyId.startsWith('pending:') &&
      hasValue(props.property)
    );
  };
  const [unlinking, setUnlinking] = createSignal(false);
  const clear = () => {
    if (props.unlink) return props.unlink.clear;
    const cleared = toPropertyApiValue(props.property, null);
    if (!cleared) return;
    return () => ctx.saveHandler.saveProperty(props.property, cleared);
  };
  const unlink = async () => {
    if (unlinking()) return;
    const run = clear();
    if (!run) return;
    setUnlinking(true);
    try {
      await run();
    } catch {
      // The save handler reports the failure and keeps the value.
    } finally {
      setUnlinking(false);
    }
  };

  return (
    <PropertyValuePill
      property={props.property}
      variant="secondary"
      size="xs"
      showLabel={
        props.showLabel ??
        (props.property.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.STATUS &&
          props.property.propertyDefinitionId !==
            SYSTEM_PROPERTY_IDS.PRIORITY &&
          !(
            ctx.entityType === 'TASK' &&
            (props.property.propertyDefinitionId ===
              SYSTEM_PROPERTY_IDS.ASSIGNEES ||
              props.property.propertyDefinitionId ===
                SYSTEM_PROPERTY_IDS.PROJECT)
          ))
      }
      canEdit={ctx.canEdit}
      onSave={ctx.saveHandler.saveProperty}
      onEdit={
        props.entityId && usesInlineEditor()
          ? (property, anchor) =>
              openPropertyEditor(
                [
                  {
                    id: props.entityId!,
                    name: ctx.documentName ?? 'Document',
                    entityType: ctx.entityType,
                  },
                ],
                'direct',
                property,
                { restoreFocus: () => anchor?.focus() }
              )
          : undefined
      }
      class={props.class}
      iconClass={props.iconClass ?? 'size-3 touch:size-4 shrink-0'}
      valueIcon={isTaskStatus() ? statusIcon() : undefined}
      emptyLabel={props.emptyLabel}
      opensProject={
        props.entityId !== undefined &&
        ctx.entityType === 'TASK' &&
        props.property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.PROJECT
      }
      hoverTrailingAction={
        <Show when={canManage()}>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={t('entityActions.unpinProperty')}
            disabled={unlinking()}
            onClick={() =>
              ctx.onPropertyUnpinned?.(
                props.property.propertyId,
                props.property.propertyDefinitionId
              )
            }
          >
            <PushPinSlashIcon class="size-3.5 shrink-0" />
          </Button>
        </Show>
      }
      hoverActions={
        <Show when={canUnlink()}>
          <button
            type="button"
            class="flex w-full min-w-0 items-center gap-2 whitespace-nowrap rounded-md px-2 py-1.5 text-left hover:bg-hover disabled:opacity-50"
            disabled={unlinking()}
            onClick={unlink}
          >
            <LinkBreakIcon class="size-3.5 shrink-0" />
            {unlinking()
              ? t('entityActions.unlinking')
              : t('entityActions.unlinkValue')}
          </button>
        </Show>
      }
      entitySelfFilter={{ entityType: ctx.entityType, blockId: props.entityId }}
      editor={props.editor}
      taskId={isTaskStatus() ? props.entityId : undefined}
      valueText={props.valueText}
    />
  );
};
