import { Panel } from '@ui/components/Panel';
import { Show } from 'solid-js';
import { PANEL_SPEC } from '../core/specs/panel';
import { defineElement } from '../primitives/define-element';
import { hasContent } from '../primitives/display-slots';

export function definePanel() {
  defineElement(PANEL_SPEC, ({ props, slot, place }) => {
    const header = slot('header');
    const toolbar = slot('toolbar');
    const footer = slot('footer');
    return (
      <Panel>
        <Show when={hasContent(header())}>
          <Panel.Header>{place('header')}</Panel.Header>
        </Show>
        <Show when={hasContent(toolbar())}>
          <Panel.Toolbar>{place('toolbar')}</Panel.Toolbar>
        </Show>
        <Panel.Body scroll={props.scrollable}>{place()}</Panel.Body>
        <Show when={hasContent(footer())}>
          <Panel.Footer>{place('footer')}</Panel.Footer>
        </Show>
      </Panel>
    );
  });
}
