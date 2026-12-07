import { defineAvatar, defineAvatarGroup } from './avatar';
import { defineCard } from './card';
import { defineCollapse } from './collapse';
import { defineEmptyState } from './empty-state';
import { defineHotkey } from './hotkey';
import { defineInvert } from './invert';
import { defineItem } from './item';
import { definePanel } from './panel';
import { defineProgressPill, defineProgressRing } from './progress';
import { defineScroll } from './scroll';
import {
  defineSideNav,
  defineSideNavGroup,
  defineSideNavItem,
} from './side-nav';
import { defineSpinner } from './spinner';
import { defineTagDot } from './tag-dot';
import { defineToolbar } from './toolbar';

/** Defines the display elements. */
export function defineDisplayElements() {
  defineAvatar();
  defineAvatarGroup();
  defineCard();
  defineItem();
  definePanel();
  defineEmptyState();
  defineSpinner();
  defineProgressPill();
  defineProgressRing();
  defineTagDot();
  defineHotkey();
  defineCollapse();
  defineScroll();
  defineToolbar();
  defineSideNav();
  defineSideNavGroup();
  defineSideNavItem();
  defineInvert();
}
