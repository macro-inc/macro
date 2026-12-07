import { SideNav } from '@ui/components/SideNav';
import {
  SIDE_NAV_GROUP_SPEC,
  SIDE_NAV_ITEM_SPEC,
  SIDE_NAV_SPEC,
} from '../core/specs/side-nav';
import { defineElement } from '../primitives/define-element';
import { hasContent } from '../primitives/display-slots';

export function defineSideNav() {
  defineElement(SIDE_NAV_SPEC, ({ place }) => <SideNav>{place()}</SideNav>);
}

export function defineSideNavGroup() {
  defineElement(SIDE_NAV_GROUP_SPEC, ({ props, place }) => (
    <SideNav.Group label={props.label}>{place()}</SideNav.Group>
  ));
}

export function defineSideNavItem() {
  defineElement(SIDE_NAV_ITEM_SPEC, ({ props, slot, place, emit }) => {
    const icon = slot('icon');
    return (
      <SideNav.Item
        active={props.active}
        disabled={props.disabled}
        icon={hasContent(icon()) ? () => place('icon') : undefined}
        onSelect={() => emit('choose')}
      >
        {place()}
      </SideNav.Item>
    );
  });
}
