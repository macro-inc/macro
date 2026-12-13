import { t } from '@app/lib/i18n';
import PlusIcon from '@icon/system/regular/plus.svg';
import {
  type BadgeSize,
  type BadgeVariant,
  badgeTriggerClasses,
  cn,
} from '@ui';
import { createSignal, Show } from 'solid-js';
import { AddPropertyPopover } from './add-property/AddPropertyPopover';

/**
 * The Add property chip. It opens the add property popover under itself,
 * unless `onClick` takes the click.
 */
export function AddPropertyButton(props: {
  class?: string;
  variant?: BadgeVariant;
  size?: BadgeSize;
  onClick?: () => void;
}) {
  const [open, setOpen] = createSignal(false);
  const [anchor, setAnchor] = createSignal<HTMLButtonElement>();
  return (
    <>
      <button
        ref={setAnchor}
        type="button"
        aria-haspopup={props.onClick ? undefined : 'dialog'}
        aria-expanded={props.onClick ? undefined : open()}
        onClick={() => {
          if (props.onClick) props.onClick();
          else setOpen((current) => !current);
        }}
        class={badgeTriggerClasses({
          variant: props.variant ?? 'outline',
          size: props.size ?? 'sm',
          class: cn('gap-1', props.class),
        })}
      >
        <PlusIcon class="size-3 shrink-0" />
        <span>{t('taskProperties.addProperty')}</span>
      </button>
      <Show when={!props.onClick}>
        <AddPropertyPopover
          open={open()}
          anchor={anchor}
          onClose={() => setOpen(false)}
        />
      </Show>
    </>
  );
}
