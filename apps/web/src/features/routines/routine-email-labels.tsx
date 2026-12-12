import { t } from '@app/lib/i18n';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import TagSimpleIcon from '@icon/system/regular/tag-simple.svg';
import { useEmailUserLabelsQuery } from '@queries/email/labels';
import { useMailAccountsQuery } from '@queries/email/mail-accounts';
import {
  formatLabelPath,
  type NestedLabel,
  nestLabels,
} from '@queries/email/nested-labels';
import { queryReadyGate } from '@queries/gate';
import type { ApiLabel } from '@service-email/generated/schemas/apiLabel';
import { ApiLabelType } from '@service-email/generated/schemas/apiLabelType';
import { Button, Checkbox, cn, Input } from '@ui';
import { type Accessor, createMemo, createSignal, For, Show } from 'solid-js';
import type { RoutineTriggerDraft } from './core/routine-triggers';

type LabelGroup = {
  account: string;
  labels: NestedLabel<ApiLabel>[];
};

/** Whether a trigger watching `inboxes` (none: every inbox) sees `linkId`. */
function watches(inboxes: readonly string[] | undefined, linkId: string) {
  return !inboxes?.length || inboxes.includes(linkId);
}

/**
 * The chosen labels a trigger watching `inboxes` can still see: a label in an
 * inbox it no longer watches never fires, so it goes. A label not found
 * (`linkOf` gives nothing) stays, so a slow or failed read drops nothing.
 */
export function labelsInInboxes(
  labels: readonly string[],
  inboxes: readonly string[] | undefined,
  linkOf: (label: string) => string | undefined
): string[] {
  return labels.filter((label) => {
    const linkId = linkOf(label);
    return linkId === undefined || watches(inboxes, linkId);
  });
}

/**
 * Drops, from email-labeled triggers, chosen labels in inboxes the trigger
 * doesn't watch. Reads labels only while such a trigger has labels.
 */
export function createLabelInboxPruner(
  triggers: Accessor<readonly RoutineTriggerDraft[]>
) {
  const labels = useEmailUserLabelsQuery(() =>
    triggers().some(
      (trigger) => trigger.kind === 'event' && !!trigger.labels?.length
    )
  );
  const links = createMemo(
    () =>
      new Map(
        queryReadyGate(labels)
          ? labels.data.labels.map((label) => [label.id, label.linkId] as const)
          : []
      )
  );
  return (next: RoutineTriggerDraft[]): RoutineTriggerDraft[] =>
    next.map((trigger) => {
      if (trigger.kind !== 'event' || !trigger.labels?.length) return trigger;
      const kept = labelsInInboxes(trigger.labels, trigger.inboxes, (id) =>
        links().get(id)
      );
      if (kept.length === trigger.labels.length) return trigger;
      return { ...trigger, labels: kept.length ? kept : undefined };
    });
}

/**
 * The labels of the inboxes a trigger watches (every inbox the viewer owns
 * or manages when it names none), as each inbox's tree under its address.
 * Never suspends.
 */
function createLabelGroups(inboxes?: Accessor<string[] | undefined>) {
  const labels = useEmailUserLabelsQuery(() => true);
  const accounts = useMailAccountsQuery();
  const groups = createMemo((): LabelGroup[] => {
    const all = queryReadyGate(labels)
      ? labels.data.labels.filter((label) => label.type === ApiLabelType.User)
      : [];
    return (accounts.data?.links ?? [])
      .filter((link) => watches(inboxes?.(), link.id))
      .map((link) => ({
        account: link.email_address,
        labels: nestLabels(
          all.filter((label) => label.linkId === link.id),
          link.provider
        ),
      }))
      .filter((group) => group.labels.length > 0);
  });
  const names = createMemo(
    () =>
      new Map(
        groups().flatMap((group) =>
          group.labels.map(
            (item) => [item.label.id, formatLabelPath(item.path)] as const
          )
        )
      )
  );
  return {
    groups,
    name: (id: string) => names().get(id),
    loading: () => labels.isPending || accounts.isPending,
    failed: () => labels.isError || accounts.isError,
  };
}

/** The accessible name of a chosen label's pill, which removes it. */
function removeLabel(name: string | undefined) {
  return name
    ? t('routineFilters.removeLabel', { name })
    : t('routineFilters.removeUnknownLabel');
}

/** Which labels a thread must gain one of; none chosen is any label. */
export function RoutineEmailLabels(props: {
  labels: string[];
  /** The inboxes (email link ids) the trigger watches; none is every inbox. */
  inboxes?: string[];
  onChange: (labels: string[]) => void;
}) {
  const groups = createLabelGroups(() => props.inboxes);
  const [choosing, setChoosing] = createSignal(false);
  const [search, setSearch] = createSignal('');
  const chosen = (id: string) => props.labels.includes(id);
  const toggle = (id: string) =>
    props.onChange(
      chosen(id)
        ? props.labels.filter((label) => label !== id)
        : [...props.labels, id]
    );
  const shown = () => {
    const text = search().trim().toLowerCase();
    return groups
      .groups()
      .map((group) => ({
        ...group,
        // The provider's own name ("Finance/Invoices") or the one shown.
        labels: group.labels.filter((item) =>
          [item.label.name, formatLabelPath(item.path)].some((name) =>
            name.toLowerCase().includes(text)
          )
        ),
      }))
      .filter((group) => group.labels.length > 0);
  };
  const severalAccounts = () => groups.groups().length > 1;
  return (
    <div class="mb-3 grid gap-1.5">
      <span class="text-xs font-medium">{t('routineFilters.labels')}</span>
      <div class="flex flex-wrap gap-1.5">
        <Button
          variant="secondary"
          size="sm"
          aria-pressed={props.labels.length === 0}
          onClick={() => props.onChange([])}
        >
          {t('routineFilters.anyLabel')}
        </Button>
        <For each={props.labels}>
          {(id) => (
            <Button
              variant="secondary"
              size="sm"
              aria-pressed={true}
              aria-label={removeLabel(groups.name(id))}
              onClick={() => toggle(id)}
            >
              <TagSimpleIcon class="size-3.5" />
              {groups.name(id) ?? t('routineFilters.unknownLabel')}
            </Button>
          )}
        </For>
        <Button
          variant="secondary"
          size="sm"
          aria-expanded={choosing()}
          onClick={() => setChoosing(!choosing())}
        >
          {t('routineFilters.chooseLabels')}
          <CaretDownIcon
            class={cn(
              'size-3 transition-transform',
              choosing() && 'rotate-180'
            )}
          />
        </Button>
      </div>
      <Show when={choosing()}>
        <div class="grid gap-1 rounded-lg border border-edge-muted p-1.5">
          <Input
            size="sm"
            aria-label={t('routineFilters.searchLabels')}
            placeholder={t('routineFilters.searchLabels')}
            value={search()}
            onInput={(e) => setSearch(e.currentTarget.value)}
          />
          <div class="max-h-52 overflow-y-auto">
            <Show
              when={!groups.loading()}
              fallback={
                <p class="p-2 text-xs text-ink-muted">
                  {t('routineFilters.loadingLabels')}
                </p>
              }
            >
              <Show when={groups.failed()}>
                <p class="p-2 text-xs text-failure">
                  {t('routineFilters.labelsUnavailable')}
                </p>
              </Show>
              <Show
                when={shown().length}
                fallback={
                  <p class="p-2 text-xs text-ink-muted">
                    {search().trim()
                      ? t('routineFilters.noLabelMatches')
                      : t('routineFilters.noLabels')}
                  </p>
                }
              >
                <For each={shown()}>
                  {(group) => (
                    <div class="grid">
                      <Show when={severalAccounts()}>
                        <p class="truncate px-2 pb-0.5 pt-2 text-xs font-medium text-ink-muted">
                          {group.account}
                        </p>
                      </Show>
                      <For each={group.labels}>
                        {(item) => (
                          <Checkbox
                            size="sm"
                            class="flex rounded-md py-1 pr-2 text-xs not-touch:hover:bg-hover touch:min-h-11"
                            style={{
                              'padding-left': `${0.5 + (item.path.length - 1)}rem`,
                            }}
                            checked={chosen(item.label.id)}
                            onChange={() => toggle(item.label.id)}
                          >
                            <Checkbox.Control />
                            <Checkbox.Label class="flex min-w-0 items-center gap-2">
                              <TagSimpleIcon class="size-3.5 shrink-0 text-ink-muted" />
                              <span class="truncate">
                                {search().trim()
                                  ? formatLabelPath(item.path)
                                  : item.leaf}
                              </span>
                            </Checkbox.Label>
                          </Checkbox>
                        )}
                      </For>
                    </div>
                  )}
                </For>
              </Show>
            </Show>
          </div>
        </div>
      </Show>
    </div>
  );
}

/** The chosen labels on a trigger's chip, such as "Finance / Invoices". */
export function RoutineEmailLabelsLabel(props: { labels: string[] }) {
  const groups = createLabelGroups();
  const label = () => {
    const count = props.labels.length;
    if (!count) return t('routineFilters.anyLabel');
    const [first, second] = props.labels.map(groups.name);
    if (count === 1 && first) return first;
    if (count === 2 && first && second)
      return t('routineFilters.eitherLabel', { first, second });
    return t('routineFilters.labelCount', { count });
  };
  return <span>{label()}</span>;
}
