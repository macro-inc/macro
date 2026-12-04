import { t } from '@app/lib/i18n';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import { cn } from '@ui';
import { createSignal, For, type JSX, Show } from 'solid-js';
import {
  PERMISSION_STATES,
  type PermissionKind,
  type PermissionState,
  type PermissionTarget,
} from '../core/model';
import {
  type EntityOption,
  type ExceptionChoice,
  exceptionChoices,
  exceptionTarget,
  type KindException,
  type KindRow,
} from '../core/policy-table';
import { EntityIcon } from './entity-icon';
import { EntityPicker } from './entity-picker';
import { PermissionSelect } from './permission-select';
import { choiceLabel, kindLabel, stateLabel } from './settings-wording';

type PendingException = { kind: PermissionKind } & EntityOption;

/**
 * Design 10's "Action defaults and entity exceptions": one accordion row per
 * action with its default, and inside it the action's exceptions by entity.
 * Which rows are open and an exception being added are this table's own
 * state; every saved choice goes out through the callbacks. Below 480px of
 * its container the rows stack: the name, then a full-width menu.
 */
export function PermissionTable(props: {
  rows: readonly KindRow[];
  disabled?: boolean;
  onSetDefault: (kind: PermissionKind, state: PermissionState) => void;
  onSetException: (target: PermissionTarget, choice: ExceptionChoice) => void;
}) {
  const [expanded, setExpanded] = createSignal<readonly PermissionKind[]>([]);
  const [pending, setPending] = createSignal<PendingException>();
  const isOpen = (kind: PermissionKind) => expanded().includes(kind);
  const toggle = (kind: PermissionKind) =>
    setExpanded((open) =>
      open.includes(kind)
        ? open.filter((other) => other !== kind)
        : [...open, kind]
    );

  return (
    <div class="@container flex flex-col">
      <div class="flex h-8.5 items-center border-b border-edge-muted text-[13px] leading-4 text-ink-muted @max-[480px]:hidden">
        <span class="min-w-0 flex-1">{t('agentPermissions.columnAction')}</span>
        <span class="w-44 shrink-0">{t('agentPermissions.columnDefault')}</span>
      </div>
      <For each={props.rows}>
        {(row, index) => (
          <div
            class={cn(
              index() < props.rows.length - 1 && 'border-b border-edge-muted'
            )}
          >
            <KindRowLine
              row={row}
              open={isOpen(row.kind)}
              disabled={props.disabled}
              onToggle={() => toggle(row.kind)}
              onSetDefault={(state) => props.onSetDefault(row.kind, state)}
            />
            <Show when={isOpen(row.kind)}>
              <KindExceptions
                row={row}
                pending={pending()?.kind === row.kind ? pending() : undefined}
                disabled={props.disabled}
                onPick={(option) => setPending({ kind: row.kind, ...option })}
                onPendingChoice={(choice) => {
                  const added = pending();
                  setPending(undefined);
                  if (!added || choice === 'default') return;
                  props.onSetException(
                    { entity: added.entity, kind: row.kind },
                    choice
                  );
                }}
                onSetException={props.onSetException}
              />
            </Show>
          </div>
        )}
      </For>
    </div>
  );
}

function KindRowLine(props: {
  row: KindRow;
  open: boolean;
  disabled?: boolean;
  onToggle: () => void;
  onSetDefault: (state: PermissionState) => void;
}) {
  const label = () => kindLabel(props.row.kind);
  const panelId = () => `agent-permissions-${props.row.kind}`;
  return (
    <div class="flex min-h-12 flex-wrap items-center gap-x-3 gap-y-2 py-2">
      <button
        type="button"
        class="flex min-w-0 flex-1 items-center gap-2.5 text-left outline-none keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted rounded-md"
        aria-expanded={props.open}
        aria-controls={panelId()}
        onClick={() => props.onToggle()}
      >
        <CaretRightIcon
          class={cn(
            'size-3.5 shrink-0 text-ink-muted transition-transform motion-reduce:transition-none',
            props.open && 'rotate-90'
          )}
        />
        <span class="text-sm font-medium text-ink">{label()}</span>
        <Show when={props.row.exceptions.length > 0}>
          <span class="ml-1 text-xs text-ink-muted">
            {t('agentPermissions.exceptionCount', {
              count: props.row.exceptions.length,
            })}
          </span>
        </Show>
      </button>
      <PermissionSelect
        label={t('agentPermissions.defaultLabel', { kind: label() })}
        options={PERMISSION_STATES.map((state) => ({
          id: state,
          name: stateLabel(state),
        }))}
        value={props.row.defaultState}
        disabled={props.disabled}
        onChange={(id) => {
          const state = PERMISSION_STATES.find((known) => known === id);
          if (state) props.onSetDefault(state);
        }}
      />
    </div>
  );
}

function KindExceptions(props: {
  row: KindRow;
  pending: PendingException | undefined;
  disabled?: boolean;
  onPick: (option: EntityOption) => void;
  onPendingChoice: (choice: ExceptionChoice) => void;
  onSetException: (target: PermissionTarget, choice: ExceptionChoice) => void;
}) {
  const kind = () => kindLabel(props.row.kind);
  const pickable = () =>
    props.row.options.filter(
      (option) => option.entity !== props.pending?.entity
    );
  const choices = () =>
    exceptionChoices(props.row.defaultState).map((choice) => ({
      id: choice,
      name: choiceLabel(choice, props.row.defaultState),
    }));
  const parseChoice = (id: string) =>
    exceptionChoices(props.row.defaultState).find((choice) => choice === id);
  const following = () => props.row.followingDefault - (props.pending ? 1 : 0);

  return (
    <div
      id={`agent-permissions-${props.row.kind}`}
      class="flex flex-col pb-3.5 pl-6 pt-1 touch:pl-3"
    >
      <div class="flex min-h-8 items-center justify-between gap-2">
        <h4 class="text-[13px] font-medium leading-4 text-ink">
          {t('agentPermissions.exceptionsTitle', { kind: kind() })}
        </h4>
        <Show when={pickable().length > 0}>
          <EntityPicker
            options={pickable()}
            disabled={props.disabled}
            onPick={props.onPick}
          />
        </Show>
      </div>
      <For each={props.row.exceptions}>
        {(exception) => (
          <ExceptionLine exception={exception}>
            <PermissionSelect
              label={t('agentPermissions.exceptionLabel', {
                entity: exceptionName(exception),
                kind: kind(),
              })}
              options={choices()}
              value={exception.state}
              disabled={props.disabled}
              onChange={(id) => {
                const choice = parseChoice(id);
                if (choice) {
                  props.onSetException(
                    exceptionTarget(props.row.kind, exception),
                    choice
                  );
                }
              }}
            />
          </ExceptionLine>
        )}
      </For>
      <Show when={props.pending}>
        {(added) => (
          <ExceptionLine
            exception={{
              type: 'entity',
              entity: added().entity,
              label: added().label,
              state: props.row.defaultState,
            }}
          >
            <PermissionSelect
              label={t('agentPermissions.exceptionLabel', {
                entity: added().label,
                kind: kind(),
              })}
              options={choices()}
              value={undefined}
              placeholder={t('agentPermissions.choosePermission')}
              disabled={props.disabled}
              onChange={(id) => {
                const choice = parseChoice(id);
                if (choice) props.onPendingChoice(choice);
              }}
            />
          </ExceptionLine>
        )}
      </Show>
      <p class="mt-1.5 text-[13px] leading-4 text-ink-muted">
        <FollowNote
          kind={kind()}
          following={following()}
          candidates={props.row.options.length + props.row.exceptions.length}
        />
      </p>
    </div>
  );
}

function exceptionName(exception: KindException): string {
  return exception.type === 'method'
    ? t('agentPermissions.methodException', {
        entity: exception.label,
        method: exception.method,
      })
    : exception.label;
}

function ExceptionLine(props: {
  exception: KindException;
  children: JSX.Element;
}) {
  return (
    <div class="flex min-h-12 flex-wrap items-center gap-x-3 gap-y-2 py-1.5">
      <div class="flex min-w-0 flex-1 items-center gap-3">
        <EntityIcon entity={props.exception.entity} />
        <div class="flex min-w-0 flex-col">
          <span class="truncate text-sm text-ink">
            {exceptionName(props.exception)}
          </span>
          <Show
            when={props.exception.type === 'method' && props.exception.summary}
          >
            {(summary) => (
              <span class="truncate text-xs text-ink-muted">{summary()}</span>
            )}
          </Show>
        </div>
      </div>
      {props.children}
    </div>
  );
}

function FollowNote(props: {
  kind: string;
  following: number;
  candidates: number;
}) {
  return (
    <Show
      when={props.candidates > 0}
      fallback={t('agentPermissions.noEntities', { kind: props.kind })}
    >
      <Show
        when={props.following > 0}
        fallback={t('agentPermissions.allExcepted', { kind: props.kind })}
      >
        {t('agentPermissions.othersFollowDefault', {
          count: props.following,
          kind: props.kind,
        })}
      </Show>
    </Show>
  );
}
