import { t } from '@app/lib/i18n';
import { useMacroMentionLinkResolver } from '@components/app/split-layout/split-router/mention-links';
import { useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Spinner } from '@ui';
import type { Accessor } from 'solid-js';
import { type JSX, Show } from 'solid-js';
import type { EventEditorInitialValues } from './components/composer/event-form-model';
import { ComposerRoot } from './components/composer/parts/ComposerRoot';
import type { CreatedCalendarEvent } from './core/composer';
import type { ComposerInitialMetadata } from './core/composer-metadata';
import type { CalendarComposerPreview } from './core/composer-preview';
import type { ComposerRecovery } from './core/composer-session';
import type { CalendarEvent } from './types';
import { focusEventAfterEditorCloses } from './utils/composer-focus';
import { CalendarDesktopPlacement } from './views/composer/CalendarDesktopPlacement';
import type { PlanTaskSlot } from './views/composer/ComposerTaskTab';
import { createStandaloneComposerSetup } from './views/composer/create-standalone-composer-setup';
import { PhoneSheetComposer } from './views/composer/mobile/PhoneSheetComposer';
import {
  StandaloneComposerActions,
  StandaloneComposerForward,
} from './views/composer/StandaloneComposerActions';

export interface StandaloneComposerProps {
  event?: CalendarEvent;
  /** The calendar the editor was opened from. */
  calendarBoundary?: Accessor<HTMLElement | undefined>;
  initialValues?: EventEditorInitialValues;
  initialMetadata?: ComposerInitialMetadata;
  initialError?: string;
  onCreateFailed?: (recovery: ComposerRecovery) => void;
  useConferencePreference?: boolean;
  suggestedValues?: Promise<Partial<EventEditorInitialValues>>;
  initialDrawerHeight?: number;
  pinned?: boolean;
  onTogglePin?: () => void;
  onHeaderPointerDown?: JSX.EventHandler<HTMLDivElement, PointerEvent>;
  onCalendarChange?: (calendarId: string, color: string) => void;
  onDirtyChange?: (dirty: boolean) => void;
  onPreviewReady?: (
    preview: Accessor<CalendarComposerPreview | undefined> | undefined
  ) => void;
  onCreated?: (created: CreatedCalendarEvent) => void;
  onSaved?: () => void;
  onClose: () => void;
  /** A new event's popover also offers a Task tab that plans the slot. */
  planTask?: PlanTaskSlot;
}

/** One data owner beneath the readiness gate; layouts only compose its model. */
export function CalendarComposerEditor(props: StandaloneComposerProps) {
  const resolveAppLink = useMacroMentionLinkResolver();
  const [attachHotkeys] = useHotkeyDOMScope('event-composer');
  const setup = createStandaloneComposerSetup(props);
  let root: HTMLDivElement | undefined;
  // The replaced event is gone, so the focus it would get back goes to its
  // replacement once the calendar draws it.
  const replaced = (replacementEventId?: string) => {
    const calendar = props.calendarBoundary?.();
    if (replacementEventId && root && calendar)
      focusEventAfterEditorCloses(root, {
        calendar,
        eventId: replacementEventId,
        occurrenceKey: props.event?.occurrenceKey,
        openedFromId: props.event?.id,
      });
    setup.saved();
  };
  const footerLeading = () => (
    <Show when={props.event}>
      {(event) => (
        <StandaloneComposerForward
          event={event()}
          guestInvitesEnabled={setup.guestInvitesEnabled}
          forwardEnabled={setup.forwardEnabled}
          disabled={setup.model.formIsDisabled()}
        />
      )}
    </Show>
  );
  const extras = () => (
    <>
      <Show when={setup.suggestionsPending()}>
        <Spinner
          size="sm"
          label={t('calendar.readingEventSuggestion')}
          class="text-ink-extra-muted"
        />
      </Show>
      <Show when={props.event}>
        {(event) => (
          <StandaloneComposerActions
            event={event()}
            disabled={!setup.model.canSave() || setup.model.options.pending}
            recurring={setup.model.options.showRecurringEditNotice}
            replacementRequest={setup.replacementRequest}
            onDone={replaced}
          />
        )}
      </Show>
    </>
  );
  return (
    <div
      ref={(element) => {
        root = element;
        attachHotkeys(element);
      }}
      class="flex h-full min-h-0 flex-col text-ink"
    >
      <ComposerRoot model={setup.model} class="min-h-0 flex-1">
        <Show
          when={isTouchDevice()}
          fallback={
            <CalendarDesktopPlacement
              pinned={props.pinned}
              onTogglePin={props.onTogglePin}
              onHeaderPointerDown={props.onHeaderPointerDown}
              onClose={props.onClose}
              saveError={setup.saveError()}
              resolveAppLink={resolveAppLink}
              footerLeading={footerLeading()}
              planTask={props.event ? undefined : props.planTask}
              onPlanned={() => {
                props.onSaved?.();
                props.onClose();
              }}
            >
              {extras()}
            </CalendarDesktopPlacement>
          }
        >
          <PhoneSheetComposer
            initialHeight={props.initialDrawerHeight}
            saveError={setup.saveError()}
            resolveAppLink={resolveAppLink}
            footerLeading={footerLeading()}
          >
            {extras()}
          </PhoneSheetComposer>
        </Show>
      </ComposerRoot>
    </div>
  );
}
