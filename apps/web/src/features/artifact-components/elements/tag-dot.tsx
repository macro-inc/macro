import { TagDot } from '@ui/components/TagDot';
import { Show } from 'solid-js';
import { TAG_DOT_SPEC } from '../core/specs/tag-dot';
import { defineElement } from '../primitives/define-element';

/** The `fills` property's colors, or nothing when it is not a list of them. */
function colors(value: unknown): string[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const strings = value.filter(
    (entry): entry is string => typeof entry === 'string'
  );
  return strings.length > 0 ? strings : undefined;
}

export function defineTagDot() {
  defineElement(TAG_DOT_SPEC, ({ props }) => (
    <Show
      when={colors(props.fills)}
      fallback={<TagDot size={props.size} fill={props.fill} />}
    >
      {(fills) => <TagDot size={props.size} fills={fills()} />}
    </Show>
  ));
}
