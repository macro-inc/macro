import { Button } from '@ui';
import type { JSX } from 'solid-js';

/**
 * A small action beside a record's name, styled like its Add to pipeline
 * menu. Phones show the icon alone and keep the row for the name.
 */
export function RecordHeadingButton(props: {
  label: string;
  tooltip: string;
  icon: JSX.Element;
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <Button
      variant="secondary"
      size="xs"
      finish="flat"
      class="shrink-0 gap-1 focus-visible:ring-2 focus-visible:ring-accent/20 touch:min-h-6 touch:min-w-11 touch:my-2.5 touch:before:absolute touch:before:-inset-x-px touch:before:top-1/2 touch:before:h-11 touch:before:-translate-y-1/2 touch:before:content-['']"
      tooltip={props.tooltip}
      disabled={props.disabled}
      onClick={() => props.onClick()}
    >
      {props.icon}
      <span class="mobile:sr-only">{props.label}</span>
    </Button>
  );
}
