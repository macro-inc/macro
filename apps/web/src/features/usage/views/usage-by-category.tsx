import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import { Button, cn, Tabs } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { SettingsCard, SettingsSection } from '../../settings/primitives';
import { UsageShareBar } from '../components/usage-share-bar';
import type { UsageContext } from '../context/usage-context';
import {
  describeShare,
  USAGE_CATEGORY_LABELS,
  type UsageBreakdownPeriod,
  type UsageCategoryShare,
  type UsageShare,
  type UsageSource,
} from '../core/usage';

const PERIOD_OPTIONS = [
  { value: 'current', label: 'This period' },
  { value: 'previous', label: 'Last period' },
] as const satisfies readonly { value: UsageBreakdownPeriod; label: string }[];

/**
 * What the period's usage went to: each category's share of the usage and of
 * the limit, largest first. Routines, agent teammates and chats & agents open
 * to their largest sources.
 */
export function UsageByCategory(props: { context: UsageContext }) {
  const breakdown = () => props.context.breakdown;
  return (
    <SettingsSection
      title="Usage by category"
      actions={
        <Tabs
          aria-label="Billing period"
          size="sm"
          touch="inset"
          options={PERIOD_OPTIONS}
          value={breakdown().period()}
          onChange={breakdown().setPeriod}
        />
      }
    >
      <SettingsCard>
        <Show
          when={breakdown().data()}
          fallback={
            <div class="flex flex-col gap-3 p-4" role="status">
              <p class="text-sm text-ink-muted">
                {breakdown().failed()
                  ? "Couldn't load usage by category."
                  : 'Loading usage by category…'}
              </p>
              <Show when={breakdown().failed()}>
                <Button
                  class="self-start"
                  variant="secondary"
                  size="sm"
                  onClick={breakdown().refresh}
                >
                  Try again
                </Button>
              </Show>
            </div>
          }
        >
          {(data) => (
            <Show
              when={data().categories.length > 0}
              fallback={
                <p class="p-4 text-sm text-ink-muted">
                  No AI usage counted in this period.
                </p>
              }
            >
              <For each={data().categories}>
                {(category) => (
                  <CategoryRow context={props.context} category={category} />
                )}
              </For>
            </Show>
          )}
        </Show>
      </SettingsCard>
    </SettingsSection>
  );
}

function CategoryRow(props: {
  context: UsageContext;
  category: UsageCategoryShare;
}) {
  const [open, setOpen] = createSignal(false);
  const label = () => USAGE_CATEGORY_LABELS[props.category.category];
  const bar = () => (
    <UsageShareBar
      label={label()}
      description={describeShare(props.category)}
      percentOfUsage={props.category.percentOfUsage}
      class="flex-1"
    />
  );
  return (
    <div>
      <Show
        when={props.category.top.length > 0}
        fallback={<div class="p-4">{bar()}</div>}
      >
        <button
          type="button"
          aria-expanded={open()}
          aria-label={`${label()}: ${describeShare(props.category)}. Show largest`}
          class="flex w-full items-center gap-3 p-4 text-left hover:bg-hover"
          onClick={() => setOpen(!open())}
        >
          {bar()}
          <CaretDownIcon
            aria-hidden="true"
            class={cn(
              'size-3.5 shrink-0 text-ink-muted transition-transform',
              open() && 'rotate-180'
            )}
          />
        </button>
        <Show when={open()}>
          <ul class="flex flex-col gap-3 px-4 pb-4 pl-8">
            <For each={props.category.top}>
              {(entry) => (
                <li>
                  <SourceRow
                    context={props.context}
                    source={entry.source}
                    share={entry}
                  />
                </li>
              )}
            </For>
          </ul>
        </Show>
      </Show>
    </div>
  );
}

function SourceRow(props: {
  context: UsageContext;
  source: UsageSource;
  share: UsageShare;
}) {
  // Read once per row: a source keeps its kind and id for the row's life.
  const name = props.context.breakdown.sourceName(props.source);
  return (
    <UsageShareBar
      label={name()}
      description={describeShare(props.share)}
      percentOfUsage={props.share.percentOfUsage}
    />
  );
}
