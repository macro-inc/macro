import { t } from '@app/lib/i18n';
import ArrowRightIcon from '@icon/system/regular/arrow-right.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import type { CollectionNode } from '@kobalte/core';
import { Button, Card, Select, SelectFieldTrigger } from '@ui';
import { For, Match, Show, Switch } from 'solid-js';
import { createStore } from 'solid-js/store';
import {
  PERMISSION_STATES,
  type PermissionState,
  type ProposedChange,
} from '../core/model';
import { proposalEntity } from '../core/permissions';
import { RichText } from './rich-text';
import {
  type MethodLabel,
  proposalQuestion,
  segmentsText,
  stateName,
  targetAction,
  targetEntity,
  targetMethod,
} from './wording';

/** Where a proposal stands for the viewer. */
export type ProposalStatus = 'open' | 'applying' | 'applied' | 'not_changed';

export type PermissionProposalCardProps = {
  agent: string;
  proposed: readonly ProposedChange[];
  status: ProposalStatus;
  /** "Read is already allowed.", the changes applied at once, and so on. */
  note?: string;
  /** The viewer owns the policy, so may apply or deny. */
  canAnswer: boolean;
  /** Who can, when the viewer can't. */
  owner: string;
  /** Why the last apply failed. */
  error?: string;
  /** Applies the Proposed column, as edited, row for row. */
  onApply: (states: PermissionState[]) => void;
  onDeny: () => void;
  /** Absent when the viewer can't reach the agent's settings. */
  onEditPermissions?: () => void;
  /** A single method's entity and kind from the catalog, when loaded. */
  methodLabel?: (method: string) => MethodLabel | undefined;
};

/**
 * An agent's proposal to loosen its own permissions (a ChangePermissions
 * call, design 21): Current vs Proposed, with the Proposed column editable,
 * for the person to apply, deny, or take to settings.
 */
export function PermissionProposalCard(props: PermissionProposalCardProps) {
  const question = () => proposalQuestion(props.agent, props.proposed);
  return (
    <Switch>
      <Match when={props.status === 'not_changed'}>
        <div
          class="flex min-h-8 min-w-0 items-center gap-1.5 py-1 text-sm"
          data-permission-proposal="not_changed"
        >
          <span class="min-w-0 truncate text-ink-muted">
            {segmentsText(question())}
          </span>
          <span class="shrink-0 text-ink">
            {t('agentPermissionsChat.notChanged')}
          </span>
        </div>
      </Match>
      <Match when={true}>
        <ProposalBody {...props} question={question()} />
      </Match>
    </Switch>
  );
}

function ProposalBody(
  props: PermissionProposalCardProps & {
    question: ReturnType<typeof proposalQuestion>;
  }
) {
  const [states, setStates] = createStore<PermissionState[]>(
    props.proposed.map((change) => change.proposed)
  );
  // Several changes to one entity read as its action table ("Write · 6
  // tools"); one change, or changes across entities, name the entity.
  const oneEntity = () =>
    props.proposed.length > 1 && proposalEntity(props.proposed) !== undefined;
  const method = (change: ProposedChange): MethodLabel | undefined =>
    'method' in change.target
      ? props.methodLabel?.(change.target.method)
      : undefined;
  const editable = () => props.canAnswer && props.status === 'open';
  return (
    <Card
      variant="filled"
      depth={3}
      role="region"
      aria-label={t('agentPermissionsChat.proposalLabel')}
      class="overflow-hidden text-ink"
      data-permission-proposal={props.status}
    >
      <Card.Header class="gap-3 px-4 pt-4 pb-1">
        <p class="text-base leading-5 [overflow-wrap:anywhere]">
          <RichText segments={props.question} />
        </p>
        <div
          role="table"
          class="grid min-w-0 items-center gap-x-4 text-sm"
          classList={{
            'grid-cols-[minmax(0,1fr)_auto_minmax(7rem,auto)]': oneEntity(),
            'grid-cols-[minmax(0,1fr)_auto_auto_auto_minmax(7rem,auto)]':
              !oneEntity(),
          }}
        >
          <div role="row" class="contents text-xs text-ink-muted">
            <Show when={!oneEntity()}>
              <span role="columnheader" class="pb-1">
                {t('agentPermissionsChat.columnEntity')}
              </span>
            </Show>
            <span role="columnheader" class="pb-1">
              {t('agentPermissionsChat.columnAction')}
            </span>
            <span role="columnheader" class="pb-1">
              {t('agentPermissionsChat.columnCurrent')}
            </span>
            <Show when={!oneEntity()}>
              <span role="presentation" />
            </Show>
            <span role="columnheader" class="pb-1">
              {t('agentPermissionsChat.columnProposed')}
            </span>
          </div>
          <For each={props.proposed}>
            {(change, index) => (
              <div role="row" class="contents">
                <Show when={!oneEntity()}>
                  <span
                    role="cell"
                    class="flex min-w-0 flex-col border-t border-edge-muted py-1.5"
                  >
                    <span class="truncate">
                      {targetEntity(change.target, undefined, method(change))}
                    </span>
                    <Show when={targetMethod(change.target, method(change))}>
                      {(key) => (
                        <code class="truncate text-xs text-ink-muted">
                          {key()}
                        </code>
                      )}
                    </Show>
                  </span>
                </Show>
                <span
                  role="cell"
                  class="flex min-w-0 items-baseline gap-2 border-t border-edge-muted py-1.5"
                >
                  <span>{targetAction(change.target, method(change))}</span>
                  <Show when={oneEntity()}>
                    <span class="text-xs text-ink-muted">
                      {t('agentPermissionsChat.methodCount', {
                        count: change.methodCount,
                      })}
                    </span>
                  </Show>
                </span>
                <span
                  role="cell"
                  class="border-t border-edge-muted py-1.5 text-ink-muted"
                >
                  {stateName(change.current)}
                </span>
                <Show when={!oneEntity()}>
                  <span
                    role="presentation"
                    class="border-t border-edge-muted py-1.5 text-ink-muted"
                  >
                    <ArrowRightIcon aria-hidden="true" class="size-3.5" />
                  </span>
                </Show>
                <span role="cell" class="border-t border-edge-muted py-1">
                  <Show
                    when={editable()}
                    fallback={
                      <span class="px-2">
                        {stateName(states[index()] ?? change.proposed)}
                      </span>
                    }
                  >
                    <StateSelect
                      value={states[index()] ?? change.proposed}
                      label={`${targetEntity(change.target, undefined, method(change))} ${targetAction(change.target, method(change))}`}
                      onChange={(state) => setStates(index(), state)}
                    />
                  </Show>
                </span>
              </div>
            )}
          </For>
        </div>
        <Show when={props.note}>
          {(note) => <p class="text-sm text-ink-muted">{note()}</p>}
        </Show>
        <Show when={props.error}>
          {(error) => (
            <p class="text-sm text-failure" role="alert">
              {error()}
            </p>
          )}
        </Show>
      </Card.Header>
      <Card.Footer class="border-0 px-4 pt-1 pb-3">
        <Switch>
          <Match when={props.status === 'applied'}>
            <span
              class="ml-auto flex items-center gap-1.5 text-sm text-ink"
              role="status"
            >
              <CheckIcon aria-hidden="true" class="size-4 text-success" />
              {t('agentPermissionsChat.applied')}
            </span>
          </Match>
          <Match when={!props.canAnswer}>
            <span class="text-sm text-ink-muted">
              {t('agentPermissionsChat.onlyOwnerCanApply', {
                name: props.owner,
              })}
            </span>
          </Match>
          <Match when={true}>
            <Card.Actions class="-ml-2">
              <Button
                type="button"
                size="md"
                variant="ghost"
                disabled={props.status === 'applying'}
                onClick={() => props.onDeny()}
              >
                {t('agentPermissionsChat.deny')}
              </Button>
              <Show when={props.onEditPermissions}>
                {(onEdit) => (
                  <Button
                    type="button"
                    size="md"
                    variant="ghost"
                    onClick={() => onEdit()()}
                  >
                    {t('agentPermissionsChat.editPermissions')}
                  </Button>
                )}
              </Show>
            </Card.Actions>
            <Button
              type="button"
              size="md"
              variant="secondary"
              class="ml-auto"
              disabled={props.status === 'applying'}
              onClick={() => props.onApply([...states])}
            >
              {t('agentPermissionsChat.applyChanges', {
                count: props.proposed.length,
              })}
            </Button>
          </Match>
        </Switch>
      </Card.Footer>
    </Card>
  );
}

type StateOption = { value: PermissionState; label: string };

function StateSelect(props: {
  value: PermissionState;
  label: string;
  onChange: (state: PermissionState) => void;
}) {
  const options = (): StateOption[] =>
    PERMISSION_STATES.map((value) => ({ value, label: stateName(value) }));
  const selected = () =>
    options().find((option) => option.value === props.value);
  return (
    <Select<StateOption>
      options={options()}
      value={selected()}
      onChange={(option) => option && props.onChange(option.value)}
      optionValue="value"
      optionTextValue="label"
      gutter={4}
      itemComponent={(item: { item: CollectionNode<StateOption> }) => (
        <Select.Item
          item={item.item}
          class="flex items-center justify-between gap-3 rounded-md px-2 py-1.5 text-sm outline-none data-highlighted:bg-hover"
        >
          <Select.ItemLabel>{item.item.rawValue.label}</Select.ItemLabel>
          <Select.ItemIndicator>
            <CheckIcon class="size-3" />
          </Select.ItemIndicator>
        </Select.Item>
      )}
    >
      <Select.Trigger
        as={SelectFieldTrigger}
        aria-label={props.label}
        class="w-28"
      >
        <Select.Value<StateOption>>
          {(state) => state.selectedOption().label}
        </Select.Value>
        <CaretDownIcon class="size-3 shrink-0 text-ink-extra-muted" />
      </Select.Trigger>
      <Select.Content>
        <Select.Listbox />
      </Select.Content>
    </Select>
  );
}
