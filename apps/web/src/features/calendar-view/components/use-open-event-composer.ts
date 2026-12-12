import { useCalendarComposerHost } from '@app/features/calendar/context/calendar-composer-host-context';
import type {
  ComposerOpenRequest,
  ComposerRecovery,
} from '@app/features/calendar/core/composer-session';
import { resolveComposerReturnFocus } from '@app/features/calendar/utils/composer-focus';
import { canEditCalendarEvent } from '@app/features/calendar/utils/event-interaction';
import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { toast } from '@core/component/Toast/Toast';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { confirmDialog } from '@ui';
import { getOwner, onCleanup } from 'solid-js';
import { openCalendarView } from '../calendar-navigation';

/** Opens an event composer with confirmation before discarding changes. */
export function useOpenEventComposer() {
  const { popoverSplit } = useSplitLayout();
  const owner = getOwner();
  const host = useCalendarComposerHost();
  let active = true;
  onCleanup(() => {
    active = false;
  });

  const open = (
    request: ComposerOpenRequest = {},
    onOpened?: (opened: boolean) => void
  ) => {
    const onCreateFailed = (recovery: ComposerRecovery) => {
      const reopen = () => openCalendarView({ recovery });
      const notify = () =>
        toast.failure(t('calendar.createEventFailed'), {
          subtext: recovery.error,
          actions: [{ label: t('calendar.reopen'), onClick: reopen }],
        });
      if (active)
        open(
          {
            initialValues: recovery.initialValues,
            initialMetadata: recovery.initialMetadata,
            initialError: recovery.error,
          },
          (opened) => {
            if (!opened) notify();
          }
        );
      else notify();
    };
    const options = { ...request, onCreateFailed };
    if (options.event && !canEditCalendarEvent(options.event)) return;
    if (host && !isTouchDevice()) {
      const openHosted = async () => {
        const key = await host.open(options);
        onOpened?.(key !== undefined);
      };
      fireAndForget(openHosted(), 'calendar-composer-open');
      return;
    }
    const previewOwner = Symbol('composer-preview');
    let eventSaved = false;
    let formDirty = false;
    let closeConfirmationPending = false;

    const handle = popoverSplit(
      {
        type: 'component',
        id: 'calendar-event-compose',
        params: {
          event: options.event,
          calendarBoundary: host?.boundary,
          onPreviewReady: (
            read: Parameters<NonNullable<typeof host>['bindPreview']>[1]
          ) => host?.bindPreview(previewOwner, read, options.event),
          initialValues: options.initialValues,
          initialMetadata: options.initialMetadata,
          initialError: options.initialError,
          onCreateFailed,
          useConferencePreference: options.useConferencePreference,
          suggestedValues: options.suggestedValues,
          dayDraftRange: options.dayDraftRange,
          initialDrawerHeight: options.initialDrawerHeight,
          onCalendarChange: options.onCalendarChange,
          onDirtyChange: (dirty: boolean) => {
            formDirty = dirty;
          },
          onSaveSuccess: () => {
            eventSaved = true;
          },
          onCreated: options.onCreated,
        },
      },
      {
        returnFocus: options.returnFocus
          ? () => resolveComposerReturnFocus(options.returnFocus, undefined)
          : undefined,
        onClose: async (close) => {
          if (closeConfirmationPending) return;

          if (!eventSaved && formDirty) {
            closeConfirmationPending = true;
            try {
              const confirmed = await confirmDialog(
                {
                  title: t('calendar.discardTitle'),

                  confirmLabel: t('calendar.discard'),
                  cancelLabel: t('calendar.keepEditing'),
                  tone: 'danger',
                },
                { owner }
              );
              if (!confirmed) return;
            } finally {
              closeConfirmationPending = false;
            }
          }

          options.onClose?.();
          close();
        },
      }
    );
    onOpened?.(handle !== undefined);
    return handle;
  };
  return open;
}
