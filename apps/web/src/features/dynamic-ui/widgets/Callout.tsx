import { t } from '@app/lib/i18n';
import CheckCircleIcon from '@icon/system/regular/check-circle.svg';
import InfoIcon from '@icon/system/regular/info.svg';
import LightbulbIcon from '@icon/system/regular/lightbulb.svg';
import WarningIcon from '@icon/system/regular/warning.svg';
import WarningCircleIcon from '@icon/system/regular/warning-circle.svg';
import { cn } from '@ui';
import { Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';
import type { CalloutTone, WidgetOf } from '../view';
import { InlineText } from './InlineText';
import { Md } from './Md';

export type CalloutProps = Omit<WidgetOf<'callout'>, 'type'>;

const TONES: Record<
  CalloutTone,
  { icon: typeof InfoIcon; frame: string; ink: string }
> = {
  info: {
    icon: InfoIcon,
    frame: 'border-blue/25 bg-blue-bg',
    ink: 'text-blue-ink',
  },
  success: {
    icon: CheckCircleIcon,
    frame: 'border-success/25 bg-success-bg',
    ink: 'text-success-ink',
  },
  warning: {
    icon: WarningIcon,
    frame: 'border-warning/30 bg-warning-bg',
    ink: 'text-warning-ink',
  },
  danger: {
    icon: WarningCircleIcon,
    frame: 'border-failure/25 bg-failure-bg',
    ink: 'text-failure-ink',
  },
  tip: {
    icon: LightbulbIcon,
    frame: 'border-violet/25 bg-violet-bg',
    ink: 'text-violet-ink',
  },
};

function toneName(tone: CalloutTone): string {
  return match(tone)
    .with('info', () => t('generativeUi.calloutInfo'))
    .with('success', () => t('generativeUi.calloutSuccess'))
    .with('warning', () => t('generativeUi.calloutWarning'))
    .with('danger', () => t('generativeUi.calloutDanger'))
    .with('tip', () => t('generativeUi.calloutTip'))
    .exhaustive();
}

/**
 * A short note set apart from the reply by its tone: a heads-up, a risk, a
 * tip. The icon and the tone's name say what kind it is, never the colour
 * alone.
 */
export function Callout(props: CalloutProps) {
  const tone = () => TONES[props.tone] ?? TONES.info;
  return (
    <aside
      data-generative-widget="callout"
      // Centred in the transcript at the cards' width, as a view card is.
      data-view-card
      data-tone={props.tone}
      aria-label={props.title || toneName(props.tone)}
      class={cn(
        'flex w-full max-w-2xl min-w-0 gap-3 rounded-xl border px-4 py-3',
        'transition-[opacity,translate] duration-300 ease-out starting:translate-y-1 starting:opacity-0 motion-reduce:transition-none',
        tone().frame
      )}
    >
      <Dynamic
        component={tone().icon}
        class={cn('mt-0.5 size-4 shrink-0', tone().ink)}
        aria-hidden="true"
      />
      <div class="flex min-w-0 flex-1 flex-col gap-0.5 text-sm leading-5 text-ink">
        <Show when={props.title}>
          <p class="font-semibold text-ink wrap-break-word">
            <InlineText text={props.title} />
          </p>
        </Show>
        <div class="min-w-0 [&_p]:my-0 [&_ul]:my-1 [&_ol]:my-1">
          <Md markdown={props.markdown} />
        </div>
      </div>
    </aside>
  );
}
