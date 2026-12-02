import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import GaugeIcon from '@icon/system/regular/gauge.svg';
import { Popover } from '@kobalte/core/popover';
import type { RunUsage } from '@service-scheduled-action/generated/schemas';
import { Button } from '@ui';
import { createSignal, type JSX, Show } from 'solid-js';
import { menuMount } from '../components/routine-search-menu';
import { RunUsageDetails } from '../components/run-usage-details';
import { atLeast, usageLong } from '../components/usage-text';
import type { UsageRead } from '../context/usage';
import type { StepDraft } from '../core/routine-steps';
import { runBilledTotal, type UsageUnit } from '../core/usage';

type RunUsageChipProps = {
  usage: UsageRead<RunUsage>;
  unit: UsageUnit | undefined;
  steps?: StepDraft[];
  toolCalls: (index: number) => number | undefined;
  routineName: string;
  created: boolean;
  /** Open the details in a bottom sheet, as touch screens do, not a popover. */
  sheet?: boolean;
};

/**
 * What a run spent on AI, in its header: a chip that opens the run's usage
 * by step and model. Nothing shows until the usage and the plan are read.
 */
export function RunUsageChip(props: RunUsageChipProps) {
  const ready = () => {
    const unit = props.unit;
    if (!unit || props.usage.status !== 'ready') return undefined;
    return { usage: props.usage.value, unit };
  };
  return (
    <Show when={ready()}>
      {(read) => {
        const label = () =>
          atLeast(
            usageLong(runBilledTotal(read().usage), read().unit),
            read().usage.partial
          );
        const details = () => (
          <RunUsageDetails
            usage={read().usage}
            unit={read().unit}
            steps={props.steps}
            toolCalls={props.toolCalls}
            routineName={props.routineName}
            created={props.created}
          />
        );
        return (
          <Show
            when={props.sheet}
            fallback={
              <RunUsagePopover label={label()}>{details()}</RunUsagePopover>
            }
          >
            <RunUsageSheet label={label()}>{details()}</RunUsageSheet>
          </Show>
        );
      }}
    </Show>
  );
}

function RunUsagePopover(props: { label: string; children: JSX.Element }) {
  let trigger: HTMLButtonElement | undefined;
  return (
    <Popover placement="bottom-end" gutter={6}>
      <Popover.Trigger
        as={Button}
        ref={trigger}
        variant="secondary"
        size="xs"
        aria-label={t('routineUsage.runUsageLabel', { usage: props.label })}
      >
        <GaugeIcon class="size-3.5" />
        {props.label}
      </Popover.Trigger>
      <Popover.Portal mount={menuMount(trigger)}>
        <Popover.Content class="menu-surface z-modal max-h-[min(32rem,var(--kb-popper-content-available-height))] w-[22rem] max-w-[calc(100vw-1rem)] overflow-y-auto overscroll-contain">
          <Popover.Title class="sr-only">
            {t('routineUsage.runUsageLabel', { usage: props.label })}
          </Popover.Title>
          {props.children}
        </Popover.Content>
      </Popover.Portal>
    </Popover>
  );
}

function RunUsageSheet(props: { label: string; children: JSX.Element }) {
  const [open, setOpen] = createSignal(false);
  return (
    <>
      <Button
        variant="secondary"
        size="xs"
        aria-label={t('routineUsage.runUsageLabel', { usage: props.label })}
        aria-haspopup="dialog"
        onClick={() => setOpen(true)}
      >
        <GaugeIcon class="size-3.5" />
        {props.label}
      </Button>
      <MobileDrawer side="bottom" open={open()} onOpenChange={setOpen}>
        <MobileDrawer.Portal>
          <MobileDrawer.Overlay />
          <MobileDrawer.Content
            aria-label={t('routineUsage.runUsageLabel', { usage: props.label })}
          >
            <MobileDrawer.Handle class="pb-1" />
            <MobileDrawer.ScrollBody class="touch-pan-y overscroll-contain pb-[var(--safe-bottom,0px)]">
              {props.children}
            </MobileDrawer.ScrollBody>
          </MobileDrawer.Content>
        </MobileDrawer.Portal>
      </MobileDrawer>
    </>
  );
}
