import type { PreviewBlockTarget } from '@components/app/previewTarget';
import type { SplitPanelContextType } from '@components/app/split-layout/context';
import { render } from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { beforeEach, expect, it, vi } from 'vitest';

type DetailProps = {
  route: { id: string; section: string; discussionId?: string };
  onSectionChange(section: string): void;
};

const mocks = vi.hoisted(() => ({
  detail: undefined as DetailProps | undefined,
}));
vi.mock('@app/features/projects/project-detail', () => ({
  ProjectDetail: (props: DetailProps) => {
    mocks.detail = props;
    return null;
  },
}));
vi.mock('@components/app/PreviewPanel', () => ({
  PreviewFrame: (props: { children: JSX.Element }) => props.children,
}));
vi.mock('@components/app/side-panel', () => ({
  SidePanel: { Root: (props: { children: JSX.Element }) => props.children },
}));
vi.mock('@app/components/view-shell', () => ({
  ViewBreadcrumbs: {
    Root: (props: { children: JSX.Element }) => props.children,
  },
}));
vi.mock('@entity', () => ({
  ListEntityMetadataQueryProvider: (props: { children: JSX.Element }) =>
    props.children,
}));

import { InboxProjectPreview } from './inbox-project-preview';

const PROJECT = '01a1899a-b629-7e50-8e65-079fca623856';
const target = (discussionId: string): PreviewBlockTarget => ({
  blockType: 'initiative',
  blockId: PROJECT,
  aliasContext: undefined,
  params: { section: 'overview', discussionId },
});
const route = () => mocks.detail?.route;

beforeEach(() => {
  mocks.detail = undefined;
});

it('opens at the comment, and a section chosen for one row does not carry over to the next', () => {
  const [shown, setShown] = createSignal(target('comment-a'));
  const [request, setRequest] = createSignal(0);
  render(() => (
    <InboxProjectPreview
      target={shown()}
      navigationRequest={request()}
      splitPanelContext={{} as SplitPanelContextType}
      onDelete={() => {}}
    />
  ));
  expect(route()).toEqual({
    id: PROJECT,
    section: 'overview',
    discussionId: 'comment-a',
  });

  mocks.detail?.onSectionChange('tasks');
  expect(route()).toEqual({
    id: PROJECT,
    section: 'tasks',
    discussionId: undefined,
  });

  setShown(target('comment-c'));
  expect(route()).toMatchObject({
    section: 'overview',
    discussionId: 'comment-c',
  });

  // Back on the first row, it opens at its comment again.
  setShown(target('comment-a'));
  expect(route()).toMatchObject({
    section: 'overview',
    discussionId: 'comment-a',
  });

  mocks.detail?.onSectionChange('time');
  setRequest(1);
  expect(route()).toMatchObject({
    section: 'overview',
    discussionId: 'comment-a',
  });
});
