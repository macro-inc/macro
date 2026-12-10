import { t } from '@app/lib/i18n';
import { lazyNamed } from '@core/util/lazyNamed';
import {
  AccountManagerRequestNode,
  AgentActivityNode,
  AgentContextNode,
  AgentSessionMentionNode,
  AwaitNode,
  BookingLinkMentionNode,
  ConnectAppNode,
  ContactMentionNode,
  CursorSystemNotificationNode,
  DatabaseQueryNode,
  DateMentionNode,
  DiffInsertNode,
  DocumentCardNode,
  type DocumentMentionDecoratorProps,
  DocumentMentionNode,
  EquationNode,
  GroupMentionNode,
  HorizontalRuleNode,
  HtmlRenderNode,
  ImageNode,
  MagicChipNode,
  PasteNode as PasteNodeClass,
  type PullRequestMentionDecoratorProps,
  PullRequestMentionNode,
  ReplyTargetNode,
  SnapshotNode,
  TagMentionNode,
  ThemeMentionNode,
  UnknownMentionNode,
  UserMentionNode,
  VideoNode,
  WatermarkNode,
} from '@macro-inc/lexical-core';
import {
  clearDecorators,
  setDecorator,
} from '@macro-inc/lexical-core/decoratorRegistry';
import type { HtmlRenderDecoratorProps } from '@macro-inc/lexical-core/nodes/HtmlRenderNode';
import { Skeleton } from '@ui/components/Skeleton';
import type { LexicalEditor, NodeKey } from 'lexical';
import { createComponent, Suspense, useContext } from 'solid-js';
import { AccountManagerRequest } from './component/decorator/AccountManagerRequest';
import { AgentActivity } from './component/decorator/AgentActivity';
import { AgentContext } from './component/decorator/AgentContext';
import { AgentSessionMention } from './component/decorator/AgentSessionMention';
import { Await } from './component/decorator/Await';
import { BookingLinkMention } from './component/decorator/BookingLinkMention';
import { ConnectApp } from './component/decorator/ConnectApp';
import { ContactMention } from './component/decorator/ContactMention';
import { CursorSystemNotification } from './component/decorator/CursorSystemNotification';
import { DatabaseQuery } from './component/decorator/DatabaseQuery';
import { DateMention } from './component/decorator/DateMention';
import { DiffInsert } from './component/decorator/DiffInsert';
import { DocumentCard } from './component/decorator/DocumentCard';
import {
  DocumentMention,
  DocumentMentionStatic,
} from './component/decorator/DocumentMention';
import { Equation } from './component/decorator/Equation';
import { GroupMention } from './component/decorator/GroupMention';
import { HorizontalRule } from './component/decorator/HorizontalRule';
import { LazyDecorator } from './component/decorator/LazyDecorator';
import { MagicChip } from './component/decorator/MagicChip';
import { MarkdownImage } from './component/decorator/MarkdownImage';
import { MarkdownVideo } from './component/decorator/MarkdownVideo';
import { PasteNode } from './component/decorator/PasteNode';
import {
  PullRequestMention,
  PullRequestMentionStatic,
} from './component/decorator/PullRequestMention';
import { ReplyTarget } from './component/decorator/ReplyTarget';
import { Snapshot } from './component/decorator/Snapshot';
import { TagMention } from './component/decorator/TagMention';
import { ThemeMention } from './component/decorator/ThemeMention';
import { UnknownMention } from './component/decorator/UnknownMention';
import { UserMention } from './component/decorator/UserMention';
import { Watermark } from './component/decorator/Watermark';
import { registerDiffNodeFactory } from './component/dom-factory/diff-factory';
import {
  type LexicalWrapper,
  LexicalWrapperContext,
} from './context/LexicalWrapperContext';

// The email HTML renderer (parse5, css-tree) loads with the first rendered
// HTML node. Its own Suspense keeps a loading node from suspending the editor.
const LazyHtmlRender = lazyNamed(
  () => import('./component/decorator/HtmlRender'),
  'HtmlRender'
);
const HtmlRender = (props: HtmlRenderDecoratorProps) =>
  createComponent(Suspense, {
    get fallback() {
      return createComponent(Skeleton.Root, {
        label: t('documentLoading.message'),
        get children() {
          return createComponent(Skeleton.Text, { lines: 4, size: 'sm' });
        },
      });
    },
    get children() {
      return createComponent(LazyHtmlRender, props);
    },
  });

const upgradedMentionKeys = new WeakMap<LexicalEditor, Set<NodeKey>>();

function isMentionUpgraded(
  editor: LexicalEditor | undefined,
  key: NodeKey
): boolean {
  return editor ? (upgradedMentionKeys.get(editor)?.has(key) ?? false) : false;
}

function markMentionUpgraded(
  editor: LexicalEditor | undefined,
  key: NodeKey
): void {
  if (!editor) return;
  let keys = upgradedMentionKeys.get(editor);
  if (!keys) {
    keys = new Set();
    upgradedMentionKeys.set(editor, keys);
  }
  keys.add(key);
}

function isMentionNodeSelected(
  wrapper: LexicalWrapper | undefined,
  key: NodeKey
): boolean {
  const selection = wrapper?.selection;
  return Boolean(selection?.type === 'node' && selection.nodeKeys.has(key));
}

function LazyDocumentMention(props: DocumentMentionDecoratorProps) {
  const wrapper = useContext(LexicalWrapperContext);
  const editor = wrapper?.editor;
  return createComponent(LazyDecorator, {
    get eager() {
      return (
        isMentionUpgraded(editor, props.key) ||
        isMentionNodeSelected(wrapper, props.key)
      );
    },
    onUpgrade: () => markMentionUpgraded(editor, props.key),
    get placeholder() {
      return createComponent(DocumentMentionStatic, props);
    },
    render: () => createComponent(DocumentMention, props),
  });
}

function LazyPullRequestMention(props: PullRequestMentionDecoratorProps) {
  const wrapper = useContext(LexicalWrapperContext);
  const editor = wrapper?.editor;
  return createComponent(LazyDecorator, {
    get eager() {
      return (
        isMentionUpgraded(editor, props.key) ||
        isMentionNodeSelected(wrapper, props.key)
      );
    },
    onUpgrade: () => markMentionUpgraded(editor, props.key),
    get placeholder() {
      return createComponent(PullRequestMentionStatic, props);
    },
    render: () => createComponent(PullRequestMention, props),
  });
}

/**
 * This has to run once before any Lexicals mount. Currently imported in index.tsx.
 */
export function initializeLexical() {
  clearDecorators();
  setDecorator(AgentContextNode, AgentContext);
  setDecorator(AgentActivityNode, AgentActivity);
  setDecorator(HorizontalRuleNode, HorizontalRule);
  setDecorator(UserMentionNode, UserMention);
  setDecorator(GroupMentionNode, GroupMention);
  setDecorator(DocumentMentionNode, LazyDocumentMention);
  setDecorator(DocumentCardNode, DocumentCard);
  setDecorator(PasteNodeClass, PasteNode);
  setDecorator(PullRequestMentionNode, LazyPullRequestMention);
  setDecorator(BookingLinkMentionNode, BookingLinkMention);
  setDecorator(AgentSessionMentionNode, AgentSessionMention);
  setDecorator(ReplyTargetNode, ReplyTarget);
  setDecorator(ContactMentionNode, ContactMention);
  setDecorator(DatabaseQueryNode, DatabaseQuery);
  setDecorator(DateMentionNode, DateMention);
  setDecorator(DiffInsertNode, DiffInsert);
  setDecorator(ImageNode, MarkdownImage);
  setDecorator(VideoNode, MarkdownVideo);
  setDecorator(EquationNode, Equation);
  setDecorator(SnapshotNode, Snapshot);
  setDecorator(HtmlRenderNode, HtmlRender);
  setDecorator(ThemeMentionNode, ThemeMention);
  setDecorator(ConnectAppNode, ConnectApp);
  setDecorator(AccountManagerRequestNode, AccountManagerRequest);
  setDecorator(TagMentionNode, TagMention);
  setDecorator(UnknownMentionNode, UnknownMention);
  setDecorator(WatermarkNode, Watermark);
  setDecorator(AwaitNode, Await);
  setDecorator(MagicChipNode, MagicChip);
  setDecorator(CursorSystemNotificationNode, CursorSystemNotification);
  registerDiffNodeFactory();
}
