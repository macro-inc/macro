import { elementSpec } from '../element-spec';

export const AVATAR_SPEC = elementSpec({
  tag: 'macro-avatar',
  component: 'Avatar',
  summary:
    "A person's or thing's picture, with initials from `name` when there is no picture or it fails to load.",
  properties: {
    src: { kind: 'string', description: 'The image URL.' },
    name: {
      kind: 'string',
      description:
        'Who it shows: the accessible name, and the initials fallback (first letters of the first and last words).',
    },
    size: {
      kind: 'string',
      values: ['sm', 'md', 'lg', 'fill'],
      description:
        '`sm` 16px (default), `md` 24px, `lg` 40px; `fill` takes the size of a parent you size.',
    },
    shape: {
      kind: 'string',
      values: ['rounded', 'square'],
      description:
        '`rounded` (default) is a circle; `square` has rounded corners.',
    },
    highlightEdge: {
      kind: 'boolean',
      description: 'Draws a hairline edge around it.',
    },
  },
  example: '<macro-avatar size="lg" name="Ada Lovelace"></macro-avatar>',
});

export const AVATAR_GROUP_SPEC = elementSpec({
  tag: 'macro-avatar-group',
  component: 'AvatarGroup',
  summary:
    'Overlapping avatars, each ringed in the page background, with an optional `+N` count at the end.',
  properties: {
    size: {
      kind: 'string',
      values: ['sm', 'md', 'lg'],
      description:
        'Overlap and ring size. Default `sm`; give every `<macro-avatar>` inside the same size.',
    },
    count: {
      kind: 'number',
      description:
        'People not shown, as `+N` after the avatars. Hidden when unset or 0.',
    },
  },
  slots: { '': '`<macro-avatar>` elements.' },
  example:
    '<macro-avatar-group size="md" count="3">\n  <macro-avatar size="md" name="Ada Lovelace"></macro-avatar>\n  <macro-avatar size="md" name="Alan Turing"></macro-avatar>\n</macro-avatar-group>',
});
