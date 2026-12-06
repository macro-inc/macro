import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { Button } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { createUniqueId, For, type JSX, onMount } from 'solid-js';
import { withKnobValue } from '../../routines/core/knobs';
import {
  RoutineSuggestionList,
  type SuggestionListView,
} from '../components/routine-suggestion-list';
import {
  CompactSuggestionCard,
  SuggestionCard,
  type SuggestionCardModel,
} from '../components/suggestion-card';
import {
  type SuggestionItem,
  suggestionAction,
  suggestionLook,
  suggestionSentence,
} from '../core/suggestions';
import type { RoutineSurface } from '../core/surfaces';
import type { SuggestionActions } from '../primitives/suggestion-actions';

/** The list state; suggestions on screen stay through refetches. */
export function suggestionListView(input: {
  suggestions: SuggestionItem[] | undefined;
  generating: boolean;
  failed: boolean;
}): SuggestionListView {
  if (input.suggestions?.length) {
    return { kind: 'items', items: input.suggestions };
  }
  if (input.failed) return { kind: 'error' };
  if (input.suggestions === undefined || input.generating) {
    return { kind: 'loading' };
  }
  return { kind: 'empty' };
}

/** A suggestion as its card shows it, with what the person did to it here. */
function cardModel(
  item: SuggestionItem,
  actions: SuggestionActions,
  sidebar?: RoutineSurface
): SuggestionCardModel {
  return {
    title: item.title,
    look: suggestionLook(item, sidebar),
    surface: item.surfaces[0] ?? 'agents',
    chain: item.chain,
    sentence: suggestionSentence(item, actions.editsFor(item)),
    summary: item.summary,
    action: suggestionAction(item),
    status: actions.statusFor(item),
    picked: item.from === 'for_you',
    drafted: item.kind === 'routine',
    template: item.template,
    ...(item.reason ? { reason: item.reason } : {}),
  };
}

/**
 * One card's wiring: it counts as shown once on screen; the card opens the
 * routine in the editor, or once on, the routine; Turn on saves it in place
 * with the values on the card. Call it once per card, as the card renders.
 */
function cardHandlers(
  item: SuggestionItem,
  actions: SuggestionActions,
  above: () => string[],
  onOpenRoutine: (routineId: string) => void
) {
  onMount(() => actions.shown(item));
  return {
    onOpen() {
      const status = actions.statusFor(item);
      if (status.kind === 'enabled') {
        onOpenRoutine(status.routineId);
        return;
      }
      actions.customize(item);
    },
    onTurnOn() {
      fireAndForget(
        actions.enable(item, above()),
        'routine-suggestions.enable'
      );
    },
    onKnob(name: string, value: Parameters<typeof withKnobValue>[2]) {
      const sentence = suggestionSentence(item, actions.editsFor(item));
      if (!sentence) return;
      actions.editKnobs(item, withKnobValue(sentence.knobs, name, value));
    },
  };
}

/** The ids of the cards before `index`, top first. */
function idsBefore(items: () => SuggestionItem[], index: () => number) {
  return () =>
    items()
      .slice(0, index())
      .map((item) => item.id);
}

function SkeletonCards(props: { count: number; class: string }) {
  return (
    <Skeleton.Root
      label={t('routineSuggestions.loadingLabel')}
      class={props.class}
    >
      <For each={Array.from({ length: props.count })}>
        {() => (
          <div class="flex flex-col gap-2 rounded-xl border border-edge-muted p-4">
            <Skeleton.Box radius="full" class="h-3 w-2/5" />
            <Skeleton.Box radius="full" class="h-2.5 w-4/5" />
            <Skeleton.Box radius="full" class="h-2.5 w-1/3" />
          </div>
        )}
      </For>
    </Skeleton.Root>
  );
}

/**
 * The sidebar dialog's cards, two to a row, with their states around them.
 * In the 860px dialog each is 25rem wide, matching Discover's cards.
 */
export function SuggestionDialogGrid(props: {
  view: SuggestionListView;
  actions: SuggestionActions;
  surface: RoutineSurface;
  emptyLabel: string;
  onRetry(): void;
  onOpenRoutine(routineId: string): void;
}) {
  return (
    <RoutineSuggestionList
      view={props.view}
      emptyLabel={props.emptyLabel}
      onRetry={props.onRetry}
      skeleton={<SkeletonCards count={4} class="grid grid-cols-2 gap-3" />}
    >
      {(items) => (
        <ul
          class="grid grid-cols-2 gap-3"
          aria-label={t('routineSuggestions.listLabel')}
        >
          <For each={items()}>
            {(item, index) => {
              const handlers = cardHandlers(
                item,
                props.actions,
                idsBefore(items, index),
                props.onOpenRoutine
              );
              return (
                <SuggestionCard
                  on="dialog"
                  model={cardModel(item, props.actions, props.surface)}
                  {...handlers}
                  onDismiss={
                    item.template
                      ? undefined
                      : () =>
                          fireAndForget(
                            props.actions.dismiss(item),
                            'routine-suggestions.dismiss'
                          )
                  }
                />
              );
            }}
          </For>
        </ul>
      )}
    </RoutineSuggestionList>
  );
}

/**
 * Discover's cards, as many to a row as fit, each the dialog's card width
 * (25rem), narrower only where the page can't fit one.
 */
export function SuggestionDiscoverGrid(props: {
  view: SuggestionListView;
  actions: SuggestionActions;
  emptyLabel: string;
  onRetry(): void;
  onOpenRoutine(routineId: string): void;
}) {
  return (
    <RoutineSuggestionList
      view={props.view}
      emptyLabel={props.emptyLabel}
      onRetry={props.onRetry}
      skeleton={
        <SkeletonCards
          count={6}
          class="grid min-w-0 grid-cols-[repeat(auto-fill,minmax(0,25rem))] gap-3"
        />
      }
    >
      {(items) => (
        <ul
          class="grid min-w-0 grid-cols-[repeat(auto-fill,minmax(0,25rem))] gap-3"
          aria-label={t('routineSuggestions.listLabel')}
        >
          <For each={items()}>
            {(item, index) => {
              const handlers = cardHandlers(
                item,
                props.actions,
                idsBefore(items, index),
                props.onOpenRoutine
              );
              return (
                <SuggestionCard
                  on="page"
                  model={cardModel(item, props.actions)}
                  {...handlers}
                />
              );
            }}
          </For>
        </ul>
      )}
    </RoutineSuggestionList>
  );
}

/**
 * A compact preview above the routines, with the full library in Discover.
 */
export function SuggestionRow(props: {
  items: SuggestionItem[];
  actions: SuggestionActions;
  onOpenDiscover(): void;
  onOpenRoutine(routineId: string): void;
  /** The person has no routines yet, so these are where to start. */
  empty?: boolean;
}): JSX.Element {
  const headingId = createUniqueId();
  const visible = () => props.items.slice(0, 3);
  return (
    <section aria-labelledby={headingId} class="flex min-w-0 flex-col gap-2.5">
      <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-1">
        <div class="flex min-w-0 items-center gap-2">
          <SparkleIcon
            class="size-4 shrink-0 text-violet-ink"
            aria-hidden="true"
          />
          <h2 id={headingId} class="text-sm font-semibold text-ink">
            {props.empty
              ? t('routinesList.startWithOne')
              : t('routineSuggestions.suggestedForYou')}
          </h2>
        </div>
        <Button variant="ghost" size="sm" onClick={props.onOpenDiscover}>
          {t('routinesList.browseDiscover')}
        </Button>
      </div>
      <ul
        class="grid min-w-0 grid-cols-[repeat(auto-fill,minmax(min(100%,19rem),1fr))] gap-3"
        aria-label={t('routineSuggestions.listLabel')}
      >
        <For each={visible()}>
          {(item, index) => {
            const handlers = cardHandlers(
              item,
              props.actions,
              idsBefore(visible, index),
              props.onOpenRoutine
            );
            return (
              <CompactSuggestionCard
                model={cardModel(item, props.actions)}
                {...handlers}
              />
            );
          }}
        </For>
      </ul>
    </section>
  );
}
