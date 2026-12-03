import { t } from '@app/lib/i18n';
import WarningIcon from '@icon/system/regular/warning.svg';
import { RoutineKnobEntityType } from '@service-scheduled-action/generated/schemas/routineKnobEntityType';
import { For } from 'solid-js';
import { match } from 'ts-pattern';
import { entityNoun } from '../core/knobs';
import type { MissingValue } from '../core/template-draft';

/** What an item kind is called: "document", "channel", or the kind itself. */
export function kindNoun(kind: string) {
  const knobType = Object.values(RoutineKnobEntityType).find(
    (type) => type === kind
  );
  return knobType ? entityNoun(knobType) : kind;
}

/** What the items an event trigger watches are called, by their kind. */
function watchedLabel(kind: string) {
  return match(kind)
    .with('channel', () => t('routineTemplates.watchedChannels'))
    .with('document', () => t('routineTemplates.watchedDocuments'))
    .with('task', () => t('routineTemplates.watchedTasks'))
    .with('email', () => t('routineTemplates.watchedEmail'))
    .with('call', () => t('routineTemplates.watchedCalls'))
    .otherwise(() => t('routineTemplates.watchedItems'));
}

/** A missing value as the list names it: its field, never the author's item. */
function missingLabel(value: MissingValue) {
  const reference = value.reference;
  return match(reference.at)
    .with({ part: 'knob' }, () => reference.label)
    .with({ part: 'trigger_scope' }, () => watchedLabel(reference.kind))
    .with({ part: 'trigger_property' }, () =>
      t('routineTemplates.watchedProjects')
    )
    .with({ part: 'once' }, () => t('routineTemplates.whenItRuns'))
    .with({ part: 'mention' }, () =>
      t('routineTemplates.missingMention', { item: kindNoun(reference.kind) })
    )
    .with({ part: 'agent' }, () =>
      t('routineTemplates.missingAgent', { step: value.step ?? 1 })
    )
    .with({ part: 'time_zone' }, () => reference.label)
    .exhaustive();
}

/**
 * The values a routine from a template still needs, in red: each names its
 * field, and choosing it shows that field.
 */
export function MissingValueList(props: {
  missing: readonly MissingValue[];
  onShow(field: string): void;
}) {
  return (
    <ul class="flex min-w-0 flex-wrap gap-x-3 gap-y-1">
      <For each={props.missing}>
        {(value) => (
          <li class="min-w-0">
            <button
              type="button"
              class="inline-flex items-center gap-1.5 rounded-sm text-left text-sm text-failure underline decoration-failure/50 decoration-dashed underline-offset-4 outline-none hover:decoration-failure focus-visible:ring-2 focus-visible:ring-failure touch:min-h-11"
              onClick={() => props.onShow(value.field)}
            >
              <WarningIcon class="size-3.5 shrink-0" />
              {missingLabel(value)}
            </button>
          </li>
        )}
      </For>
    </ul>
  );
}

/** The same list above a new routine's Create button, under how many. */
export function TemplateMissingValues(props: {
  missing: readonly MissingValue[];
  onShow(field: string): void;
}) {
  const heading = () =>
    t('routineTemplates.fillIn', { count: props.missing.length });
  return (
    <section
      aria-label={heading()}
      class="grid min-w-0 gap-1.5 rounded-xl border border-failure/30 bg-failure-bg px-4 py-3"
    >
      <h2 class="text-sm font-medium text-failure">{heading()}</h2>
      <MissingValueList missing={props.missing} onShow={props.onShow} />
    </section>
  );
}
