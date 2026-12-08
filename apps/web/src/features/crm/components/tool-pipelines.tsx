import { Tool } from '@core/component/AI/component/tool/Tool';
import { CrmRecordIcon } from '@core/component/CrmRecordIcon';
import Kanban from '@icon/system/regular/kanban.svg';
import User from '@icon/system/regular/user.svg';
import { For, Show } from 'solid-js';

type Pipeline = {
  name: string;
  /** Missing for a generic pipeline. */
  tracks?: string | null;
  fields: { name: string; options?: string[] | null }[];
};
type TrackedRecord = {
  id: string;
  name?: string | null;
  detail?: string | null;
};
type Entry = {
  /** Missing in a generic pipeline. */
  record?: TrackedRecord | null;
  fields: { [field: string]: unknown };
  currencies?: Record<string, string> | null;
};
type UpdatedEntry = {
  record?: TrackedRecord | null;
  changes: {
    field: string;
    before: unknown;
    after: unknown;
    beforeCurrency?: string | null;
    afterCurrency?: string | null;
  }[];
};

const monetaryFormat = new Intl.NumberFormat(undefined, {
  maximumFractionDigits: 6,
});

/** A field value as one line: people by email, lists joined. */
export function formatFieldValue(
  value: unknown,
  currency?: string | null
): string {
  if (value === null || value === undefined) return 'empty';
  if (Array.isArray(value))
    return value.map((item) => formatFieldValue(item)).join(', ');
  if (typeof value === 'string') return value.replace(/^macro\|/, '');
  if (typeof value === 'number')
    return currency
      ? `${currency} ${monetaryFormat.format(value)}`
      : value.toLocaleString();
  return String(value);
}

export function recordName(record: TrackedRecord | null | undefined) {
  if (!record) return 'Entry';
  return record.name ?? record.detail ?? record.id;
}

/** A generic pipeline's entry reads by its first filled-in field. */
function entryName(entry: Entry) {
  if (entry.record) return recordName(entry.record);
  const [first] = Object.values(entry.fields);
  return first === undefined ? recordName(null) : formatFieldValue(first);
}

export function entrySummary(entry: Entry) {
  return Object.entries(entry.fields)
    .slice(0, 3)
    .map(([name, value]) => {
      const currency =
        entry.currencies && Object.hasOwn(entry.currencies, name)
          ? entry.currencies[name]
          : undefined;
      return `${name}: ${formatFieldValue(value, currency)}`;
    })
    .join(' · ');
}

function RecordIcon(props: { record?: TrackedRecord | null }) {
  const isContact = () => props.record?.detail?.includes('@') === true;
  return (
    <Show when={props.record} fallback={<Kanban class="size-4" />}>
      <Show
        when={isContact()}
        fallback={
          <CrmRecordIcon
            targetType="crm_company"
            recordId={props.record?.id}
            size="sm"
          />
        }
      >
        <User class="size-4" />
      </Show>
    </Show>
  );
}

function Line(props: { title: string; subtitle?: string }) {
  return (
    <div class="min-w-0 flex-1">
      <div class="truncate text-xs text-ink">{props.title}</div>
      <Show when={props.subtitle}>
        {(subtitle) => (
          <div class="truncate text-xs text-ink-placeholder">{subtitle()}</div>
        )}
      </Show>
    </div>
  );
}

export function PipelinesToolResponse(props: { pipelines: Pipeline[] }) {
  return (
    <Tool.List>
      <Show
        when={props.pipelines.length > 0}
        fallback={<Tool.ListItem>No pipelines.</Tool.ListItem>}
      >
        <For each={props.pipelines}>
          {(pipeline) => (
            <Tool.ListItem icon={<Kanban class="size-4" />}>
              <Line
                title={pipeline.name}
                subtitle={
                  pipeline.fields
                    .find((field) => field.name === 'Stage')
                    ?.options?.join(' → ') ??
                  (pipeline.tracks
                    ? `Tracks ${pipeline.tracks}s`
                    : 'Generic pipeline')
                }
              />
            </Tool.ListItem>
          )}
        </For>
      </Show>
    </Tool.List>
  );
}

export function PipelineEntriesToolResponse(props: {
  entries: Entry[];
  empty: string;
  /** Entries listed after `entries`, each subtitled with this note. */
  noted?: { entries: Entry[]; note: string };
}) {
  const noted = () => props.noted?.entries ?? [];
  return (
    <Tool.List>
      <Show when={props.entries.length === 0 && noted().length === 0}>
        <Tool.ListItem>{props.empty}</Tool.ListItem>
      </Show>
      <For each={props.entries}>
        {(entry) => (
          <Tool.ListItem icon={<RecordIcon record={entry.record} />}>
            <Line title={entryName(entry)} subtitle={entrySummary(entry)} />
          </Tool.ListItem>
        )}
      </For>
      <For each={noted()}>
        {(entry) => (
          <Tool.ListItem icon={<RecordIcon record={entry.record} />}>
            <Line
              title={entryName(entry)}
              subtitle={[props.noted?.note, entrySummary(entry)]
                .filter(Boolean)
                .join(' · ')}
            />
          </Tool.ListItem>
        )}
      </For>
    </Tool.List>
  );
}

export function UpdatedEntriesToolResponse(props: { updated: UpdatedEntry[] }) {
  return (
    <Tool.List>
      <For each={props.updated}>
        {(entry) => (
          <Tool.ListItem icon={<RecordIcon record={entry.record} />}>
            <Line
              title={recordName(entry.record)}
              subtitle={entry.changes
                .map(
                  (change) =>
                    `${change.field}: ${formatFieldValue(change.before, change.beforeCurrency)} → ${formatFieldValue(change.after, change.afterCurrency)}`
                )
                .join(' · ')}
            />
          </Tool.ListItem>
        )}
      </For>
    </Tool.List>
  );
}
