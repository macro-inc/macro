import { Avatar } from '@ui';
import type { ComponentProps } from 'solid-js';
import { ENTITY_NAMES } from './entities';

/** A person's avatar at the app's size, from their initials alone. */
export function UserIcon(props: {
  id?: string;
  size?: ComponentProps<typeof Avatar>['size'];
}) {
  return (
    <Avatar size={props.size}>
      <Avatar.Fallback class="font-semibold">
        {(ENTITY_NAMES[props.id ?? ''] ?? 'Avery Quinn')
          .split(' ')
          .map((word) => word[0])
          .join('')}
      </Avatar.Fallback>
    </Avatar>
  );
}
