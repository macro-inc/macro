import type { Accessor, Component, JSX } from 'solid-js';
import type { CreateMenuSection } from './core/create-menu-details';
import type { CreatableBlock } from './types';

export type LauncherInnerProps = {
  onClose: (shouldReturnFocus?: boolean) => void;
  blocks?: CreatableBlock[];
};

export type LauncherBodyState = {
  sections: Accessor<CreateMenuSection[]>;
  blocks: Accessor<CreatableBlock[]>;
  selectedIndex: Accessor<number>;
  searchMode: Accessor<boolean>;
  shiftHeld: Accessor<boolean>;
  itemId: (item: CreatableBlock) => string;
  select: (index: number) => void;
  step: (direction: number) => void;
  choose: (item: CreatableBlock) => void;
  scrollSelectedIntoView: Accessor<boolean>;
};

export type LauncherShellProps = LauncherInnerProps & {
  children: (state: LauncherBodyState) => JSX.Element;
  footerAction?: (state: LauncherBodyState) => JSX.Element;
  class?: string;
  horizontalNavigation?: boolean;
  groupItems?: (
    items: CreatableBlock[],
    recentItems: CreatableBlock[]
  ) => CreateMenuSection[];
};

export type LauncherLayoutProps = LauncherInnerProps & {
  Shell: Component<LauncherShellProps>;
};
