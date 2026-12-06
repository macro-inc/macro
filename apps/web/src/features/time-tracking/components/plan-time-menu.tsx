import { t } from '@app/lib/i18n';
import {
  Button,
  CommandMenuEmptyState,
  CommandMenuList,
  CommandMenuSearchInput,
  CommandMenuShell,
  createCommandListController,
  Dialog,
  type ManagedDialogProps,
} from '@ui';
import { createUniqueId, type JSX, Show } from 'solid-js';
import type { PlanOption } from '../core/plan-phrase';
import { planSpanDetail } from './plan-text';

type PlanTimeMenuProps = ManagedDialogProps & {
  taskName: string;
  query: string;
  onQueryChange: (value: string) => void;
  options: readonly PlanOption[];
  /** Why the typed text plans nothing, shown when it plans nothing. */
  reason?: string;
  pending: boolean;
  error?: string;
  onPlan: (option: PlanOption) => void;
};

/**
 * One typed line that plans time on a task, as Remind me snoozes an email: the
 * spans the line reads as, and Enter plans the selected one.
 */
export function PlanTimeMenu(props: PlanTimeMenuProps): JSX.Element {
  const id = createUniqueId();
  const select = (option: PlanOption) => {
    if (!props.pending) props.onPlan(option);
  };
  const list = createCommandListController({
    items: () => props.options,
    onSelect: select,
  });
  return (
    <Dialog open={props.open} onOpenChange={props.onOpenChange} visibleScrim>
      <CommandMenuShell>
        <CommandMenuShell.Header>
          <CommandMenuSearchInput
            aria-label={t('timeTracking.planInputLabel')}
            role="combobox"
            aria-expanded="true"
            aria-controls={`${id}-options`}
            aria-activedescendant={
              props.options.length ? `${id}-${list.selectedIndex()}` : undefined
            }
            placeholder={t('timeTracking.planPlaceholder')}
            value={props.query}
            // Read-only, not disabled, so a refused plan leaves the keyboard
            // here to change the time.
            readOnly={props.pending}
            onInput={(event) => {
              props.onQueryChange(event.currentTarget.value);
              list.setSelectedIndex(0);
            }}
            onKeyDown={(event) => {
              if (event.isComposing) return;
              if (event.key === 'ArrowDown') {
                event.preventDefault();
                list.selectNext();
              }
              if (event.key === 'ArrowUp') {
                event.preventDefault();
                list.selectPrevious();
              }
              if (event.key === 'Enter') {
                event.preventDefault();
                list.selectSelected();
              }
            }}
          />
        </CommandMenuShell.Header>
        <Dialog.Title class="sr-only">
          {t('timeTracking.planTitle')}
        </Dialog.Title>
        <Dialog.Description class="sr-only">
          {props.taskName}
        </Dialog.Description>
        <Show when={props.query.trim() || props.error}>
          <CommandMenuShell.Body class="flex flex-col">
            <CommandMenuList
              id={`${id}-options`}
              items={props.options}
              selectedIndex={list.selectedIndex()}
              scrollSelectedIntoView={list.shouldScrollSelectedIntoView()}
              itemId={(_, index) => `${id}-${index}`}
              itemDisabled={() => props.pending}
              onItemMouseMove={list.setSelectedIndexFromPointer}
              onSelect={select}
              class="min-h-0 max-h-80 mobile:[&_[role=option]]:h-auto mobile:[&_[role=option]]:min-h-12"
            >
              {(option) => (
                <div class="flex min-w-0 flex-1 items-center gap-2 mobile:flex-col mobile:items-start mobile:gap-0.5">
                  <span class="min-w-0 flex-1 truncate font-medium">
                    {props.taskName}
                  </span>
                  <span class="shrink-0 text-xs font-normal text-ink-muted tabular-nums">
                    {planSpanDetail(
                      option.start,
                      option.end,
                      option.minutes,
                      option.notes
                    )}
                  </span>
                </div>
              )}
            </CommandMenuList>
            <Show when={!props.options.length && props.reason}>
              {(reason) => (
                <CommandMenuEmptyState>{reason()}</CommandMenuEmptyState>
              )}
            </Show>
            <Show when={props.error}>
              <p role="alert" class="px-4 pb-3 text-sm text-failure-ink">
                {props.error}
              </p>
            </Show>
          </CommandMenuShell.Body>
        </Show>
        {/* As Remind me's: p-2 keeps the pill concentric with the corner, and
            touch, with no keyboard hint, wraps the row. */}
        <CommandMenuShell.Footer class="grid grid-cols-[1fr_auto_1fr] gap-2 p-2 touch:flex touch:flex-wrap touch:items-center touch:justify-between">
          <div class="flex items-center gap-1 justify-self-start">
            <Button
              variant="ghost"
              disabled={props.pending}
              onClick={() => props.onOpenChange(false)}
            >
              {t('timeTracking.cancel')}
            </Button>
          </div>
          <span role="status" class="min-w-0 truncate text-center">
            <Show
              when={props.pending}
              fallback={<span>{t('timeTracking.planKeys')}</span>}
            >
              {t('timeTracking.planning')}
            </Show>
          </span>
        </CommandMenuShell.Footer>
      </CommandMenuShell>
    </Dialog>
  );
}
