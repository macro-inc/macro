import type { ComposeTaskSuccess } from '@app/features/task-composer/core/types';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { toast } from '@core/component/Toast/Toast';
import { TOKENS } from '@core/hotkey/tokens';
import { trackMention } from '@core/signal/mention';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import CaretRight from '@icon/system/regular/caret-right.svg';
import CheckSquare from '@icon/system/regular/check-square.svg';
import CodeBlock from '@icon/system/regular/code-block.svg';
import DatabaseIcon from '@icon/system/regular/database.svg';
import FileText from '@icon/system/regular/file-text.svg';
import VideoIcon from '@icon/system/regular/file-video.svg';
import MathIcon from '@icon/system/regular/function.svg';
import TableIcon from '@icon/system/regular/grid-four.svg';
import ImageIcon from '@icon/system/regular/image.svg';
import Info from '@icon/system/regular/info.svg';
import LightningIcon from '@icon/system/regular/lightning.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import ListBullets from '@icon/system/regular/list-bullets.svg';
import ListChecks from '@icon/system/regular/list-checks.svg';
import ListNumbers from '@icon/system/regular/list-numbers.svg';
import Minus from '@icon/system/regular/minus.svg';
import Quote from '@icon/system/regular/quotes.svg';
import TerminalIcon from '@icon/system/regular/terminal.svg';
import TextH4 from '@icon/system/regular/text-h-four.svg';
import TextH1 from '@icon/system/regular/text-h-one.svg';
import TextH3 from '@icon/system/regular/text-h-three.svg';
import TextH2 from '@icon/system/regular/text-h-two.svg';
import TextT from '@icon/system/regular/text-t.svg';
import { LinkNode } from '@lexical/link';
import { ListNode } from '@lexical/list';
import { HeadingNode, QuoteNode } from '@lexical/rich-text';
import { INSERT_TABLE_COMMAND, TableNode } from '@lexical/table';
import {
  $createAwaitNode,
  $createDatabaseQueryNode,
  $createDocumentMentionNode,
  $isAwaitNode,
  AwaitNode,
  CalloutNode,
  CustomCodeNode,
  DatabaseQueryNode,
  DateMentionNode,
  DetailsNode,
  DocumentCardNode,
  DocumentMentionNode,
  EquationNode,
  HorizontalRuleNode,
  ImageNode,
  VideoNode,
} from '@macro-inc/lexical-core';
import { Telemetry } from '@macro-inc/observability';
import GifIcon from '@phosphor/gif.svg';
import { endOfDay } from 'date-fns';
import type { LexicalEditor, NodeKey } from 'lexical';
import { $getNodeByKey, $insertNodes } from 'lexical';
import { nanoid } from 'nanoid';
import { openDatePickerOnMount } from '../../component/decorator/date-picker-open';
import { openDraftQuestionOnMount } from '../../component/decorator/draft-question-open';
import { INSERT_HORIZONTAL_RULE_COMMAND } from '..';
import {
  INSERT_AWAIT_NODE_COMMAND,
  REPLACE_AWAIT_NODE_COMMAND,
} from '../await';
import { $setSelectionToPromptBlock } from '../code/prompt-blocks';
import { TRY_INSERT_GIF_COMMAND } from '../gif';
import { TRY_INSERT_EQUATION_COMMAND } from '../katex';
import { TRY_INSERT_LINK_COMMAND } from '../links';
import { TRY_INSERT_MEDIA_UPLOAD_COMMAND } from '../media';
import {
  $insertDateMention,
  INSERT_DOCUMENT_MENTION_COMMAND,
} from '../mentions/mentionsPlugin';
import { NODE_TRANSFORM } from '../node-transform';
import { TRY_INSERT_TABLE_PICKER_COMMAND } from '../tables';
import { TRY_INSERT_DATABASE_PICKER_COMMAND } from './database-picker';
import { type Action, ActionCategory, type ActionContext } from './types';

async function trackSlashCreatedMention(
  context: ActionContext | undefined,
  documentId: string
) {
  if (
    !context?.sourceDocumentId ||
    context.disableMentionTracking ||
    context.sourceBlockName === 'channel' ||
    context.sourceBlockName === 'chat'
  ) {
    return undefined;
  }

  return await trackMention(context.sourceDocumentId, 'document', documentId);
}

function openCreationComposer(
  editor: LexicalEditor,
  context: ActionContext | undefined,
  kind: 'task' | 'document'
) {
  const splitManager = globalSplitManager();
  if (!splitManager) return;
  const awaitId = nanoid(21);
  let placeholderInserted = false;
  splitManager.createPopoverSplit({
    content: {
      type: 'component',
      id: kind === 'task' ? 'task-compose' : 'document-compose',
      params: {
        onCreateStart: ({ title }: { title: string }) => {
          const handled = editor.dispatchCommand(INSERT_AWAIT_NODE_COMMAND, {
            awaitId,
            text: `Creating ${title}`,
          });
          placeholderInserted = handled;
        },
        onCreateFailure: () => {
          if (!placeholderInserted) return;
          editor.dispatchCommand(REPLACE_AWAIT_NODE_COMMAND, { awaitId });
          placeholderInserted = false;
        },
        onSuccess: async (result: ComposeTaskSuccess) => {
          const mentionUuid = await trackSlashCreatedMention(
            context,
            result.documentId
          );
          if (placeholderInserted) {
            editor.dispatchCommand(REPLACE_AWAIT_NODE_COMMAND, {
              awaitId,
              $createReplacement: () =>
                $createDocumentMentionNode({
                  documentId: result.documentId,
                  documentName: result.title,
                  blockName: kind === 'task' ? 'task' : 'md',
                  createdAt: Date.now(),
                  mentionUuid,
                }),
            });
            placeholderInserted = false;
            return;
          }
          editor.dispatchCommand(INSERT_DOCUMENT_MENTION_COMMAND, {
            documentId: result.documentId,
            documentName: result.title,
            blockName: kind === 'task' ? 'task' : 'md',
            mentionUuid,
          });
        },
      },
    },
  });
}

export const ACTIONS: Action[] = [
  {
    id: 'paragraph',
    hotkey: TOKENS.md.paragraph,
    get name() {
      return t('slashMenu.paragraph');
    },
    keywords: ['paragraph', 'text', 'none', 'normal'],
    category: ActionCategory.TEXT,
    icon: TextT,
    action: (editor: LexicalEditor) => {
      editor.dispatchCommand(NODE_TRANSFORM, 'paragraph');
    },
  },
  {
    id: 'heading1',
    hotkey: TOKENS.md.heading1,
    get name() {
      return t('slashMenu.heading1');
    },
    keywords: ['h1', 'title', 'large', 'header'],
    category: ActionCategory.TEXT,
    icon: TextH1,
    shortcut: '#',
    action: (editor: LexicalEditor) => {
      editor.dispatchCommand(NODE_TRANSFORM, 'heading1');
    },
    dependencies: [HeadingNode],
  },
  {
    id: 'heading2',
    hotkey: TOKENS.md.heading2,
    get name() {
      return t('slashMenu.heading2');
    },
    keywords: ['h2', 'title', 'medium', 'header'],
    category: ActionCategory.TEXT,
    icon: TextH2,
    shortcut: '##',
    action: (editor: LexicalEditor) => {
      editor.dispatchCommand(NODE_TRANSFORM, 'heading2');
    },
    dependencies: [HeadingNode],
  },
  {
    id: 'heading3',
    hotkey: TOKENS.md.heading3,
    get name() {
      return t('slashMenu.heading3');
    },
    keywords: ['h3', 'title', 'medium', 'header'],
    category: ActionCategory.TEXT,
    icon: TextH3,
    shortcut: '###',
    action: (editor: LexicalEditor) => {
      editor.dispatchCommand(NODE_TRANSFORM, 'heading3');
    },
    dependencies: [HeadingNode],
  },
  {
    id: 'heading4',
    get name() {
      return t('slashMenu.heading4');
    },
    keywords: ['h4', 'title', 'small', 'header'],
    category: ActionCategory.TEXT,
    icon: TextH4,
    shortcut: '####',
    action: (editor: LexicalEditor) => {
      editor.dispatchCommand(NODE_TRANSFORM, 'heading4');
    },
    dependencies: [HeadingNode],
  },
  {
    id: 'quote',
    hotkey: TOKENS.md.quote,
    get name() {
      return t('slashMenu.quote');
    },
    keywords: ['quote'],
    category: ActionCategory.TEXT,
    icon: Quote,
    shortcut: '>',
    action: (editor: LexicalEditor) => {
      editor.dispatchCommand(NODE_TRANSFORM, 'quote');
    },
    dependencies: [QuoteNode],
  },
  {
    id: 'callout',
    get name() {
      return t('slashMenu.callout');
    },
    keywords: ['callout', 'note', 'info', 'warning', 'tip', 'alert'],
    category: ActionCategory.TEXT,
    icon: Info,
    action: (editor: LexicalEditor) => {
      editor.dispatchCommand(NODE_TRANSFORM, 'callout');
    },
    dependencies: [CalloutNode],
  },
  {
    id: 'code',
    hotkey: TOKENS.md.codeBlock,
    get name() {
      return t('slashMenu.code');
    },
    keywords: ['code', 'pre', 'programming'],
    category: ActionCategory.TEXT,
    icon: CodeBlock,
    shortcut: '```',
    action: (editor: LexicalEditor) => {
      editor.dispatchCommand(NODE_TRANSFORM, 'code');
    },
    dependencies: [CustomCodeNode],
  },
  {
    id: 'hr',
    hotkey: TOKENS.md.divider,
    get name() {
      return t('slashMenu.divider');
    },
    keywords: ['hr', 'horizontal', 'line', 'divider'],
    icon: Minus,
    shortcut: '---',
    category: ActionCategory.TEXT,
    action: (editor: LexicalEditor) => {
      editor.dispatchCommand(INSERT_HORIZONTAL_RULE_COMMAND, undefined);
    },
    dependencies: [HorizontalRuleNode],
  },
  {
    id: 'latex',
    hotkey: TOKENS.md.math,
    get name() {
      return t('slashMenu.math');
    },
    keywords: ['math', 'latex', 'equation'],
    icon: MathIcon,
    category: ActionCategory.TEXT,
    action: (editor: LexicalEditor) => {
      queueMicrotask(() => {
        editor.dispatchCommand(TRY_INSERT_EQUATION_COMMAND, undefined);
      });
    },
    dependencies: [EquationNode],
  },
  {
    id: 'list-bullet',
    hotkey: TOKENS.md.bulletList,
    get name() {
      return t('slashMenu.bulletList');
    },
    keywords: ['bullet', 'list', 'unordered'],
    category: ActionCategory.LISTS,
    icon: ListBullets,
    shortcut: '-',
    action: (editor: LexicalEditor) => {
      editor.dispatchCommand(NODE_TRANSFORM, 'list-bullet');
    },
    dependencies: [ListNode],
  },
  {
    id: 'list-number',
    hotkey: TOKENS.md.numberedList,
    get name() {
      return t('slashMenu.numberedList');
    },
    keywords: ['numbered', 'list', 'ordered'],
    category: ActionCategory.LISTS,
    icon: ListNumbers,
    shortcut: '1.',
    action: (editor: LexicalEditor) => {
      editor.dispatchCommand(NODE_TRANSFORM, 'list-number');
    },
    dependencies: [ListNode],
  },
  {
    id: 'list-check',
    hotkey: TOKENS.md.checklist,
    get name() {
      return t('slashMenu.checklist');
    },
    keywords: ['checklist', 'list', 'checked'],
    category: ActionCategory.LISTS,
    icon: ListChecks,
    shortcut: '[]',
    action: (editor: LexicalEditor) => {
      editor.dispatchCommand(NODE_TRANSFORM, 'list-check');
    },
    dependencies: [ListNode],
  },
  {
    id: 'toggle',
    get name() {
      return t('slashMenu.toggle');
    },
    keywords: ['toggle', 'collapse', 'details', 'expand', 'fold'],
    category: ActionCategory.LISTS,
    icon: CaretRight,
    shortcut: '>>',
    action: (editor: LexicalEditor) => {
      editor.dispatchCommand(NODE_TRANSFORM, 'toggle');
    },
    dependencies: [DetailsNode],
  },
  {
    id: 'image',
    hotkey: TOKENS.md.image,
    get name() {
      return t('slashMenu.image');
    },
    keywords: ['picture', 'photo', 'img', 'upload'],
    category: ActionCategory.MEDIA,
    icon: ImageIcon,
    action: (editor: LexicalEditor) => {
      queueMicrotask(() => {
        editor.dispatchCommand(TRY_INSERT_MEDIA_UPLOAD_COMMAND, 'all');
      });
    },
    dependencies: [ImageNode, VideoNode],
  },
  {
    id: 'gif',
    get name() {
      return t('slashMenu.gif');
    },
    keywords: ['gif', 'giphy', 'tenor', 'animated', 'meme', 'reaction'],
    category: ActionCategory.MEDIA,
    icon: GifIcon,
    action: (editor: LexicalEditor) => {
      queueMicrotask(() => {
        editor.dispatchCommand(TRY_INSERT_GIF_COMMAND, undefined);
      });
    },
    dependencies: [ImageNode],
  },
  {
    id: 'video',
    hotkey: TOKENS.md.video,
    get name() {
      return t('slashMenu.video');
    },
    keywords: ['video', 'movie', 'film', 'upload'],
    category: ActionCategory.MEDIA,
    icon: VideoIcon,
    action: (editor: LexicalEditor) => {
      queueMicrotask(() => {
        editor.dispatchCommand(TRY_INSERT_MEDIA_UPLOAD_COMMAND, 'all');
      });
    },
    dependencies: [ImageNode, VideoNode],
  },
  {
    id: 'link',
    hotkey: TOKENS.md.link,
    get name() {
      return t('slashMenu.link');
    },
    keywords: ['link', 'url'],
    icon: LinkIcon,
    category: ActionCategory.MEDIA,
    action: (editor: LexicalEditor) => {
      queueMicrotask(() => {
        editor.dispatchCommand(TRY_INSERT_LINK_COMMAND, undefined);
      });
    },
    dependencies: [LinkNode],
  },
  {
    id: 'task',
    get name() {
      return t('slashMenu.task');
    },
    keywords: ['task', 'todo', 'create'],
    category: ActionCategory.MACRO,
    icon: CheckSquare,
    action: (editor, context) => openCreationComposer(editor, context, 'task'),
    dependencies: [DocumentMentionNode, AwaitNode],
  },
  {
    id: 'document',
    get name() {
      return t('slashMenu.document');
    },
    keywords: ['document', 'doc', 'markdown', 'create'],
    category: ActionCategory.MACRO,
    icon: FileText,
    action: (editor, context) =>
      openCreationComposer(editor, context, 'document'),
    dependencies: [DocumentMentionNode, AwaitNode],
  },
  {
    id: 'prompt',
    get name() {
      return t('slashMenu.prompt');
    },
    keywords: ['prompt', 'ai', 'agent', 'run', 'executable'],
    category: ActionCategory.MACRO,
    icon: TerminalIcon,
    action: (editor: LexicalEditor) => {
      editor.update($setSelectionToPromptBlock);
    },
    dependencies: [CustomCodeNode],
  },
  {
    id: 'date',
    get name() {
      return t('slashMenu.date');
    },
    keywords: ['date', 'today', 'day', 'due', 'calendar'],
    category: ActionCategory.MACRO,
    icon: CalendarIcon,
    shortcut: '@today',
    // The same mention the @ menu's Today inserts, with its picker open.
    action: (editor: LexicalEditor) => {
      editor.update(() => {
        const mention = $insertDateMention({
          date: endOfDay(new Date()).toISOString(),
          displayFormat: 'Today',
        });
        openDatePickerOnMount(editor, mention.getKey());
      });
    },
    dependencies: [DateMentionNode],
  },
  {
    id: 'table',
    hotkey: TOKENS.md.table,
    get name() {
      return t('slashMenu.table');
    },
    keywords: ['table', 'grid'],
    icon: TableIcon,
    category: ActionCategory.DATA,
    action: (editor: LexicalEditor) => {
      queueMicrotask(() => {
        const pickerOpened = editor.dispatchCommand(
          TRY_INSERT_TABLE_PICKER_COMMAND,
          undefined
        );
        if (!pickerOpened) {
          editor.dispatchCommand(INSERT_TABLE_COMMAND, {
            columns: '3',
            rows: '3',
            includeHeaders: { rows: true, columns: false },
          });
        }
      });
    },
    dependencies: [TableNode],
  },
  {
    id: 'database',
    get name() {
      return t('slashMenu.database');
    },
    keywords: ['database', 'new database', 'editable', 'records'],
    category: ActionCategory.DATA,
    icon: DatabaseIcon,
    dependencies: [AwaitNode, DocumentMentionNode, DocumentCardNode],
    action: (editor, context) => {
      queueMicrotask(async () => {
        let placeholderKey: NodeKey | undefined;
        try {
          if (!editor.isEditable()) return;
          // A mounted picker lets the person choose before anything is created.
          if (
            editor.dispatchCommand(TRY_INSERT_DATABASE_PICKER_COMMAND, context)
          )
            return;
          // Anchor and show feedback before the creation module downloads.
          editor.update(
            () => {
              const placeholder = $createAwaitNode({
                awaitId: nanoid(),
                text: 'Creating database…',
              });
              $insertNodes([placeholder]);
              placeholderKey = placeholder.getKey();
            },
            { discrete: true }
          );
          const { insertNewDatabase } = await import('./insert-database');
          await insertNewDatabase(editor, context, placeholderKey);
        } catch (error: unknown) {
          editor.update(() => {
            const placeholder = placeholderKey
              ? $getNodeByKey(placeholderKey)
              : null;
            if ($isAwaitNode(placeholder)) placeholder.remove();
          });
          Telemetry.error('database.insert.failed', { error: String(error) });
          toast.failure('The database could not be inserted. Try again.');
        }
      });
    },
  },
  {
    id: 'database-query',
    get name() {
      return t('slashMenu.query');
    },
    keywords: ['query', 'query-database', 'ask', 'live', 'answer', 'sql'],
    category: ActionCategory.DATA,
    icon: LightningIcon,
    dependencies: [DatabaseQueryNode],
    action: (editor) => {
      queueMicrotask(() =>
        editor.update(() => {
          const question = $createDatabaseQueryNode({
            queryId: '',
            prompt: '',
            displayMode: 'scalar',
          });
          $insertNodes([question]);
          openDraftQuestionOnMount(editor, question.getKey());
        })
      );
    },
  },
];
