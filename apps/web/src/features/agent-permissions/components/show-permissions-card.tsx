import { t } from '@app/lib/i18n';
import ShieldCheckIcon from '@icon/system/regular/shield-check.svg';
import { Button, Card, Item } from '@ui';
import { For, Show } from 'solid-js';
import type { ShowPermissionsRow } from '../core/model';
import {
  levelName,
  stateName,
  targetAction,
  targetEntity,
  targetMethod,
} from './wording';

/**
 * The agent's current permissions for what it asked about (a ShowPermissions
 * call): each target's state and which setting decided it.
 */
export function ShowPermissionsCard(props: {
  agent: string;
  rows: readonly ShowPermissionsRow[];
  reason?: string;
  /** Absent when the viewer can't reach the agent's settings. */
  onEditPermissions?: () => void;
}) {
  return (
    <Card
      variant="filled"
      depth={3}
      role="region"
      aria-label={t('agentPermissionsChat.showLabel')}
      class="overflow-hidden text-ink"
      data-show-permissions
    >
      <Card.Header class="pb-2">
        <Item class="items-start gap-3 border-0 p-0">
          <Item.Media>
            <ShieldCheckIcon />
          </Item.Media>
          <Item.Content class="min-w-0 gap-0.5">
            <Card.Title>
              {t('agentPermissionsChat.showTitle', { agent: props.agent })}
            </Card.Title>
            <Show when={props.reason}>
              {(reason) => (
                <Card.Description class="leading-5 [overflow-wrap:anywhere]">
                  {reason()}
                </Card.Description>
              )}
            </Show>
          </Item.Content>
        </Item>
      </Card.Header>
      <Card.Body class="pt-0">
        <div
          role="table"
          class="grid min-w-0 grid-cols-[minmax(0,1fr)_auto_auto] items-baseline gap-x-4 text-sm"
        >
          <div role="row" class="contents text-xs text-ink-muted">
            <span role="columnheader" class="pb-1">
              {t('agentPermissionsChat.columnEntity')}
            </span>
            <span role="columnheader" class="pb-1">
              {t('agentPermissionsChat.columnAction')}
            </span>
            <span role="columnheader" class="pb-1">
              {t('agentPermissionsChat.columnPermission')}
            </span>
          </div>
          <For each={props.rows}>
            {(row) => (
              <div role="row" class="contents" data-state={row.state}>
                <span
                  role="cell"
                  class="flex min-w-0 flex-col border-t border-edge-muted py-1.5"
                >
                  <span class="truncate">
                    {targetEntity(
                      row.target,
                      row.methods?.[0]?.entityLabel,
                      row.methods?.[0]
                    )}
                  </span>
                  <Show when={targetMethod(row.target, row.methods?.[0])}>
                    {(key) => (
                      <code class="truncate text-xs text-ink-muted">
                        {key()}
                      </code>
                    )}
                  </Show>
                </span>
                <span role="cell" class="border-t border-edge-muted py-1.5">
                  {targetAction(row.target, row.methods?.[0])}
                </span>
                <span
                  role="cell"
                  class="flex flex-col border-t border-edge-muted py-1.5"
                >
                  <span>{stateName(row.state)}</span>
                  <span class="text-xs text-ink-muted">
                    {levelName(row.level, row.target)}
                  </span>
                </span>
              </div>
            )}
          </For>
        </div>
      </Card.Body>
      <Show when={props.onEditPermissions}>
        {(onEdit) => (
          <Card.Footer class="justify-end border-0 pt-0">
            <Button
              type="button"
              size="md"
              variant="secondary"
              onClick={() => onEdit()()}
            >
              {t('agentPermissionsChat.editPermissions')}
            </Button>
          </Card.Footer>
        )}
      </Show>
    </Card>
  );
}
