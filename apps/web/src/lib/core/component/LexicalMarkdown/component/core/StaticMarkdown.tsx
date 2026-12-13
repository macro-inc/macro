/**
 * This is a manual tree walk renderer for the LexicalEditor synced markdown. It renders
 * the markdown features that are supported by our LexicalEngine.
 */

import {
  isEntityMessageCard,
  messageCardRoute,
} from '@app/features/agent-cards/core/message-card-route';
import { displayImageUrl } from '@core/util/imageProxy';
import CaretDown from '@icon/system/regular/caret-down.svg';
import type { CodeNode } from '@lexical/code';
import { PrismTokenizer } from '@lexical/code';
import { $isAutoLinkNode, $isLinkNode, type LinkNode } from '@lexical/link';
import {
  $getListDepth,
  $isListNode,
  type ListItemNode,
  type ListNode,
} from '@lexical/list';
import type { HeadingNode, QuoteNode } from '@lexical/rich-text';
import type { TableCellNode, TableNode, TableRowNode } from '@lexical/table';
import {
  $isClassedBlockNode,
  type AccountManagerRequestNode,
  type AgentActivityNode,
  type AgentContextNode,
  type AgentSessionMentionNode,
  type AwaitNode,
  type BookingLinkMentionNode,
  CALLOUT_ICON_CLASS,
  type CalloutNode,
  type ClassedBlockNode,
  type ConnectAppNode,
  type ContactMentionNode,
  type CursorSystemNotificationNode,
  type DatabaseQueryNode,
  type DateMentionNode,
  DEFAULT_LANGUAGE,
  DETAILS_CHEVRON_CLASS,
  type DetailsNode,
  type DetailsSummaryNode,
  type DocumentCardNode,
  type DocumentMentionNode,
  type EquationNode,
  type GroupMentionNode,
  type HorizontalRuleNode,
  type ImageNode,
  isSupportedLanguage,
  type MagicChipNode,
  normalizedLanguage,
  type PasteNode,
  PROMPT_LANGUAGE,
  type PullRequestMentionNode,
  type ReplyTargetNode,
  type SnapshotNode,
  StaticRenderNodeTypes,
  type TagMentionNode,
  type ThemeMentionNode,
  type UnknownMentionNode,
  type UserMentionNode,
  type VideoNode,
  type WatermarkNode,
} from '@macro-inc/lexical-core';
import { Card, cn } from '@ui';
import {
  $getRoot,
  createEditor,
  type EditorState,
  type EditorThemeClasses,
  type ElementNode,
  type LexicalEditor,
  type LexicalNode,
  type LineBreakNode,
  type ParagraphNode,
  type RootNode,
  TEXT_TYPE_TO_FORMAT,
  type TextFormatType,
  type TextNode,
} from 'lexical';
import type { Accessor, JSX, ParentProps } from 'solid-js';
import {
  createContext,
  createEffect,
  createMemo,
  createSignal,
  For,
  onCleanup,
  Show,
  useContext,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { replaceCitations } from '../../citationsUtils';
import { MarkdownHostContext } from '../../context/MarkdownHostContext';
import { MarkdownImageSourceContext } from '../../context/MarkdownImageSourceContext';
import '../../styles.css';
import type { BlockName } from '@core/block';
import {
  ENABLE_STATIC_DOCUMENT_CARDS,
  ENABLE_SVG_PREVIEW,
} from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import type { MarkNode } from '@lexical/mark';
import type { SearchMatchNode } from '@macro-inc/lexical-core/nodes/SearchMatchNode';
import { isAllowedLinkUrl } from '@macro-inc/lexical-core/utils/link-url';
import { theme as baseTheme, createTheme } from '../../theme';
import { forceSingleLine, setEditorStateFromMarkdown } from '../../utils';
import { splitMarkdownSections } from '../../utils/markdown-sections';
import { windowToFirstSearchMatch } from '../../utils/search-match-window';
import { StaticCodeBoxAccessory } from '../accessory/CodeBoxAccessory';
import {
  PromptBlockLabel,
  PromptBlockRun,
} from '../accessory/PromptBlockHeader';
import { AccountManagerRequest as AccountManagerRequestDecorator } from '../decorator/AccountManagerRequest';
import { AgentActivity as AgentActivityDecorator } from '../decorator/AgentActivity';
import { AgentContext as AgentContextDecorator } from '../decorator/AgentContext';
import { AgentSessionMention as AgentSessionMentionDecorator } from '../decorator/AgentSessionMention';
import { Await as AwaitDecorator } from '../decorator/Await';
import { BookingLinkMention as BookingLinkMentionDecorator } from '../decorator/BookingLinkMention';
import { ConnectApp as ConnectAppDecorator } from '../decorator/ConnectApp';
import { ContactMention as ContactMentionDecorator } from '../decorator/ContactMention';
import { CursorSystemNotification as CursorSystemNotificationDecorator } from '../decorator/CursorSystemNotification';
import { DatabaseQuery as DatabaseQueryDecorator } from '../decorator/DatabaseQuery';
import { DateMention as DateMentionDecorator } from '../decorator/DateMention';
import { DocumentCard as DocumentCardDecorator } from '../decorator/DocumentCard';
import {
  DocumentMention as DocumentMentionDecorator,
  DocumentMentionStatic,
} from '../decorator/DocumentMention';
import { Equation as EquationDecorator } from '../decorator/Equation';
import { GroupMention as GroupMentionDecorator } from '../decorator/GroupMention';
import { LazyDecorator } from '../decorator/LazyDecorator';
import { MagicChip as MagicChipDecorator } from '../decorator/MagicChip';
import { MarkdownImage as ImageDecorator } from '../decorator/MarkdownImage';
import { MarkdownVideo as VideoDecorator } from '../decorator/MarkdownVideo';
import { PasteNode as PasteNodeDecorator } from '../decorator/PasteNode';
import { PullRequestMention as PullRequestMentionDecorator } from '../decorator/PullRequestMention';
import { ReplyTarget as ReplyTargetDecorator } from '../decorator/ReplyTarget';
import { Snapshot as SnapshotDecorator } from '../decorator/Snapshot';
import { TagMention as TagMentionDecorator } from '../decorator/TagMention';
import { ThemeMention as ThemeMentionDecorator } from '../decorator/ThemeMention';
import { UnknownMention as UnknownMentionDecorator } from '../decorator/UnknownMention';
import { UserMention as UserMentionDecorator } from '../decorator/UserMention';
import { Watermark as WatermarkDecorator } from '../decorator/Watermark';
import { CalloutToneIcon } from '../misc/CalloutTone';
import { LinkWithPreview } from './LinkWithPreview';

type HeadingTag = 'h1' | 'h2' | 'h3' | 'h4' | 'h5' | 'h6';

// The supported inline formatting options.
const TextFormats: TextFormatType[] = [
  'code',
  'bold',
  'italic',
  'underline',
  'strikethrough',
  'highlight',
  'subscript',
  'superscript',
];

type Token = {
  type: string;
  content: string | Token | (string | Token)[];
};

const CodeHighlightShim = {
  createEmptyLinePlaceholder: (): Node => {
    const spanNode = document.createElement('span');
    spanNode.classList.add('md-code-empty-line');
    spanNode.setAttribute('aria-hidden', 'true');
    spanNode.innerText = '\u200B';
    return spanNode;
  },

  /**
   * Get highlight spans from the Prism tokens.
   */
  getHighlights: (
    tokens: Array<string | Token>,
    type: string | null,
    theme: EditorThemeClasses
  ): Node[] => {
    const nodes: Node[] = [];
    let atLineStart = true;
    for (const token of tokens) {
      if (typeof token === 'string') {
        const partials = token.split(/(\n|\t)/);
        const partialsLength = partials.length;
        for (let i = 0; i < partialsLength; i++) {
          const part = partials[i];
          if (part === '\n' || part === '\r\n') {
            if (atLineStart) {
              nodes.push(CodeHighlightShim.createEmptyLinePlaceholder());
            }
            nodes.push(document.createElement('br'));
            atLineStart = true;
          } else if (part === '\t') {
            const tabNode = document.createElement('span');
            const className = theme.tab;
            if (className) tabNode.classList.add(className);
            nodes.push(tabNode);
            atLineStart = false;
          } else if (part.length > 0) {
            const spanNode = document.createElement('span');
            const className = type
              ? (theme?.codeHighlight?.[type!] ?? null)
              : null;
            if (className) spanNode.classList.add(className);
            spanNode.innerText = part;
            nodes.push(spanNode);
            atLineStart = false;
          }
        }
      } else {
        const { content } = token;
        if (typeof content === 'string') {
          nodes.push(
            ...CodeHighlightShim.getHighlights([content], token.type, theme)
          );
        } else if (Array.isArray(content)) {
          nodes.push(
            ...CodeHighlightShim.getHighlights(content, token.type, theme)
          );
        }
      }
    }
    if (nodes.length === 0) {
      nodes.push(CodeHighlightShim.createEmptyLinePlaceholder());
    }
    return nodes;
  },

  getLineNumbers: (text: string) => {
    let lineCount = 1;
    let lineNumbers = '1\n';
    for (let i = 0; i < text.length; i++) {
      if (text[i] === '\n') {
        lineCount++;
        lineNumbers += lineCount + '\n';
      }
    }
    return lineNumbers;
  },
};

function newStaticRenderingEditor(props: {
  parentEditor?: LexicalEditor;
  theme: EditorThemeClasses;
}): LexicalEditor {
  const editor = createEditor({
    parentEditor: props.parentEditor,
    theme: props.theme,
    namespace: 'static-renderer',
    nodes: StaticRenderNodeTypes,
    onError: console.error,
  });
  return editor;
}

/**
 * Check is a given node format number container the bit flag for a given format type.
 * @param nodeFormat The node format number.
 * @param type The format type to check.
 * @returns True if the node has the format.
 */
function hasFormat(nodeFormat: number, type: TextFormatType): boolean {
  const formatFlag = TEXT_TYPE_TO_FORMAT[type];
  return (nodeFormat & formatFlag) !== 0;
}

/**
 * Get the string class name for a given text node by checking each supported format.
 * @param node The text node.
 * @returns The class name.
 * @TODO: could memoize this to avoid string manip for everytext node class.
 */
function getTextClassName(
  node:
    | TextNode
    | UserMentionNode
    | DocumentMentionNode
    | AgentSessionMentionNode
    | PullRequestMentionNode
    | BookingLinkMentionNode
    | ContactMentionNode
    | DateMentionNode
    | WatermarkNode,
  theme: EditorThemeClasses
): string {
  const base = theme.text?.base ?? '';
  if (!('__format' in node)) {
    return base;
  }

  return TextFormats.reduce((acc, format) => {
    if (hasFormat(node.__format, format)) {
      return `${acc} ${theme.text?.[format]}`;
    }
    return acc;
  }, base);
}

type NodeComponent<T extends LexicalNode = LexicalNode> = {
  node: T;
  theme: EditorThemeClasses;
};

type ElementNodeComponent<T extends ElementNode = ElementNode> = ParentProps &
  NodeComponent<T>;

type StaticRenderOptions = {
  lazy: boolean;
};

type TypedRenderableEntity<T extends LexicalNode> = {
  guard: (node: LexicalNode) => node is T;
  render: (
    props: NodeComponent<T>,
    options: StaticRenderOptions
  ) => JSX.Element;
};

type RenderableEntity = {
  guard: (node: LexicalNode) => boolean;
  render: (props: NodeComponent, options: StaticRenderOptions) => JSX.Element;
};

function eraseRenderableEntity<T extends LexicalNode>(
  entity: TypedRenderableEntity<T>
): RenderableEntity {
  return {
    guard: entity.guard,
    render: (props, options) => {
      if (!entity.guard(props.node)) {
        throw new Error('Static entity renderer received an unsupported node');
      }
      return entity.render({ node: props.node, theme: props.theme }, options);
    },
  };
}

type TypedRenderableElement<T extends ElementNode> = {
  guard: (node: LexicalNode) => node is T;
  render: (
    props: ElementNodeComponent<T>,
    options: StaticRenderOptions
  ) => JSX.Element;
};

type RenderableElement = {
  guard: (node: LexicalNode) => boolean;
  render: (
    props: ElementNodeComponent,
    options: StaticRenderOptions
  ) => JSX.Element;
};

function eraseRenderableElement<T extends ElementNode>(
  element: TypedRenderableElement<T>
): RenderableElement {
  return {
    guard: element.guard,
    render: (props, options) => {
      if (!element.guard(props.node)) {
        throw new Error('Static element renderer received an unsupported node');
      }
      return element.render(
        {
          node: props.node,
          children: props.children,
          theme: props.theme,
        },
        options
      );
    },
  };
}

const Text: TypedRenderableEntity<TextNode> = {
  guard: (node: LexicalNode): node is TextNode =>
    node.__type === 'text' || node.__type === 'unlinked-text',
  render: (props) => {
    return (
      <span class={getTextClassName(props.node, props.theme)}>
        {props.node.__text}
      </span>
    );
  },
};

const LineBreak: TypedRenderableEntity<LineBreakNode> = {
  guard: (node: LexicalNode): node is LineBreakNode =>
    node.__type === 'linebreak',
  render: () => <br />,
};

const UserMention: TypedRenderableEntity<UserMentionNode> = {
  guard: (node: LexicalNode): node is UserMentionNode =>
    node.__type === 'user-mention',
  render: (props) => (
    <span class={getTextClassName(props.node, props.theme)}>
      {UserMentionDecorator({
        ...props.node.exportComponentProps(),
        key: props.node.getKey(),
        theme: props.theme,
      })}
    </span>
  ),
};

const DocumentMention: TypedRenderableEntity<DocumentMentionNode> = {
  guard: (node: LexicalNode): node is DocumentMentionNode =>
    node.__type === 'document-mention',
  render: (props, options) => {
    const componentProps = props.node.exportComponentProps();
    const key = props.node.getKey();
    const mention = () =>
      DocumentMentionDecorator({
        ...componentProps,
        key,
        theme: props.theme,
      });
    const shouldRenderLazy = options.lazy;

    return (
      <span class={getTextClassName(props.node, props.theme)} data-mention>
        {shouldRenderLazy ? (
          <LazyDecorator
            placeholder={
              <DocumentMentionStatic
                {...componentProps}
                key={key}
                theme={props.theme}
              />
            }
            render={mention}
          />
        ) : (
          mention()
        )}
      </span>
    );
  },
};

const AgentSessionMention: TypedRenderableEntity<AgentSessionMentionNode> = {
  guard: (node: LexicalNode): node is AgentSessionMentionNode =>
    node.__type === 'agent-session-mention',
  render: (props) => (
    <span class={getTextClassName(props.node, props.theme)} data-mention>
      <AgentSessionMentionDecorator
        {...props.node.exportComponentProps()}
        key={props.node.getKey()}
        theme={props.theme}
      />
    </span>
  ),
};

const PullRequestMention: TypedRenderableEntity<PullRequestMentionNode> = {
  guard: (node: LexicalNode): node is PullRequestMentionNode =>
    node.__type === 'pr-mention',
  render: (props) => (
    <span class={getTextClassName(props.node, props.theme)} data-mention>
      <PullRequestMentionDecorator
        {...props.node.exportComponentProps()}
        key={props.node.getKey()}
        theme={props.theme}
      />
    </span>
  ),
};

const BookingLinkMention: TypedRenderableEntity<BookingLinkMentionNode> = {
  guard: (node: LexicalNode): node is BookingLinkMentionNode =>
    node.__type === 'booking-link-mention',
  render: (props) => (
    <span class={getTextClassName(props.node, props.theme)}>
      <BookingLinkMentionDecorator
        {...props.node.exportComponentProps()}
        key={props.node.getKey()}
        theme={props.theme}
      />
    </span>
  ),
};

const ThemeMention: TypedRenderableEntity<ThemeMentionNode> = {
  guard: (node: LexicalNode): node is ThemeMentionNode =>
    node.__type === 'theme-mention',
  render: (props) => (
    <span>
      {ThemeMentionDecorator({
        ...props.node.exportComponentProps(),
        key: props.node.getKey(),
        theme: props.theme,
      })}
    </span>
  ),
};

const ConnectApp: TypedRenderableEntity<ConnectAppNode> = {
  guard: (node: LexicalNode): node is ConnectAppNode =>
    node.__type === 'connect-app',
  render: (props) => (
    <span>
      {ConnectAppDecorator({
        ...props.node.exportComponentProps(),
        key: props.node.getKey(),
        theme: props.theme,
      })}
    </span>
  ),
};

const AccountManagerRequest: TypedRenderableEntity<AccountManagerRequestNode> =
  {
    guard: (node: LexicalNode): node is AccountManagerRequestNode =>
      node.__type === 'account-manager-request',
    render: (props) => (
      <span>
        {AccountManagerRequestDecorator({
          ...props.node.exportComponentProps(),
          key: props.node.getKey(),
          theme: props.theme,
        })}
      </span>
    ),
  };

const DatabaseQuery: TypedRenderableEntity<DatabaseQueryNode> = {
  guard: (node: LexicalNode): node is DatabaseQueryNode =>
    node.__type === 'database-query',
  render: (props) => (
    <DatabaseQueryDecorator
      {...props.node.exportComponentProps()}
      key={props.node.getKey()}
      theme={props.theme}
    />
  ),
};

const TagMention: TypedRenderableEntity<TagMentionNode> = {
  guard: (node: LexicalNode): node is TagMentionNode =>
    node.__type === 'tag-mention',
  render: (props) => (
    <span>
      {TagMentionDecorator({
        ...props.node.exportComponentProps(),
        key: props.node.getKey(),
        theme: props.theme,
      })}
    </span>
  ),
};

const Watermark: TypedRenderableEntity<WatermarkNode> = {
  guard: (node: LexicalNode): node is WatermarkNode =>
    node.__type === 'watermark',
  render: (props) => (
    <span class={getTextClassName(props.node, props.theme)}>
      {WatermarkDecorator({
        ...props.node.exportComponentProps(),
        key: props.node.getKey(),
        theme: props.theme,
      })}
    </span>
  ),
};

const ContactMention: TypedRenderableEntity<ContactMentionNode> = {
  guard: (node: LexicalNode): node is ContactMentionNode =>
    node.__type === 'contact-mention',
  render: (props) => (
    <span class={getTextClassName(props.node, props.theme)} data-mention>
      {ContactMentionDecorator({
        ...props.node.exportComponentProps(),
        key: props.node.getKey(),
        theme: props.theme,
      })}
    </span>
  ),
};

const DateMention: TypedRenderableEntity<DateMentionNode> = {
  guard: (node: LexicalNode): node is DateMentionNode =>
    node.__type === 'date-mention',
  render: (props) => (
    <span class={getTextClassName(props.node, props.theme)}>
      {DateMentionDecorator({
        ...props.node.exportComponentProps(),
        key: props.node.getKey(),
        theme: props.theme,
      })}
    </span>
  ),
};

const GroupMention: TypedRenderableEntity<GroupMentionNode> = {
  guard: (node: LexicalNode): node is GroupMentionNode =>
    node.__type === 'group-mention',
  render: (props) => (
    <span>
      {GroupMentionDecorator({
        ...props.node.exportComponentProps(),
        key: props.node.getKey(),
        theme: props.theme,
      })}
    </span>
  ),
};

const Await: TypedRenderableEntity<AwaitNode> = {
  guard: (node: LexicalNode): node is AwaitNode => node.__type === 'await',
  render: (props) => {
    const componentProps = props.node.exportComponentProps();
    return (
      <span>
        {AwaitDecorator({
          awaitId: componentProps.awaitId,
          text: componentProps.text,
          inline: componentProps.inline ?? true,
          key: props.node.getKey(),
          theme: props.theme,
        })}
      </span>
    );
  },
};

const AgentContext: TypedRenderableEntity<AgentContextNode> = {
  guard: (node: LexicalNode): node is AgentContextNode =>
    node.__type === 'agent-context',
  render: (props) => (
    <AgentContextDecorator
      {...props.node.exportComponentProps()}
      key={props.node.getKey()}
      theme={props.theme}
    />
  ),
};

const AgentActivity: TypedRenderableEntity<AgentActivityNode> = {
  guard: (node: LexicalNode): node is AgentActivityNode =>
    node.__type === 'agent-activity',
  render: (props) => (
    <AgentActivityDecorator
      {...props.node.exportComponentProps()}
      key={props.node.getKey()}
      theme={props.theme}
    />
  ),
};

const ReplyTarget: TypedRenderableEntity<ReplyTargetNode> = {
  guard: (node: LexicalNode): node is ReplyTargetNode =>
    node.__type === 'reply-target',
  render: (props) => (
    // `data-reply-target-node` mirrors the editor block wrapper so the shared
    // spacing rule applies in static markdown too.
    <div
      class="max-w-full"
      data-reply-target-node={props.node.__targetMessageId}
    >
      <ReplyTargetDecorator
        {...props.node.exportComponentProps()}
        key={props.node.getKey()}
        theme={props.theme}
      />
    </div>
  ),
};

const CursorSystemNotification: TypedRenderableEntity<CursorSystemNotificationNode> =
  {
    guard: (node: LexicalNode): node is CursorSystemNotificationNode =>
      node.__type === 'system-notification',
    render: (props) => (
      <CursorSystemNotificationDecorator
        {...props.node.exportComponentProps()}
        key={props.node.getKey()}
        theme={props.theme}
      />
    ),
  };

const MagicChip: TypedRenderableEntity<MagicChipNode> = {
  guard: (node: LexicalNode): node is MagicChipNode =>
    node.__type === 'magic-chip',
  render: (props) => (
    <div class="flow-root min-w-0 max-w-full">
      <MagicChipDecorator {...props.node.exportComponentProps()} />
    </div>
  ),
};

const Snapshot: TypedRenderableEntity<SnapshotNode> = {
  guard: (node: LexicalNode): node is SnapshotNode =>
    node.__type === 'snapshot',
  render: (props) => (
    <span>
      {SnapshotDecorator({
        ...props.node.exportComponentProps(),
        key: props.node.getKey(),
        theme: props.theme,
      })}
    </span>
  ),
};

const UnknownMention: TypedRenderableEntity<UnknownMentionNode> = {
  guard: (node: LexicalNode): node is UnknownMentionNode =>
    node.__type === 'unknown-mention',
  render: (props) => (
    <span>
      {UnknownMentionDecorator({
        ...props.node.exportComponentProps(),
        key: props.node.getKey(),
        theme: props.theme,
      })}
    </span>
  ),
};

/** Element types an image sits among inline content in. */
const INLINE_IMAGE_PARENTS = new Set([
  'paragraph',
  'heading',
  'quote',
  'link',
  'autolink',
]);
/** Element types that hold text directly, beside block images too. */
const TEXT_HOLDING_PARENTS = new Set(['listitem', 'details-summary']);
/** A table cell's widest, as its `max-w-87.5` class sets it. */
const TABLE_CELL_MAX_WIDTH_PX = 350;

/** Whether an image renders in its line rather than as a block. */
function isInlineImage(node: ImageNode): boolean {
  const parentType = node.getParent()?.getType();
  if (parentType === undefined) return false;
  if (INLINE_IMAGE_PARENTS.has(parentType)) return true;
  // A list item or summary holds its text directly. Text after an image there
  // makes it mid-sentence; an image that ends the item is a block under it,
  // as list item images import and as editors place them.
  if (!TEXT_HOLDING_PARENTS.has(parentType)) return false;
  return node.getNextSibling()?.isInline() === true;
}

/** The link an image is inside, when the Link renderer draws it as one. */
function isRenderedLink(node: LexicalNode): boolean {
  if (!$isLinkNode(node)) return false;
  if ($isAutoLinkNode(node) && node.getIsUnlinked()) return false;
  return isAllowedLinkUrl(node.getURL());
}

const Image: TypedRenderableEntity<ImageNode> = {
  guard: (node: LexicalNode): node is ImageNode => node.__type === 'image',
  render: (props) => {
    const image = props.node.exportComponentProps();
    // An image GitHub Markdown puts among text, in a link or in a table cell
    // renders in the line; inside a link, a click follows the link. In a
    // cell it is capped to the cell's widest, since a table sized to its
    // content would otherwise grow to the image.
    const inline = isInlineImage(props.node);
    const linked = props.node.getParents().some(isRenderedLink);
    const maxWidth = props.node
      .getParents()
      .some((parent) => parent.getType() === 'tablecell')
      ? TABLE_CELL_MAX_WIDTH_PX
      : undefined;
    const imageSource = useContext(MarkdownImageSourceContext);
    if (!imageSource || image.srcType !== 'url') {
      return ImageDecorator({ ...image, inline, linked, maxWidth });
    }
    // If the surface's own source cannot serve it, the image proxy tries
    // next, then the image stays the link a reader can still follow. Each is
    // built only when needed. In a link it falls back to its alt text, which
    // the link still holds.
    const label = image.alt || image.url;
    const linkTo = () => (
      <LinkWithPreview
        url={image.url}
        class={props.theme.link}
        title={image.url}
      >
        {label}
      </LinkWithPreview>
    );
    const fallback = (): (() => JSX.Element) | undefined => {
      if (linked) return () => <span>{label}</span>;
      if (!isAllowedLinkUrl(image.url)) return undefined;
      if (inline) return linkTo;
      return () => <p class={props.theme.paragraph}>{linkTo()}</p>;
    };
    const link = fallback();
    const source = imageSource(image.url);
    const proxyUrl = displayImageUrl(image.url);
    const shown = { ...image, inline, linked, maxWidth, openOnClick: true };
    return ImageDecorator({
      ...shown,
      source,
      errorFallback:
        source.src === proxyUrl
          ? link
          : () =>
              ImageDecorator({
                ...shown,
                source: { src: proxyUrl, credentials: false },
                errorFallback: link,
              }),
    });
  },
};

const Video: TypedRenderableEntity<VideoNode> = {
  guard: (node: LexicalNode): node is VideoNode => node.__type === 'video',
  render: (props) => VideoDecorator(props.node.exportComponentProps()),
};

const Paragraph: TypedRenderableElement<ParagraphNode> = {
  guard: (node: LexicalNode): node is ParagraphNode =>
    node.__type === 'paragraph',
  render: (props) => (
    <p
      class={props.theme.paragraph}
      style={{ 'text-align': props.node.getFormatType() || undefined }}
    >
      {props.children}
    </p>
  ),
};

const Heading: TypedRenderableElement<HeadingNode> = {
  guard: (node: LexicalNode): node is HeadingNode => node.__type === 'heading',
  render: (props) => {
    const tag = props.node.__tag as HeadingTag;
    return (
      <Dynamic
        component={tag}
        class={props.theme.heading?.[tag]}
        style={{ 'text-align': props.node.getFormatType() || undefined }}
        children={props.children}
      />
    );
  },
};

// Matches ListNode subclasses too: editors save lists as `task-list`.
const List: TypedRenderableElement<ListNode> = {
  guard: (node: LexicalNode): node is ListNode => $isListNode(node),
  render: (props) => {
    const type = props.node.__listType;
    const depth = $getListDepth(props.node);
    const start = props.node.__start;

    if (type === 'bullet') {
      return <ul class={props.theme.list?.ul}>{props.children}</ul>;
    }
    if (type === 'number') {
      return (
        <ol
          class={props.theme.list?.ol + ' static-md'}
          classList={{
            ['depth-' + depth]: true,
          }}
          start={start !== 1 ? start : undefined}
          style={{ 'counter-reset': `static-md-counter-${depth} ${start - 1}` }}
        >
          {props.children}
        </ol>
      );
    }
    if (type === 'check') {
      return (
        <ul class={cn(props.theme.list?.ul, props.theme.list?.checklist)}>
          {props.children}
        </ul>
      );
    }
  },
};

const ListItem: TypedRenderableElement<ListItemNode> = {
  guard: (node: LexicalNode): node is ListItemNode =>
    node.__type === 'listitem',
  render: (props) => {
    const checked = props.node.__checked;

    // Get the parent list node
    const children = props.node.getChildren();
    const nested = children.some($isListNode);

    // Build class names
    const classes = [
      props.theme.list?.listitem,
      checked && props.theme.list?.listitemChecked,
      nested && props.theme.list?.nested?.listitem,
    ]
      .filter(Boolean)
      .join(' ');

    return (
      <li
        class={classes}
        style={{ 'text-align': props.node.getFormatType() || undefined }}
      >
        {props.children}
      </li>
    );
  },
};

const Quote: TypedRenderableElement<QuoteNode> = {
  guard: (node: LexicalNode): node is QuoteNode => node.__type === 'quote',
  render: (props) => (
    <blockquote
      class={props.theme.quote}
      style={{ 'text-align': props.node.getFormatType() || undefined }}
    >
      {props.children}
    </blockquote>
  ),
};

const Callout: TypedRenderableElement<CalloutNode> = {
  guard: (node: LexicalNode): node is CalloutNode => node.__type === 'callout',
  render: (props) => (
    <div class={props.theme.callout} data-tone={props.node.__tone}>
      <span class={CALLOUT_ICON_CLASS}>
        <span class="flex size-6 items-center justify-center">
          <CalloutToneIcon tone={props.node.__tone} />
        </span>
      </span>
      {props.children}
    </div>
  ),
};

/**
 * GitHub's collapsible section, drawn with the native element so it opens
 * and closes without state. The first child is its summary line.
 */
const Details: TypedRenderableElement<DetailsNode> = {
  guard: (node: LexicalNode): node is DetailsNode => node.__type === 'details',
  render: (props) => {
    const [summary, ...body] = [props.children].flat();
    return (
      <details
        class={props.theme.details ?? 'md-toggle'}
        open={props.node.__open}
      >
        {summary}
        {body}
      </details>
    );
  },
};

const DetailsSummary: TypedRenderableElement<DetailsSummaryNode> = {
  guard: (node: LexicalNode): node is DetailsSummaryNode =>
    node.__type === 'details-summary',
  render: (props) => (
    <summary class="md-toggle-summary flex items-center list-none select-none [&::-webkit-details-marker]:hidden">
      <span class={DETAILS_CHEVRON_CLASS} aria-hidden="true">
        <CaretDown class="size-4 text-ink-extra-muted transition-transform duration-150 motion-reduce:transition-none" />
      </span>
      <span>{props.children}</span>
    </summary>
  ),
};

const Code: TypedRenderableElement<CodeNode> = {
  guard: (node: LexicalNode): node is CodeNode => node.__type === 'code',
  render: (props) => {
    let language = props.node.__language ?? DEFAULT_LANGUAGE;
    const text = props.node.getTextContent();

    if (isSupportedLanguage(language)) {
      language = normalizedLanguage(language);
    }

    const tokens = PrismTokenizer.tokenize(text, language);
    const nodes = CodeHighlightShim.getHighlights(
      tokens as Array<Token>,
      null,
      props.theme
    );

    return (
      <StaticCodeContainer
        language={language}
        text={text}
        theme={props.theme}
        tokens={tokens}
        nodes={nodes}
      />
    );
  },
};

/** Whether ```prompt blocks render as runnable prompt cards; email shows them as code. */
const PromptBlocksContext = createContext(true);

function StaticPromptBlock(props: { text: string }) {
  return (
    <Card
      variant="raised"
      depth={2}
      class="my-2 overflow-hidden font-sans"
      data-prompt-block
    >
      <div class="flex h-11 min-w-0 items-center justify-between gap-2 pr-2 pl-1.5">
        <PromptBlockLabel />
        <PromptBlockRun prompt={() => props.text} />
      </div>
      <div class="max-h-80 overflow-y-auto whitespace-pre-wrap wrap-anywhere px-3 pb-3 text-sm leading-6 text-ink">
        {props.text}
      </div>
    </Card>
  );
}

function StaticCodeContainer(props: {
  language: string;
  text: string;
  theme: EditorThemeClasses;
  tokens: any;
  nodes: any;
}) {
  const promptBlocks = useContext(PromptBlocksContext);
  if (promptBlocks && props.language === PROMPT_LANGUAGE) {
    return <StaticPromptBlock text={props.text} />;
  }
  const [isPreviewMode, setIsPreviewMode] = createSignal(false);

  const showPreview = () => {
    return (
      ENABLE_SVG_PREVIEW &&
      props.language.toLowerCase() === 'svg' &&
      isPreviewMode()
    );
  };

  return (
    <div
      class={props.theme.static?.['code-container']}
      classList={{
        'md-static-code-container': true,
      }}
      style={{
        position: 'relative',
        'min-height': showPreview() ? '400px' : 'auto',
      }}
    >
      <StaticCodeBoxAccessory
        language={props.language}
        code={props.text}
        theme={props.theme}
        isPreviewMode={isPreviewMode}
        setIsPreviewMode={setIsPreviewMode}
      />
      <Show when={!showPreview()}>
        <pre
          class={props.theme.static?.['code'] ?? props.theme.code}
          data-gutter={CodeHighlightShim.getLineNumbers(props.text)}
        >
          {props.nodes}
        </pre>
      </Show>
    </div>
  );
}

const HorizontalRule: TypedRenderableEntity<HorizontalRuleNode> = {
  guard: (node: LexicalNode): node is HorizontalRuleNode =>
    node.__type === 'horizontalrule',
  render: (props) => <div class={props.theme.hr} />,
};

const Link: TypedRenderableElement<LinkNode> = {
  guard: (node: LexicalNode): node is LinkNode =>
    node.__type === 'link' || node.__type === 'autolink',
  render: (props) => {
    if ($isAutoLinkNode(props.node) && props.node.getIsUnlinked())
      return props.children;
    // Saved Lexical JSON can hold any URL; one a link may not open stays text.
    if (!isAllowedLinkUrl(props.node.__url)) return props.children;
    return (
      <LinkWithPreview
        url={props.node.__url}
        class={props.theme.link}
        title={props.node.__title ?? props.node.__url}
      >
        {props.children}
      </LinkWithPreview>
    );
  },
};

const Mark: TypedRenderableElement<MarkNode> = {
  guard: (node: LexicalNode): node is MarkNode => node.__type === 'mark',
  render: (props) => <span class={props.theme.mark}>{props.children}</span>,
};

const SearchMatch: TypedRenderableElement<SearchMatchNode> = {
  guard: (node: LexicalNode): node is SearchMatchNode =>
    node.__type === 'search-match',
  render: (props) => (
    <span class={props.theme.searchMatch}>{props.children}</span>
  ),
};

const Equation: TypedRenderableEntity<EquationNode> = {
  guard: (node: LexicalNode): node is EquationNode =>
    node.__type === 'equation',
  render: (props) => (
    <EquationDecorator
      equation={props.node.__equation}
      inline={props.node.__inline}
    />
  ),
};

const DocumentCard: TypedRenderableEntity<DocumentCardNode> = {
  guard: (node: LexicalNode): node is DocumentCardNode =>
    node.__type === 'document-card',
  render: (props) => {
    // A form's card is its body (RFC 03), for every recipient: the forms
    // flag gates authoring only, and the service decides who may respond.
    const isForm = props.node.getBlockName() === 'form';
    // An entity card an agent posts to a channel or DM is always a card.
    const isMessageEntityCard =
      useContext(MarkdownHostContext) === 'channel' &&
      isEntityMessageCard(messageCardRoute(props.node.exportComponentProps()));
    if (ENABLE_STATIC_DOCUMENT_CARDS || isForm || isMessageEntityCard) {
      return DocumentCardDecorator({
        ...props.node.exportComponentProps(),
        key: props.node.getKey(),
        theme: props.theme,
      });
    }
    // TODO (seamus) : temp fix to make existing doc cards in dev look right.
    return (
      <p class="my-1.5">
        {DocumentMentionDecorator({
          ...props.node.exportComponentProps(),
          key: props.node.getKey(),
          theme: props.theme,
        })}
      </p>
    );
  },
};

const Paste: TypedRenderableEntity<PasteNode> = {
  guard: (node: LexicalNode): node is PasteNode => node.__type === 'paste',
  render: (props) =>
    PasteNodeDecorator({
      ...props.node.exportComponentProps(),
      key: props.node.getKey(),
      theme: props.theme,
    }),
};

// Table rendering components for Lexical tables
const Table: TypedRenderableElement<TableNode> = {
  guard: (node: LexicalNode): node is TableNode => node.__type === 'table',
  render: (props) => (
    <div class={cn(props.theme?.static?.['table-container'])}>
      <table
        class={cn(props.theme.table, 'min-w-full table-auto')}
        style="width: max-content;"
      >
        {props.children}
      </table>
    </div>
  ),
};

const TableRow: TypedRenderableElement<TableRowNode> = {
  guard: (node: LexicalNode): node is TableRowNode =>
    node.__type === 'tablerow',
  render: (props) => {
    const isFirstRow = props.node.getIndexWithinParent() === 0;
    const height = props.node.getHeight();
    return (
      <tr
        class={cn(props.theme.tableRow, isFirstRow && 'font-bold')}
        style={height ? { height: `${height}px` } : undefined}
      >
        {props.children}
      </tr>
    );
  },
};

const TableCell: TypedRenderableElement<TableCellNode> = {
  guard: (node: LexicalNode): node is TableCellNode =>
    node.__type === 'tablecell',
  render: (props) => {
    return (
      <Dynamic
        component={'td'}
        class={cn(props.theme.tableCell, 'min-w-25 max-w-87.5')}
        colspan={props.node.__colSpan}
        rowspan={props.node.__rowSpan}
      >
        {props.children}
      </Dynamic>
    );
  },
};

const ClassedBlock: TypedRenderableElement<ClassedBlockNode> = {
  guard: (node: LexicalNode): node is ClassedBlockNode =>
    $isClassedBlockNode(node),
  render: (props) => {
    const tag = props.node.__tag;
    const classes = props.node.__classes.join(' ');
    return (
      <Dynamic
        component={tag}
        class={classes}
        data-classed-block="true"
        {...props.node.__attributes}
      >
        {props.children}
      </Dynamic>
    );
  },
};

// The entities that cannot have children.
const InlineEntities: RenderableEntity[] = [
  eraseRenderableEntity(Text),
  eraseRenderableEntity(LineBreak),
  eraseRenderableEntity(UserMention),
  eraseRenderableEntity(DocumentMention),
  eraseRenderableEntity(AgentSessionMention),
  eraseRenderableEntity(PullRequestMention),
  eraseRenderableEntity(BookingLinkMention),
  eraseRenderableEntity(DocumentCard),
  eraseRenderableEntity(ContactMention),
  eraseRenderableEntity(DateMention),
  eraseRenderableEntity(GroupMention),
  eraseRenderableEntity(Await),
  eraseRenderableEntity(AgentContext),
  eraseRenderableEntity(AgentActivity),
  eraseRenderableEntity(ReplyTarget),
  eraseRenderableEntity(CursorSystemNotification),
  eraseRenderableEntity(MagicChip),
  eraseRenderableEntity(Snapshot),
  eraseRenderableEntity(Image),
  eraseRenderableEntity(Video),
  eraseRenderableEntity(HorizontalRule),
  eraseRenderableEntity(Equation),
  eraseRenderableEntity(ThemeMention),
  eraseRenderableEntity(TagMention),
  eraseRenderableEntity(ConnectApp),
  eraseRenderableEntity(AccountManagerRequest),
  eraseRenderableEntity(DatabaseQuery),
  eraseRenderableEntity(UnknownMention),
  eraseRenderableEntity(Watermark),
  eraseRenderableEntity(Paste),
];

const Elements: RenderableElement[] = [
  eraseRenderableElement(Paragraph),
  eraseRenderableElement(Heading),
  eraseRenderableElement(List),
  eraseRenderableElement(ListItem),
  eraseRenderableElement(Quote),
  eraseRenderableElement(Callout),
  eraseRenderableElement(Details),
  eraseRenderableElement(DetailsSummary),
  eraseRenderableElement(Code),
  eraseRenderableElement(Link),
  eraseRenderableElement(Mark),
  eraseRenderableElement(SearchMatch),
  eraseRenderableElement(Table),
  eraseRenderableElement(TableRow),
  eraseRenderableElement(TableCell),
  eraseRenderableElement(ClassedBlock),
];

function Render(
  props: (NodeComponent | ElementNodeComponent) & StaticRenderOptions
) {
  let entity = InlineEntities.find((entity) => entity.guard(props.node));
  if (entity) {
    return entity.render(
      {
        ...props,
        theme: props.theme,
      },
      { lazy: props.lazy }
    );
  }

  const element = Elements.find((entity) => entity.guard(props.node));

  if (element) {
    let elemNode = props.node as ElementNode;
    return element.render(
      {
        node: elemNode,
        children: MapRender({
          children: elemNode.getChildren(),
          theme: props.theme,
          lazy: props.lazy,
        }),
        theme: props.theme,
      },
      { lazy: props.lazy }
    );
  }

  console.error('Static Markdown: no render found for node', props.node);
  return '';
}

function MapRender(
  props: {
    children: LexicalNode[];
    theme: EditorThemeClasses;
  } & StaticRenderOptions
) {
  return props.children.map((child) => (
    <Render node={child} theme={props.theme} lazy={props.lazy} />
  ));
}

function Document(
  props: {
    rootNode: RootNode;
    theme: EditorThemeClasses;
    rootRef?: (ref: HTMLDivElement) => void;
    singleLine?: boolean;
    inert?: boolean;
    promptBlocks?: boolean;
    /** The whole text a screen reader reads when the rendered tree is a trimmed copy. */
    accessibleText?: string;
  } & StaticRenderOptions
): JSX.Element {
  // Read while the parsed editor state is active, before rendering decorators.
  const accessibleText = props.inert
    ? (props.accessibleText ?? props.rootNode.getTextContent())
    : undefined;
  return (
    <>
      <Show when={props.inert}>
        <span class="sr-only">{accessibleText}</span>
      </Show>
      <div
        class={cn(
          'markdown-content',
          props.theme.root,
          'wrap-break-word max-w-full'
        )}
        ref={props.rootRef}
        inert={props.inert}
      >
        <PromptBlocksContext.Provider value={props.promptBlocks ?? true}>
          <MapRender
            children={props.rootNode.getChildren()}
            theme={props.theme}
            lazy={props.lazy}
          />
        </PromptBlocksContext.Provider>
      </div>
    </>
  );
}

const context = createContext<{
  editor: LexicalEditor | null;
  theme: Accessor<EditorThemeClasses>;
  lazy: Accessor<boolean>;
}>({ editor: null, theme: () => baseTheme, lazy: () => true });

/** Render a saved Lexical tree directly, preserving formats absent from Markdown. */
export function StaticLexical(props: { serializedState: string }) {
  const inherited = useContext(context);
  const editor =
    inherited.editor ?? newStaticRenderingEditor({ theme: inherited.theme() });
  const tree = createMemo(() => {
    const state = editor.parseEditorState(props.serializedState);
    return state.read(() =>
      Document({
        rootNode: $getRoot(),
        theme: inherited.theme(),
        lazy: false,
      })
    );
  });
  return <>{tree()}</>;
}

export function StaticMarkdown(props: {
  markdown: string;
  /**
   * Render in sections so appending text re-renders only the end; for
   * markdown that streams. Read once. Supports `theme`, `target` and `lazy`
   * only.
   */
  sections?: boolean;
  parentEditor?: LexicalEditor;
  theme?: EditorThemeClasses;
  setEditorRef?: (editor: LexicalEditor) => void;
  /* Accessor for the parsed state this instance renders. Unlike setEditorRef
     (which may hand back the shared context editor), the state snapshot is
     always this instance's own parse of its markdown. */
  setStateRef?: (
    state: Accessor<EditorState | null> | undefined,
    key?: string
  ) => void;
  stateRefKey?: string;
  rootRef?: (ref: HTMLDivElement) => void;
  target?: 'internal' | 'external' | 'both';
  singleLine?: boolean;
  /** Half the row's width in characters: start the row near the first search
   * match when the match is further in than the row has room for. */
  matchWindowChars?: number;
  lazy?: boolean;
  /** Disable preview interactions while exposing a plain-text equivalent to assistive technology. */
  inert?: boolean;
  /** Render prompt blocks as runnable cards (default); email bodies show them as code. */
  promptBlocks?: boolean;
}) {
  if (props.sections) {
    return (
      <SectionedStaticMarkdown
        markdown={props.markdown}
        theme={props.theme}
        target={props.target}
        lazy={props.lazy}
      />
    );
  }
  let {
    editor: contextEditor,
    theme: parentTheme,
    lazy: parentLazy,
  } = useContext(context);
  let [editorState, setEditorState] = createSignal<EditorState | null>(null);
  createEffect(() => {
    const setStateRef = props.setStateRef;
    const key = props.stateRefKey;
    if (!setStateRef) return;
    setStateRef(editorState, key);
    onCleanup(() => setStateRef(undefined, key));
  });

  if (contextEditor === null) {
    console.warn(
      'Calling StaticMarkdown outside of StaticMarkdownContext will create a new LexicalEditor for each StaticMarkdown instance. This might not be what you want.'
    );
  }

  const mergedTheme = () => {
    if (!props.theme) return parentTheme();
    return createTheme(props.theme ?? {}, parentTheme());
  };

  const lazy = () => props.lazy ?? parentLazy();

  const currentEditor = createMemo(() => {
    if (contextEditor) {
      if (props.setEditorRef) props.setEditorRef(contextEditor);
      return contextEditor;
    } else {
      const editor = newStaticRenderingEditor({ theme: mergedTheme() });
      if (props.setEditorRef) props.setEditorRef(editor);
      return editor;
    }
  });

  createEffect(() => {
    const editor = currentEditor();
    if (!editor) {
      setEditorState(null);
      return;
    }

    setEditorStateFromMarkdown(editor, props.markdown, props.target);
    if (props.singleLine) {
      forceSingleLine(editor);
    }
    setEditorState(editor.getEditorState());
  });

  // TODO: Move citations to bulk query when built in backend
  createEffect(() => {
    const editor = currentEditor();
    const markdown = props.markdown;
    const target = props.target;
    const singleLine = props.singleLine;
    // Without citations the replacement is identical; re-rendering it would
    // parse the markdown again and rebuild the same DOM.
    if (!markdown.includes('[[')) return;

    // A newer render owns the editor state; drop this lookup's late result.
    let current = true;
    onCleanup(() => {
      current = false;
    });

    // Handle citations without affecting mentions
    const renderCitations = async () => {
      try {
        const content = await replaceCitations(markdown);
        if (!current || content === markdown) return;
        setEditorStateFromMarkdown(editor, content, target);
        if (singleLine) {
          forceSingleLine(editor);
        }
        setEditorState(editor.getEditorState());
      } catch (error) {
        console.error('Failed to resolve markdown citations', error);
      }
    };
    fireAndForget(renderCitations(), 'static-markdown');
  });

  const shownState = createMemo(() => {
    const state = editorState();
    const chars = props.matchWindowChars;
    if (!state || chars === undefined) return state;
    return windowToFirstSearchMatch(currentEditor(), state, chars);
  });

  const domTree = createMemo(() => {
    const shown = shownState();
    const parsed = editorState();
    const accessibleText =
      props.inert && shown !== parsed
        ? parsed?.read(() => $getRoot().getTextContent())
        : undefined;
    return shown?.read(() => {
      return Document({
        rootNode: $getRoot(),
        theme: mergedTheme(),
        lazy: lazy(),
        rootRef: props.rootRef,
        inert: props.inert,
        promptBlocks: props.promptBlocks,
        accessibleText,
      });
    });
  });

  return <>{domTree()}</>;
}

/**
 * {@link StaticMarkdown} with `sections`: the markdown is parsed and rendered
 * in sections ({@link splitMarkdownSections}) keyed by their source, all
 * inside one root, so text that grows at its end, such as an agent's streamed
 * reply, re-parses and re-renders only its last section. Rendered whole, every
 * run of a long streamed reply rebuilt its entire DOM and re-highlighted every
 * code block: a few hundred milliseconds of main thread per run that blocked
 * typing anywhere in the app. Renders the same DOM as the whole document.
 */
function SectionedStaticMarkdown(props: {
  markdown: string;
  theme?: EditorThemeClasses;
  target?: 'internal' | 'external' | 'both';
  lazy?: boolean;
}) {
  const {
    editor: contextEditor,
    theme: parentTheme,
    lazy: parentLazy,
  } = useContext(context);
  const mergedTheme = createMemo(() =>
    props.theme ? createTheme(props.theme, parentTheme()) : parentTheme()
  );
  const editor = createMemo(
    () => contextEditor ?? newStaticRenderingEditor({ theme: mergedTheme() })
  );
  const sections = createMemo(() => splitMarkdownSections(props.markdown));

  return (
    <div
      class={cn(
        'markdown-content',
        mergedTheme().root,
        'wrap-break-word max-w-full'
      )}
    >
      <PromptBlocksContext.Provider value={true}>
        <For each={sections()}>
          {(section) => (
            <MarkdownSection
              markdown={section}
              editor={editor()}
              theme={mergedTheme()}
              target={props.target}
              lazy={props.lazy ?? parentLazy()}
            />
          )}
        </For>
      </PromptBlocksContext.Provider>
    </div>
  );
}

/** One section's top-level blocks, parsed once and kept while it is unchanged. */
function MarkdownSection(props: {
  markdown: string;
  editor: LexicalEditor;
  theme: EditorThemeClasses;
  target?: 'internal' | 'external' | 'both';
  lazy: boolean;
}) {
  const parse = (markdown: string) => {
    setEditorStateFromMarkdown(props.editor, markdown, props.target);
    return props.editor.getEditorState();
  };
  const [state, setState] = createSignal(parse(props.markdown));

  // Citations resolve as they do in StaticMarkdown, for this section alone.
  createEffect(() => {
    const markdown = props.markdown;
    if (!markdown.includes('[[')) return;
    let current = true;
    onCleanup(() => {
      current = false;
    });
    const renderCitations = async () => {
      try {
        const content = await replaceCitations(markdown);
        if (!current || content === markdown) return;
        setState(parse(content));
      } catch (error) {
        console.error('Failed to resolve markdown citations', error);
      }
    };
    fireAndForget(renderCitations(), 'static-markdown');
  });

  return (
    <>
      {state().read(() =>
        MapRender({
          children: $getRoot().getChildren(),
          theme: props.theme,
          lazy: props.lazy,
        })
      )}
    </>
  );
}

export function StaticMarkdownContext(props: {
  children: JSX.Element;
  theme?: EditorThemeClasses;
  lazy?: boolean;
  /** The surface outside any block, e.g. a channel in the channels shell. */
  host?: BlockName;
}) {
  const mergedTheme = () => {
    if (!props.theme) return baseTheme;
    return createTheme(props.theme, baseTheme, { join: true });
  };

  const editor = createMemo(() =>
    newStaticRenderingEditor({ theme: mergedTheme() })
  );

  return (
    <context.Provider
      value={{
        editor: editor(),
        theme: mergedTheme,
        lazy: () => props.lazy ?? true,
      }}
    >
      <MarkdownHostContext.Provider value={props.host}>
        {props.children}
      </MarkdownHostContext.Provider>
    </context.Provider>
  );
}
