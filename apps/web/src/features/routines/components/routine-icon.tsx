import { cn } from '@ui';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';
import { AppearanceGlyph } from '../../entity-appearance/components/appearance-glyph';
import {
  appearanceColor,
  type EntityAppearance,
} from '../../entity-appearance/core/appearance';
import type { TriggerKind } from '../core/routine-triggers';
import { triggerKindIcon } from './routine-trigger-icons';

/**
 * A routine's icon, the same wherever its page shows it: the icon chosen for
 * it, else its first trigger's. A chosen colour tints it; without one it takes
 * the surrounding ink.
 */
export function RoutineIcon(props: {
  appearance?: EntityAppearance | null;
  trigger?: TriggerKind;
  class?: string;
  /** Take the surrounding ink even with a chosen colour; its tile tints it. */
  inheritColor?: boolean;
}) {
  return (
    <span
      aria-hidden="true"
      data-slot="routine-icon"
      class={cn('flex shrink-0 items-center justify-center', props.class)}
      // An emoji is sized against the icon's width.
      style={{
        color: props.inheritColor
          ? undefined
          : appearanceColor(props.appearance?.color),
        'container-type': 'inline-size',
      }}
    >
      <AppearanceGlyph appearance={props.appearance}>
        <Dynamic component={triggerKindIcon(props.trigger)} class="size-full" />
      </AppearanceGlyph>
    </span>
  );
}

/** The tint of a routine's tile with no colour chosen: its trigger's part of the app. */
export function triggerTint(kind: TriggerKind | undefined): string {
  return match(kind)
    .with('email', () => 'text-blue')
    .with('task', () => 'text-green')
    .with('document', () => 'text-cyan')
    .with('channel', () => 'text-purple')
    .with('call', () => 'text-red')
    .with('github', () => 'text-pink')
    .with('schedule', undefined, () => 'text-orange')
    .exhaustive();
}

/**
 * A routine's icon on a tile tinted with its colour: the one chosen for it,
 * else its trigger's. Grey while it is off. The routines list and the
 * routine's page both draw this tile, so they always agree; callers set only
 * its size and corners.
 */
export function RoutineTile(props: {
  appearance?: EntityAppearance | null;
  trigger?: TriggerKind;
  off?: boolean;
  /** The tile's size and corners. */
  class: string;
  /** The icon's size. */
  iconClass: string;
}) {
  const color = () => appearanceColor(props.appearance?.color);
  return (
    <span
      aria-hidden="true"
      data-slot="routine-tile"
      class={cn(
        'flex shrink-0 items-center justify-center',
        props.off
          ? 'bg-button-secondary-bg text-ink-placeholder'
          : 'bg-current/15',
        !props.off && !color() && triggerTint(props.trigger),
        props.class
      )}
      style={!props.off && color() ? { color: color() } : undefined}
    >
      <RoutineIcon
        appearance={props.appearance}
        trigger={props.trigger}
        inheritColor
        class={props.iconClass}
      />
    </span>
  );
}
