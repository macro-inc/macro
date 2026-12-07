import { NotificationStack } from '@ui/components/NotificationStack';
import { createMemo, createSignal, onCleanup } from 'solid-js';
import { NOTIFICATION_STACK_SPEC } from '../core/specs/notification-stack';
import { defineElement } from '../primitives/define-element';

let nextCardKey = 0;
const CARD_KEYS = new WeakMap<Element, string>();

function cardKey(card: Element) {
  const existing = CARD_KEYS.get(card);
  if (existing) return existing;
  const key = String(++nextCardKey);
  CARD_KEYS.set(card, key);
  return key;
}

export function defineNotificationStack() {
  defineElement(
    NOTIFICATION_STACK_SPEC,
    ({ host, props, set, slot, place, emit }) => {
      // A card the page removes leaves the card it was shown in; this
      // counts those removals so the list drops it.
      const [removals, setRemovals] = createSignal(0);
      const observer = new MutationObserver((mutations) => {
        let removed = false;
        for (const mutation of mutations)
          for (const node of mutation.removedNodes) {
            if (!(node instanceof Element) || !CARD_KEYS.has(node)) continue;
            // A card shown in the stack leaves a copy behind while it
            // animates out; one never shown just goes.
            const shown =
              mutation.target instanceof HTMLElement && !mutation.target.hidden;
            if (node.parentNode === null && shown) {
              const copy = node.cloneNode(true);
              if (copy instanceof HTMLElement) copy.inert = true;
              mutation.target.appendChild(copy);
            }
            removed = true;
          }
        if (removed) setRemovals((count) => count + 1);
      });
      observer.observe(host, { childList: true, subtree: true });
      onCleanup(() => observer.disconnect());

      const cards = createMemo(() => {
        removals();
        const elements = slot()().filter(
          (node): node is Element =>
            node instanceof Element && host.contains(node)
        );
        return [...new Set(elements)].reverse();
      });

      return (
        <NotificationStack
          label={props.label ?? 'Notifications'}
          title={place('heading')}
          items={cards()}
          itemKey={cardKey}
          expanded={props.expanded}
          onExpandedChange={(expanded) => {
            if (expanded === props.expanded) return;
            set('expanded', expanded);
            // Collapsing because cards ran out is not the person's toggle.
            if (cards().length > 1) emit('expandedchange');
          }}
        >
          {(card) => card}
        </NotificationStack>
      );
    }
  );
}
