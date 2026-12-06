import {
  createMemo,
  createSignal,
  type JSX,
  Match,
  type ParentProps,
  Show,
  Switch,
} from 'solid-js';
import { ComposerClose } from '../../components/composer/actions/ComposerClose';
import { ComposerPin } from '../../components/composer/actions/ComposerPin';
import { ComposerHeaderKind } from '../../components/composer/desktop/ComposerHeaderKind';
import { DesktopComposerFields } from '../../components/composer/desktop/DesktopComposerFields';
import { DesktopComposerFooter } from '../../components/composer/desktop/DesktopComposerFooter';
import { ComposerHeader } from '../../components/composer/parts/ComposerHeader';
import { useCalendarComposer } from '../../context/calendar-composer-context';
import {
  type ComposerTaskTab,
  ComposerTaskTabContext,
} from '../../context/composer-task-tab-context';
import {
  type PlanTaskSlot,
  ComposerTaskTab as TaskTab,
} from './ComposerTaskTab';

type DesktopPlacementProps = ParentProps<{
  onClose: () => void;
  onTogglePin?: () => void;
  onHeaderPointerDown?: JSX.EventHandler<HTMLDivElement, PointerEvent>;
}>;

import type { DesktopComposerProps } from './DesktopComposer';

type CalendarDesktopPlacementProps = ParentProps<
  DesktopComposerProps &
    DesktopPlacementProps & {
      pinned?: boolean;
      footerLeading?: JSX.Element;
      /** Offers a Task tab that plans the slot on a task instead. */
      planTask?: PlanTaskSlot;
      onPlanned?: () => void;
    }
>;

/** Placement changes only the chrome; the mounted field tree retains its owner and inputs. */
export function CalendarDesktopPlacement(props: CalendarDesktopPlacementProps) {
  const model = useCalendarComposer();
  let root: HTMLDivElement | undefined;
  const [planning, setPlanning] = createSignal(false);
  const [query, setQuery] = createSignal('');
  // The popover keeps its size across the tabs; the Task list scrolls in it.
  const [heldHeight, setHeldHeight] = createSignal<number>();
  // A memo, so a keystroke in the title doesn't rebuild the kind choices.
  const available = createMemo(
    () =>
      props.planTask !== undefined && !model.isEdit() && !model.state().allDay
  );
  let keepChoiceFocus = false;
  const taskTab: ComposerTaskTab = {
    available,
    active: planning,
    // The typed title seeds the search, and the search comes back as the
    // title. The draft keeps its title meanwhile, so closing from the Task
    // tab asks before discarding it, as closing from the event fields does.
    setActive: (active, byKeys = false) => {
      if (active === planning()) return;
      keepChoiceFocus = byKeys;
      if (active) {
        setHeldHeight(root?.getBoundingClientRect().height);
        setQuery(model.state().title);
      } else {
        model.controller.setField('title', query());
        setHeldHeight(undefined);
      }
      setPlanning(active);
      // The event fields mount again in place of the tab: the title takes
      // focus back, as it has when the popover opens.
      if (!active && !byKeys)
        root
          ?.querySelector<HTMLTextAreaElement>('textarea')
          ?.focus({ preventScroll: true });
    },
    choicesKeepFocus: () => keepChoiceFocus,
  };
  return (
    <ComposerTaskTabContext.Provider value={taskTab}>
      <div
        ref={root}
        class="flex min-h-0 flex-1 flex-col gap-4"
        // The basis, not the height: the popover sizes to its content, and a
        // flex item there takes its basis and ignores its height.
        style={heldHeight() ? { 'flex-basis': `${heldHeight()}px` } : undefined}
        data-composer-placement={props.pinned ? 'pinned' : 'anchored'}
      >
        <ComposerHeader f3 onPointerDown={props.onHeaderPointerDown}>
          <Show when={model.isEdit()}>
            <ComposerHeaderKind />
          </Show>
          <div class="flex-1" />
          <Show when={props.onTogglePin}>
            {(toggle) => (
              <ComposerPin
                pinned={props.pinned ?? false}
                onToggle={toggle()}
                disabled={model.formIsDisabled()}
              />
            )}
          </Show>
          <ComposerClose f3 onClose={props.onClose} />
        </ComposerHeader>
        <Switch
          fallback={
            <>
              <DesktopComposerFields
                pinned={props.pinned}
                saveError={props.saveError}
                resolveAppLink={props.resolveAppLink}
              >
                {props.children}
              </DesktopComposerFields>
              <DesktopComposerFooter
                f3
                onCancel={props.onClose}
                leading={props.footerLeading}
              />
            </>
          }
        >
          <Match when={planning() && taskTab.available() && props.planTask}>
            {(plan) => (
              <TaskTab
                query={query()}
                onQueryChange={setQuery}
                plan={plan()}
                onCancel={props.onClose}
                onPlanned={props.onPlanned ?? props.onClose}
              />
            )}
          </Match>
        </Switch>
      </div>
    </ComposerTaskTabContext.Provider>
  );
}
