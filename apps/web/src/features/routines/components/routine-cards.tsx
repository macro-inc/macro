import { t } from '@app/lib/i18n';
import ClockIcon from '@icon/system/regular/clock.svg';
import LightningIcon from '@icon/system/regular/lightning.svg';
import RepeatIcon from '@icon/system/regular/repeat.svg';
import { Key } from '@solid-primitives/keyed';
import { Button } from '@ui';
import { type Component, createUniqueId, type JSX, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { RoutineRow } from '../core/types';
import { RoutineCard } from './routine-card';
import { RoutineRowMenu, type RoutineRowMenuActions } from './routine-row-menu';

/** A trigger group's icon, title and count. */
function RoutineSectionHeader(props: {
  id: string;
  icon: Component<{ class?: string }>;
  title: string;
  count: number;
}) {
  return (
    <div class="flex min-w-0 items-center gap-2 px-1">
      <Dynamic
        component={props.icon}
        aria-hidden="true"
        class="size-3.5 shrink-0 text-ink-muted"
      />
      <h3
        id={props.id}
        class="min-w-0 text-[13px] font-medium leading-5 text-ink-muted"
      >
        {props.title}
      </h3>
      <span class="text-[13px] leading-5 tabular-nums text-ink-placeholder">
        {props.count}
      </span>
    </div>
  );
}

/** Keep the card columns aligned even when a trigger group has few routines. */
export function RoutineCardGrid(
  props: JSX.HTMLAttributes<HTMLUListElement> & {
    ref?: (el: HTMLUListElement) => void;
  }
) {
  return (
    <ul
      {...props}
      class="grid min-w-0 list-none grid-cols-[repeat(auto-fill,minmax(min(100%,19rem),1fr))] gap-3"
    />
  );
}

type Group = {
  key: 'activity' | 'schedule';
  title: string;
  rows: RoutineRow[];
};

/** The routines as cards, by what starts them. */
export function RoutineCardSections(props: {
  groups: Group[];
  pendingId?: string;
  onOpen(id: string): void;
  onToggle(row: RoutineRow): void;
  menu?: RoutineRowMenuActions;
}) {
  const headingId = createUniqueId();
  return (
    <section aria-labelledby={headingId} class="flex min-w-0 flex-col gap-5">
      <h2 id={headingId} class="text-sm font-semibold text-ink">
        {t('routinesList.yourRoutines')}
      </h2>
      {/* Keep open menus mounted when list updates create new row objects. */}
      <Key each={props.groups} by="key">
        {(group) => (
          <section
            aria-labelledby={`${headingId}-${group().key}`}
            class="flex min-w-0 flex-col gap-2"
          >
            <RoutineSectionHeader
              id={`${headingId}-${group().key}`}
              icon={group().key === 'activity' ? LightningIcon : ClockIcon}
              title={group().title}
              count={group().rows.length}
            />
            <RoutineCardGrid>
              <Key each={group().rows} by="id">
                {(row) => (
                  <li class="min-w-0">
                    <RoutineRowMenu
                      row={row()}
                      pending={props.pendingId === row().id}
                      onToggle={props.onToggle}
                      actions={props.menu}
                    >
                      <RoutineCard
                        row={row()}
                        pending={props.pendingId === row().id}
                        onOpen={props.onOpen}
                        onToggle={props.onToggle}
                        menu={props.menu}
                        onStop={props.menu?.onStop}
                        stopPending={props.menu?.stopPending(row()) ?? false}
                      />
                    </RoutineRowMenu>
                  </li>
                )}
              </Key>
            </RoutineCardGrid>
          </section>
        )}
      </Key>
    </section>
  );
}

/** No routines yet: what shows up here, and where to start one. */
export function RoutinesEmpty(props: {
  /** Suggestions sit above; absent where they are off. */
  onOpenDiscover?: () => void;
  onCreate(): void;
}) {
  return (
    <div class="flex flex-col items-center gap-4 px-4 pt-18 text-center">
      <span
        aria-hidden="true"
        class="flex size-12 shrink-0 items-center justify-center rounded-xl bg-active"
      >
        <RepeatIcon class="size-5 text-ink-muted" />
      </span>
      <div class="flex flex-col items-center gap-1">
        <h2 class="text-[17px] font-semibold leading-6 text-ink">
          {t('routinesList.emptyTitle')}
        </h2>
        <p class="max-w-100 text-sm leading-5 text-ink-muted">
          {props.onOpenDiscover
            ? t('routinesList.emptyBody')
            : t('routinesList.emptyBodyNoSuggestions')}
        </p>
      </div>
      <div class="flex flex-wrap items-center justify-center gap-2 pt-1">
        <Button variant="primary" size="md" onClick={() => props.onCreate()}>
          {t('routinesList.newRoutine')}
        </Button>
        <Show when={props.onOpenDiscover}>
          {(open) => (
            <Button variant="secondary" size="md" onClick={() => open()()}>
              {t('routinesList.browseDiscover')}
            </Button>
          )}
        </Show>
      </div>
    </div>
  );
}
