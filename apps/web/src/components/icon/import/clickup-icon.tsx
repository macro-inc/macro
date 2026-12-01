import type { ComponentProps } from 'solid-js';
import clickUpLogo from './clickup.svg?url';

// An image keeps the logo's gradient IDs scoped to the asset.
export function ClickUpIcon(
  props: Pick<
    ComponentProps<'img'>,
    'class' | 'classList' | 'width' | 'height' | 'aria-hidden'
  >
) {
  return <img src={clickUpLogo} alt="" {...props} />;
}
