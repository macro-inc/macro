import { Item } from '@ui/components/Item';
import { Show } from 'solid-js';
import { ITEM_SPEC } from '../core/specs/item';
import { defineElement } from '../primitives/define-element';
import { hasContent } from '../primitives/display-slots';

export function defineItem() {
  defineElement(ITEM_SPEC, ({ props, slot, place }) => {
    const icon = slot('icon');
    const media = slot('media');
    const metadata = slot('metadata');
    const body = slot();
    const actions = slot('actions');
    return (
      <Item variant={props.variant} size={props.size}>
        <Show when={hasContent(icon())}>
          <Item.Icon>{place('icon')}</Item.Icon>
        </Show>
        <Show when={hasContent(media())}>
          <Item.Media>{place('media')}</Item.Media>
        </Show>
        <Item.Content>
          <Show when={props.heading}>
            <Item.Title>{props.heading}</Item.Title>
          </Show>
          <Show when={props.description}>
            <Item.Description>{props.description}</Item.Description>
          </Show>
          <Show when={hasContent(metadata())}>
            <Item.Metadata>{place('metadata')}</Item.Metadata>
          </Show>
          <Show when={hasContent(body())}>{place()}</Show>
        </Item.Content>
        <Show when={hasContent(actions())}>
          <Item.Actions>{place('actions')}</Item.Actions>
        </Show>
      </Item>
    );
  });
}
