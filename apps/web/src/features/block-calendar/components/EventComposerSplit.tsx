import {
  CalendarComposerEditor,
  type StandaloneComposerProps,
} from '@app/features/calendar/CalendarComposerEditor';
import { t } from '@app/lib/i18n';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createEffect, onMount } from 'solid-js';

/** Keep the registered split route as an adapter to the shared composer views. */
export function EventComposerSplit(
  props: Omit<StandaloneComposerProps, 'onClose' | 'onSaved'> & {
    onSaveSuccess?: () => void;
  }
) {
  const panel = useSplitPanelOrThrow();
  createEffect(() =>
    panel.handle.setDisplayName(
      props.event ? t('calendar.editEvent') : t('calendar.newEvent')
    )
  );
  onMount(() => {
    // A popover split opens before this lazily loaded composer mounts and,
    // finding no field yet, focuses itself: hand the keyboard to the field
    // the composer starts in.
    const container = panel.panelRef();
    if (isTouchDevice() || !container || document.activeElement !== container)
      return;
    container
      .querySelector<HTMLElement>('[autofocus]:not(:disabled)')
      ?.focus({ preventScroll: true });
  });
  return (
    <CalendarComposerEditor
      {...props}
      onSaved={props.onSaveSuccess}
      onClose={() => panel.handle.close()}
    />
  );
}
