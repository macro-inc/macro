import {
  $convertFromMarkdownString,
  $convertToMarkdownString,
  type MultilineElementTransformer,
  type Transformer,
} from '@lexical/markdown';
import { $getEditor } from 'lexical';
import {
  $createCalloutNode,
  $isCalloutNode,
  $normalizeCalloutChildren,
  CalloutNode,
  type CalloutTone,
} from '../nodes/CalloutNode';
import { $editorTransformers } from './editorTransformers';

/** A GitHub alert's first line, such as `> [!NOTE]`. */
const REG_EXP_ALERT_START =
  /^ {0,3}>[ \t]?\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\][ \t]*$/i;
const REG_EXP_QUOTE_LINE = /^ {0,3}>[ \t]?/;

const TONE_BY_ALERT: Record<string, CalloutTone> = {
  NOTE: 'info',
  IMPORTANT: 'info',
  TIP: 'success',
  WARNING: 'warning',
  CAUTION: 'warning',
};

const ALERT_BY_TONE: Record<CalloutTone, string> = {
  info: 'NOTE',
  warning: 'WARNING',
  success: 'TIP',
};

/**
 * A {@link CalloutNode} as a GitHub alert (`> [!NOTE]`, `> [!WARNING]`,
 * `> [!TIP]`). Its body is Markdown, imported and exported with the same
 * transformers as the surrounding text, less this one: callouts don't nest.
 *
 * Callers that don't register the callout node read the alert as a quote.
 */
export function createCalloutTransformer(
  transformers: () => Transformer[]
): MultilineElementTransformer {
  const transformer: MultilineElementTransformer = {
    dependencies: [CalloutNode],
    type: 'multiline-element',
    regExpStart: REG_EXP_ALERT_START,
    handleImportAfterStartMatch: ({
      lines,
      rootNode,
      startLineIndex,
      startMatch,
    }) => {
      if (!$getEditor().hasNode(CalloutNode)) return null;
      const body: string[] = [];
      let endLineIndex = startLineIndex;
      for (let index = startLineIndex + 1; index < lines.length; index++) {
        const line = lines[index];
        const quote = line.match(REG_EXP_QUOTE_LINE);
        if (!quote) break;
        body.push(line.slice(quote[0].length));
        endLineIndex = index;
      }
      const tone = TONE_BY_ALERT[startMatch[1].toUpperCase()] ?? 'info';
      const callout = $createCalloutNode(tone);
      const bodyMarkdown = body.join('\n').trim();
      rootNode.append(callout);
      if (bodyMarkdown) {
        $convertFromMarkdownString(
          bodyMarkdown,
          $bodyTransformers(transformers(), transformer),
          callout
        );
      }
      $normalizeCalloutChildren(callout);
      return [true, endLineIndex];
    },
    replace: () => false,
    export: (node) => {
      if (!$isCalloutNode(node)) return null;
      // Export can run on a bare EditorState read, with no active editor to
      // filter by; transformers for unregistered nodes never match anyway.
      const body = $convertToMarkdownString(
        transformers().filter((t) => t !== transformer),
        node
      ).trim();
      const lines = body ? body.split('\n') : [];
      const quoted = lines.map((line) => (line ? `> ${line}` : '>'));
      return [`> [!${ALERT_BY_TONE[node.getTone()]}]`, ...quoted].join('\n');
    },
  };
  return transformer;
}

function $bodyTransformers(
  transformers: Transformer[],
  callout: Transformer
): Transformer[] {
  return $editorTransformers(transformers).filter((t) => t !== callout);
}
