import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { writeClipboardData } from '@core/util/dataTransfer';
import { fireAndForget } from '@core/util/fireAndForget';
import CheckIcon from '@icon/system/regular/check.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import SpinnerIcon from '@icon/system/regular/spinner-gap.svg';
import XIcon from '@icon/system/regular/x.svg';
import {
  ActionDialogShell,
  Button,
  cn,
  Dialog,
  type ManagedDialogProps,
  ToggleSwitch,
  Tooltip,
} from '@ui';
import { createSignal, For, onCleanup, Show } from 'solid-js';
import {
  AVAILABILITY_RANGE_OPTIONS,
  type AvailabilityRangeKey,
  formatAvailabilityText,
} from './availability';
import {
  getPersistedCalendarTimeFormat,
  useAvailabilitySettings,
} from './settings';
import { AvailabilityTimeSettings } from './time-settings';
import { useAvailabilityRanges } from './use-availability-ranges';

/** Managed availability settings and click-to-copy ranges. */
export function CopyAvailabilityDialog(props: ManagedDialogProps) {
  const [copying, setCopying] = createSignal<AvailabilityRangeKey>();
  const [copiedRange, setCopiedRange] = createSignal<AvailabilityRangeKey>();
  const { settings, setStartTime, setEndTime, setExcludeWeekends } =
    useAvailabilitySettings();
  const availability = useAvailabilityRanges(settings);
  let disposed = false;
  let resetCopied: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => {
    disposed = true;
    clearTimeout(resetCopied);
  });

  const copyRange = async (rangeKey: AvailabilityRangeKey) => {
    if (disposed || copying()) return;
    if (!availability.days()?.[rangeKey]?.length) return;
    clearTimeout(resetCopied);
    setCopiedRange(undefined);
    setCopying(rangeKey);
    try {
      let latest;
      try {
        latest = await availability.refreshRange(rangeKey);
      } catch {
        if (!disposed) toast.failure(t('calendar.copyAvailabilityLoadToast'));
        return;
      }
      if (disposed) return;
      if (!latest) {
        toast.alert(t('calendar.copyAvailabilitySyncing'));
        return;
      }
      if (!latest.days.length) {
        toast.alert(t('calendar.copyAvailabilityNoFreeTimeToast'));
        return;
      }

      try {
        const text = formatAvailabilityText(
          latest.days,
          getPersistedCalendarTimeFormat(),
          latest.now
        );
        const copied = await writeClipboardData({ 'text/plain': text });
        if (disposed) return;
        if (copied) {
          setCopiedRange(rangeKey);
          resetCopied = setTimeout(() => setCopiedRange(undefined), 2500);
        } else {
          toast.failure(t('calendar.copyAvailabilityCopyFailed'));
        }
      } catch {
        if (!disposed) toast.failure(t('calendar.copyAvailabilityCopyFailed'));
      }
    } finally {
      if (!disposed) setCopying(undefined);
    }
  };

  return (
    <Dialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      position="center"
      class="w-150"
    >
      <ActionDialogShell>
        <ActionDialogShell.Body>
          <ActionDialogShell.Header class="flex items-start justify-between gap-3">
            <ActionDialogShell.Title>
              {t('calendar.copyAvailability')}
            </ActionDialogShell.Title>
            <Button
              aria-label={t('calendar.copyAvailabilityClose')}
              tooltip={t('calendar.copyAvailabilityClose')}
              variant="ghost"
              size="icon-sm"
              onClick={() => props.onOpenChange(false)}
            >
              <XIcon class="size-4" />
            </Button>
          </ActionDialogShell.Header>
          <section class="space-y-3">
            <h3 class="text-sm font-medium text-ink">
              {t('calendar.copyAvailabilitySettings')}
            </h3>
            <AvailabilityTimeSettings
              startTime={settings().startTime}
              endTime={settings().endTime}
              format={getPersistedCalendarTimeFormat()}
              onStartChange={setStartTime}
              onEndChange={setEndTime}
            />
            <ToggleSwitch
              size="md"
              label={t('calendar.copyAvailabilityExcludeWeekends')}
              checked={settings().excludeWeekends}
              onChange={setExcludeWeekends}
            />
          </section>
        </ActionDialogShell.Body>
        <ActionDialogShell.Footer class="justify-start gap-2 py-5">
          <Show when={availability.isError()}>
            <div
              role="alert"
              class="flex w-full items-center justify-between gap-2 text-sm text-ink-muted"
            >
              {t('calendar.copyAvailabilityLoadFailed')}
              <Button
                variant="secondary"
                size="sm"
                onClick={availability.retry}
              >
                {t('calendar.retry')}
              </Button>
            </div>
          </Show>
          <For each={AVAILABILITY_RANGE_OPTIONS}>
            {(option) => {
              const copied = () => copiedRange() === option.key;
              const unavailable = () =>
                availability.days()?.[option.key]?.length === 0;
              const disabled = () =>
                copying() !== undefined ||
                !availability.days()?.[option.key]?.length;
              const reason = () => {
                if (availability.isError())
                  return t('calendar.copyAvailabilityCheckFailed');
                if (!availability.days())
                  return t('calendar.copyAvailabilityChecking');
                if (unavailable())
                  return t('calendar.copyAvailabilityNoFreeTime');
                return '';
              };
              const isCopying = () => copying() === option.key;
              const buttonName = (range: string) => {
                if (isCopying())
                  return t('calendar.copyAvailabilityCopyingRange', { range });
                if (copied())
                  return t('calendar.copyAvailabilityRangeCopied', { range });
                const why = reason();
                return why
                  ? t('calendar.copyAvailabilityForRangeBlocked', {
                      range,
                      reason: why,
                    })
                  : t('calendar.copyAvailabilityForRange', { range });
              };
              return (
                <Tooltip
                  as="span"
                  class="min-w-32 flex-1 flex-col rounded-lg focus-visible:ring-2 focus-visible:ring-edge-focus"
                  label={reason()}
                  disabled={!reason()}
                  tabIndex={unavailable() ? 0 : undefined}
                >
                  <Button
                    variant="secondary"
                    size="md"
                    class={cn(
                      'w-full px-2 disabled:cursor-not-allowed disabled:opacity-50',
                      isCopying() &&
                        'data-disabled:opacity-100 disabled:opacity-100'
                    )}
                    aria-label={buttonName(option.label)}
                    aria-busy={isCopying()}
                    disabled={disabled()}
                    onClick={() =>
                      fireAndForget(
                        copyRange(option.key),
                        'calendar-availability'
                      )
                    }
                  >
                    <span aria-hidden="true" class="grid place-items-center">
                      <span
                        class={cn(
                          'col-start-1 row-start-1 flex items-center justify-center gap-1.5 transition-opacity duration-200 motion-reduce:transition-none',
                          isCopying() || copied() ? 'opacity-0' : 'opacity-100'
                        )}
                      >
                        {option.label}
                        <Show
                          when={unavailable()}
                          fallback={<CopyIcon class="size-4" />}
                        >
                          <XIcon class="size-4" />
                        </Show>
                      </span>
                      <span
                        class={cn(
                          'col-start-1 row-start-1 flex items-center justify-center gap-1.5 transition-opacity duration-200 motion-reduce:transition-none',
                          isCopying() ? 'opacity-100' : 'opacity-0'
                        )}
                      >
                        <SpinnerIcon
                          class={cn(
                            'size-4 motion-reduce:animate-none',
                            isCopying() && 'animate-spin'
                          )}
                        />
                        {t('calendar.copyAvailabilityCopying')}
                      </span>
                      <span
                        class={cn(
                          'col-start-1 row-start-1 flex items-center justify-center gap-1.5 transition-opacity duration-200 motion-reduce:transition-none',
                          copied() && !isCopying() ? 'opacity-100' : 'opacity-0'
                        )}
                      >
                        {t('calendar.copyAvailabilityCopied')}
                        <CheckIcon class="size-4 text-success" />
                      </span>
                    </span>
                  </Button>
                </Tooltip>
              );
            }}
          </For>
          <span role="status" class="sr-only">
            {copying()
              ? t('calendar.copyAvailabilityCopyingStatus')
              : copiedRange()
                ? t('calendar.copyAvailabilityCopiedStatus')
                : ''}
          </span>
        </ActionDialogShell.Footer>
      </ActionDialogShell>
    </Dialog>
  );
}
