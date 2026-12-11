import { type Accessor, createEffect, on, onCleanup } from 'solid-js';

export type ListNavActions = {
  next: VoidFunction;
  previous: VoidFunction;
  select: (event?: KeyboardEvent) => void;
};

export function useListKeyBindings(elem: Accessor<HTMLElement | undefined>) {
  let actions: ListNavActions | undefined;
  let unbind: VoidFunction | undefined;

  const onKeyDown = (e: KeyboardEvent) => {
    if (!actions) return;
    if (e.key === 'ArrowDown' || (e.key === 'j' && e.ctrlKey)) {
      e.preventDefault();
      actions.next();
    } else if (e.key === 'ArrowUp' || (e.key === 'k' && e.ctrlKey)) {
      e.preventDefault();
      actions.previous();
    } else if (e.key === 'Enter') {
      if (
        e.target instanceof HTMLElement &&
        e.target.closest('button, a, [role="button"]')
      ) {
        return;
      }
      e.preventDefault();
      actions.select(e);
    }
  };

  createEffect(
    on(elem, (el) => {
      unbind?.();
      if (!el) return;
      el.addEventListener('keydown', onKeyDown);
      unbind = () => el.removeEventListener('keydown', onKeyDown);
    })
  );

  onCleanup(() => unbind?.());

  return (nextActions: ListNavActions | undefined) => {
    actions = nextActions;
  };
}
