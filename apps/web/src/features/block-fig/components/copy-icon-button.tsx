import { fireAndForget } from '@core/util/fireAndForget';
import { CopyFeedback } from '@ui';
import { createCopyState } from '@ui/utils/create-copy-state';
import type { JSX } from 'solid-js';

/**
 * A Fig panel's copy button, styled by its host: its icon turns into a check
 * once `onCopy` resolves to anything but false, so the copy needs no toast.
 */
export function CopyIconButton(props: {
  icon: JSX.Element;
  onCopy: () => unknown;
  class: string;
  label?: string;
  title?: string;
  testId?: string;
  children?: JSX.Element;
}) {
  const { copy, copied } = createCopyState();
  return (
    <button
      type="button"
      aria-label={props.label}
      title={props.title}
      class={props.class}
      data-testid={props.testId}
      onClick={() => fireAndForget(copy(props.onCopy), 'fig-copy')}
    >
      <CopyFeedback copied={copied()}>{props.icon}</CopyFeedback>
      {props.children}
    </button>
  );
}
