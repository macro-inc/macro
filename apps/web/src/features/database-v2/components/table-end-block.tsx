import { DATABASES_DOCS_URL } from '@app/constants/docs-links';
import { openExternalUrl } from '@core/util/url';
import PlusIcon from '@icon/system/regular/plus.svg';
import UploadIcon from '@icon/system/regular/upload.svg';
import { Button } from '@ui/components/Button';
import { PillButton } from '@ui/components/PillButton';
import { For, type JSX, Match, Show, Switch } from 'solid-js';
import {
  GHOST_ROWS_HEIGHT,
  ghostRows,
  type TableEnd,
} from '../primitives/table-end';

type TableEndActions = {
  onNewRecord?: () => void;
  onImportCsv?: () => void;
  onClearFilters?: () => void;
};

export type TableEndBlockProps = TableEndActions & {
  end: TableEnd;
  /** The px left below the rows, for the ghost rows. */
  space: number;
};

const ADD_RECORDS = 'Add a record or bring them in from a CSV';

const hiddenBy = (filters: number) =>
  `Hidden by ${filters} ${filters === 1 ? 'filter' : 'filters'}`;

/**
 * What follows a table's last row: the end block, the empty table or no
 * results. Each button shows only when its host can do what it says.
 */
export function TableEndBlock(props: TableEndBlockProps) {
  const visual = () => ghostRows(props.space);
  return (
    <Switch>
      <Match when={props.end.kind === 'no-columns'}>
        <Block>
          <p class="text-sm text-ink-muted">Add a column to get started</p>
        </Block>
      </Match>
      <Match when={props.end.kind === 'empty'}>
        <Block visual={visual()}>
          <h2 class="text-base font-semibold text-ink">No records yet</h2>
          <p class="text-sm text-ink-muted">{ADD_RECORDS}</p>
          <Actions>
            <NewRecord onClick={props.onNewRecord} />
            <ImportCsv onClick={props.onImportCsv} />
          </Actions>
          <Button
            variant="link"
            size="sm"
            onClick={() => openExternalUrl(DATABASES_DOCS_URL)}
          >
            Learn how databases work
          </Button>
        </Block>
      </Match>
      <Match when={props.end.kind === 'no-results' && props.end}>
        {(end) => (
          <Block>
            <h2 class="text-base font-semibold text-ink">No matches</h2>
            <p class="text-sm text-ink-muted">{hiddenBy(end().filters)}</p>
            <Actions>
              <ClearFilters onClick={props.onClearFilters} />
            </Actions>
          </Block>
        )}
      </Match>
      <Match
        when={
          props.end.kind === 'end' &&
          props.end.filters > 0 &&
          (props.onNewRecord || props.onClearFilters) &&
          props.end
        }
      >
        {(end) => (
          <Block>
            <p class="text-sm text-ink-muted">{hiddenBy(end().filters)}</p>
            <Actions>
              <NewRecord onClick={props.onNewRecord} />
              <ClearFilters onClick={props.onClearFilters} />
            </Actions>
          </Block>
        )}
      </Match>
      <Match
        when={
          props.end.kind === 'end' && (props.onNewRecord || props.onImportCsv)
        }
      >
        <Block visual={visual()}>
          <p class="text-sm text-ink-muted">{ADD_RECORDS}</p>
          <Actions>
            <NewRecord onClick={props.onNewRecord} />
            <ImportCsv onClick={props.onImportCsv} />
          </Actions>
        </Block>
      </Match>
    </Switch>
  );
}

function Block(props: {
  visual?: keyof typeof GHOST_ROWS_HEIGHT | null;
  children: JSX.Element;
}) {
  return (
    <div class="flex flex-col items-center gap-2 px-4 py-8 text-center">
      <Show when={props.visual}>{(size) => <GhostRows size={size()} />}</Show>
      {props.children}
    </div>
  );
}

function Actions(props: { children: JSX.Element }) {
  return (
    <div class="mt-1 flex flex-wrap justify-center gap-2 empty:hidden">
      {props.children}
    </div>
  );
}

function NewRecord(props: { onClick?: () => void }) {
  return (
    <Show when={props.onClick}>
      <PillButton tone="cta" icon={PlusIcon} onClick={props.onClick}>
        New record
      </PillButton>
    </Show>
  );
}

function ImportCsv(props: { onClick?: () => void }) {
  return (
    <Show when={props.onClick}>
      <PillButton tone="subtle" icon={UploadIcon} onClick={props.onClick}>
        Import CSV
      </PillButton>
    </Show>
  );
}

function ClearFilters(props: { onClick?: () => void }) {
  return (
    <Show when={props.onClick}>
      <PillButton tone="subtle" onClick={props.onClick}>
        Clear filters
      </PillButton>
    </Show>
  );
}

/**
 * The design's ghost rows: muted record rows, the middle one raised with a
 * plus, an option pill and an avatar. Drawing only, hidden from readers.
 */
function GhostRows(props: { size: keyof typeof GHOST_ROWS_HEIGHT }) {
  const rows = () =>
    props.size === 'full'
      ? (['muted', 'raised', 'muted'] as const)
      : (['raised', 'muted'] as const);
  return (
    <div
      aria-hidden="true"
      class="mb-3 flex w-72 max-w-full flex-col justify-between"
      style={{ height: `${GHOST_ROWS_HEIGHT[props.size]}px` }}
    >
      <For each={rows()}>
        {(row) => (
          <Show
            when={row === 'raised'}
            fallback={
              <div class="flex h-10 items-center gap-2 rounded-lg bg-ink/4 px-3">
                <div class="size-5 rounded-full bg-ink/8" />
                <div class="h-2 w-28 rounded-full bg-ink/8" />
              </div>
            }
          >
            <div class="flex h-11 items-center gap-2 rounded-lg border border-edge-muted bg-panel px-3 shadow-sm">
              <PlusIcon class="size-4 text-ink-muted" />
              <div class="h-2 w-20 rounded-full bg-ink/15" />
              <div class="ml-auto h-5 w-14 rounded-full border border-edge-muted" />
              <div class="size-5 rounded-full bg-ink/15" />
            </div>
          </Show>
        )}
      </For>
    </div>
  );
}
