import { Avatar, AvatarGroup } from '@ui/components/Avatar';
import { Show } from 'solid-js';
import { AVATAR_GROUP_SPEC, AVATAR_SPEC } from '../core/specs/avatar';
import { defineElement } from '../primitives/define-element';

/** First letters of the first and last words: "Ada King Lovelace" → "AL". */
function initials(name: string | undefined): string {
  const words = (name ?? '').trim().split(/\s+/).filter(Boolean);
  const first = words.at(0)?.at(0) ?? '';
  const last = words.length > 1 ? (words.at(-1)?.at(0) ?? '') : '';
  return (first + last).toUpperCase();
}

export function defineAvatar() {
  defineElement(AVATAR_SPEC, ({ props }) => (
    <Avatar
      size={props.size}
      shape={props.shape}
      highlightEdge={props.highlightEdge}
      role={props.name ? 'img' : undefined}
      aria-label={props.name}
    >
      <Show when={props.src}>
        {(src) => <Avatar.Image src={src()} alt="" />}
      </Show>
      <Avatar.Fallback>{initials(props.name)}</Avatar.Fallback>
    </Avatar>
  ));
}

export function defineAvatarGroup() {
  defineElement(AVATAR_GROUP_SPEC, ({ props, place }) => (
    <AvatarGroup size={props.size}>
      {place()}
      <Show when={(props.count ?? 0) > 0}>
        <AvatarGroup.Count size={props.size}>+{props.count}</AvatarGroup.Count>
      </Show>
    </AvatarGroup>
  ));
}
