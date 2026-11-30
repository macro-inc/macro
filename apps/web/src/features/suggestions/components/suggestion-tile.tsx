import ArrowBendUpLeftIcon from '@icon/system/regular/arrow-bend-up-left.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import FileTextIcon from '@icon/system/regular/file-text.svg';
import PaperPlaneIcon from '@icon/system/regular/paper-plane-tilt.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { cn, Item } from '@ui';
import { type Component, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';
import { AppearanceGlyph } from '../../entity-appearance/components/appearance-glyph';
import { appearanceColor } from '../../entity-appearance/core/appearance';
import type { Suggestion } from '../core/suggestion';

type Look = {
  icon: Component<{ class?: string }>;
  /** The glyph's colour. */
  tint: string;
  /** The same colour at 15%, for a tile behind the glyph. */
  fill: string;
};

/**
 * Each kind's glyph in its own colour, from the tints the routine cards give
 * the parts of the app, so the kinds can be told apart at a glance.
 */
export function suggestionLook(suggestion: Suggestion): Look {
  return match(suggestion)
    .returnType<Look>()
    .with({ kind: 'prompt', runMode: 'composer' }, () => ({
      icon: SparkleIcon,
      tint: 'text-purple',
      fill: 'bg-purple/15',
    }))
    .with({ kind: 'prompt', runMode: 'background' }, (prompt) =>
      prompt.sends
        ? { icon: PaperPlaneIcon, tint: 'text-yellow', fill: 'bg-yellow/15' }
        : { icon: SparkleIcon, tint: 'text-accent', fill: 'bg-accent/15' }
    )
    .with({ kind: 'entity', action: 'reply' }, () => ({
      icon: EnvelopeIcon,
      tint: 'text-blue',
      fill: 'bg-blue/15',
    }))
    .with({ kind: 'entity', action: 'review' }, () => ({
      icon: FileTextIcon,
      tint: 'text-cyan',
      fill: 'bg-cyan/15',
    }))
    .with({ kind: 'entity', action: 'follow_up' }, () => ({
      icon: ArrowBendUpLeftIcon,
      tint: 'text-green',
      fill: 'bg-green/15',
    }))
    .with({ kind: 'routine' }, () => ({
      icon: ClockIcon,
      tint: 'text-orange',
      fill: 'bg-orange/15',
    }))
    .exhaustive();
}

/**
 * A suggestion's glyph: the icon its generation picked, else its kind's. It
 * takes the surrounding ink.
 */
export function SuggestionGlyph(props: {
  suggestion: Suggestion;
  class?: string;
}) {
  return (
    <span
      aria-hidden="true"
      class={cn('flex shrink-0 items-center justify-center', props.class)}
      // An emoji is sized against the glyph's width.
      style={{ 'container-type': 'inline-size' }}
    >
      <AppearanceGlyph appearance={props.suggestion.appearance}>
        <Dynamic
          component={suggestionLook(props.suggestion).icon}
          class="size-full"
        />
      </AppearanceGlyph>
    </span>
  );
}

/**
 * A suggestion's colour as an inline style: the one its generation picked,
 * else none, and its kind's tint class colours it.
 */
export function suggestionColor(suggestion: Suggestion): string | undefined {
  return appearanceColor(suggestion.appearance?.color);
}

/**
 * A suggestion's tile: its glyph in its colour on the app's item media
 * square, or a check once the suggestion is a finished row.
 */
export function SuggestionTile(props: {
  suggestion: Suggestion;
  finished?: boolean;
}) {
  const color = () => suggestionColor(props.suggestion);

  return (
    <Item.Media class="size-7 self-start" aria-hidden="true">
      <Show when={!props.finished} fallback={<CheckIcon class="size-4" />}>
        <span
          class={cn('flex', !color() && suggestionLook(props.suggestion).tint)}
          style={color() ? { color: color() } : undefined}
        >
          <SuggestionGlyph suggestion={props.suggestion} class="size-4" />
        </span>
      </Show>
    </Item.Media>
  );
}
