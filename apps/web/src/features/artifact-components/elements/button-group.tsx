import { ButtonGroup } from '@ui/components/ButtonGroup';
import {
  type Accessor,
  createSignal,
  For,
  Match,
  onCleanup,
  Switch,
} from 'solid-js';
import { BUTTON_GROUP_SPEC } from '../core/specs/button-group';
import { defineElement } from '../primitives/define-element';

export function defineButtonGroup() {
  defineElement(BUTTON_GROUP_SPEC, ({ props, slot }) => {
    const parts = () =>
      slot()().filter(
        (node): node is HTMLButtonElement | HTMLHRElement =>
          node instanceof HTMLButtonElement || node instanceof HTMLHRElement
      );
    return (
      <ButtonGroup
        variant={props.variant}
        size={props.size}
        finish={props.finish}
        aria-label={props.label}
      >
        <For each={parts()}>
          {(part) => (
            <Switch>
              <Match when={part instanceof HTMLHRElement}>
                <ButtonGroup.Divider />
              </Match>
              <Match when={part instanceof HTMLButtonElement && part}>
                {(button) => <Segment button={button()} />}
              </Match>
            </Switch>
          )}
        </For>
      </ButtonGroup>
    );
  });
}

/**
 * One segment showing a copy of the page's `<button>`, which stays hidden in
 * the element: pressing the segment clicks it, so its own listeners,
 * `onclick` and form submission run as written.
 */
function Segment(props: { button: HTMLButtonElement }) {
  const version = watch(props.button);
  const content = () => {
    version();
    return [...props.button.childNodes].map((node) => node.cloneNode(true));
  };
  const attribute = (name: string) => {
    version();
    return props.button.getAttribute(name) ?? undefined;
  };
  const pressed = () => {
    const value = attribute('aria-pressed');
    return value === 'true' || value === 'false' ? value === 'true' : undefined;
  };
  return (
    <ButtonGroup.Button
      type="button"
      disabled={attribute('disabled') !== undefined}
      aria-label={attribute('aria-label')}
      aria-pressed={pressed()}
      tooltip={attribute('title')}
      onClick={() => props.button.click()}
    >
      {content()}
    </ButtonGroup.Button>
  );
}

/** Changes whenever the page changes the button or what is inside it. */
function watch(button: HTMLButtonElement): Accessor<number> {
  const [version, setVersion] = createSignal(0);
  const observer = new MutationObserver(() => setVersion((count) => count + 1));
  observer.observe(button, {
    attributes: true,
    childList: true,
    characterData: true,
    subtree: true,
  });
  onCleanup(() => observer.disconnect());
  return version;
}
