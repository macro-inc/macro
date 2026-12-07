import { TabSelector } from '@ui/components/TabSelector';
import { Tooltip } from '@ui/components/Tooltip';
import { createMemo, For } from 'solid-js';
import { TAB_SELECTOR_SPEC } from '../core/specs/tab-selector';
import { defineElement } from '../primitives/define-element';

type Panel = {
  value: string;
  label: string;
  disabled: boolean;
  element: HTMLElement;
};

/** The page's children that are panels: elements with `data-tab`. */
function readPanels(nodes: Node[]): Panel[] {
  return nodes.flatMap((node) => {
    if (!(node instanceof HTMLElement)) return [];
    const value = node.dataset.tab;
    if (value === undefined) return [];
    return [
      {
        value,
        label: node.dataset.label || value,
        disabled: node.dataset.disabled !== undefined,
        element: node,
      },
    ];
  });
}

export function defineTabSelector() {
  defineElement(TAB_SELECTOR_SPEC, ({ props, set, slot, emit }) => {
    const panels = createMemo(() => readPanels(slot()()));
    const current = () =>
      panels().find((panel) => panel.value === props.value)?.value ??
      panels().find((panel) => !panel.disabled)?.value;
    return (
      <TabSelector.Root
        value={current()}
        onChange={(value) => {
          if (value === current()) return;
          set('value', value);
          emit('change');
        }}
        class="flex min-w-0 flex-col gap-3"
      >
        <TabSelector class="max-w-full self-start">
          <TabSelector.List aria-label={props.label}>
            <For each={panels()}>
              {(panel) => (
                <Tooltip label={panel.label}>
                  <TabSelector.Tab
                    value={panel.value}
                    disabled={panel.disabled}
                  >
                    <span class="truncate">{panel.label}</span>
                  </TabSelector.Tab>
                </Tooltip>
              )}
            </For>
          </TabSelector.List>
        </TabSelector>
        {/* Every panel stays mounted, so the page's nodes stay in the
            document; only the selected one shows. */}
        <For each={panels()}>
          {(panel) => (
            <TabSelector.Panel
              value={panel.value}
              forceMount
              hidden={panel.value !== current()}
              class="min-w-0 outline-none"
            >
              {panel.element}
            </TabSelector.Panel>
          )}
        </For>
      </TabSelector.Root>
    );
  });
}
