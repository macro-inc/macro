import { Card } from '@ui/components/Card';
import { Show } from 'solid-js';
import { CARD_SPEC } from '../core/specs/card';
import { defineElement } from '../primitives/define-element';
import { hasContent } from '../primitives/display-slots';

export function defineCard() {
  defineElement(CARD_SPEC, ({ props, slot, place }) => {
    const media = slot('media');
    const body = slot();
    const footer = slot('footer');
    return (
      <Card variant={props.variant}>
        <Show when={hasContent(media())}>
          <Card.Media>{place('media')}</Card.Media>
        </Show>
        <Show when={props.heading || props.description}>
          <Card.Header>
            <Show when={props.heading}>
              <Card.Title>{props.heading}</Card.Title>
            </Show>
            <Show when={props.description}>
              <Card.Description>{props.description}</Card.Description>
            </Show>
          </Card.Header>
        </Show>
        <Show when={hasContent(body())}>
          <Card.Body>{place()}</Card.Body>
        </Show>
        <Show when={hasContent(footer())}>
          <Card.Footer>{place('footer')}</Card.Footer>
        </Show>
      </Card>
    );
  });
}
