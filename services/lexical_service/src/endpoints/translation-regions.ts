import {
  type HtmlTree,
  isHidden,
  isQuoteContainer,
  isSignature,
  outlookHistoryIndex,
  signatureDelimiterIndex,
} from '@macro-inc/email-renderer';
import { OpenAPIRoute } from 'chanfana';
import type { Context } from 'hono';
import { parseHTML } from 'linkedom';
import { z } from 'zod';
import { handleEndpointError } from '../lib/error-handler';
import { standardErrorResponses } from '../lib/schemas';

const ELEMENT_NODE = 1;
const TEXT_NODE = 3;
const HIDDEN_SELECTOR =
  'script,style,svg,math,textarea,template,[aria-hidden="true"]';
/** A document starts with a doctype, html or body tag; anything else is a fragment. */
const FULL_DOCUMENT =
  /^\s*(?:<!doctype[^>]*>\s*)?(?:<html[\s>][\s\S]*?)?<body[\s>]/i;
const HAS_HTML_TAG = /^\s*(?:<!doctype[^>]*>\s*)?<html[\s>]/i;
/**
 * Elements a parser only accepts inside a table. A placeholder element in
 * their place would be moved out of the table, so they keep their tag, lose
 * their children and carry the region number as `x-p` instead.
 */
const TABLE_PARTS = new Set([
  'caption',
  'col',
  'colgroup',
  'tbody',
  'td',
  'tfoot',
  'th',
  'thead',
  'tr',
]);
/**
 * Form controls whose children a parser drops or rewrites; translation keeps
 * them whole, so nothing inside becomes a region.
 */
const OPAQUE_CONTROLS = new Set(['select', 'datalist', 'optgroup']);
/** Parents whose text and comments a parser moves out of the table. */
const TABLE_PARENTS = new Set([
  'colgroup',
  'table',
  'tbody',
  'tfoot',
  'thead',
  'tr',
]);

const tree: HtmlTree<Node> = {
  children: (node) => node.childNodes,
  tag: (node) =>
    node.nodeType === ELEMENT_NODE
      ? (node as Element).tagName.toLowerCase()
      : undefined,
  text: (node) =>
    node.nodeType === TEXT_NODE ? (node.textContent ?? '') : undefined,
  attr: (node, name) =>
    node.nodeType === ELEMENT_NODE
      ? (node as Element).getAttribute(name)
      : undefined,
};

/** Signature, quoted history or hidden content, judged on the node alone. */
function isProtected(node: Node): boolean {
  if (node.nodeType !== ELEMENT_NODE) return false;
  return (
    isSignature(tree, node) ||
    isQuoteContainer(tree, node, false) ||
    isHidden(tree, node) ||
    (node as Element).matches(HIDDEN_SELECTOR)
  );
}

/**
 * The body to walk. linkedom only parses a full document correctly: given a
 * fragment it makes the first element the document element. So a fragment is
 * wrapped in an empty document's body, and a document with a body tag but no
 * html tag is wrapped in one.
 */
function parseBody(html: string): HTMLElement {
  if (!FULL_DOCUMENT.test(html))
    return parseHTML(
      `<!doctype html><html><head></head><body>${html}</body></html>`
    ).document.body;
  return parseHTML(HAS_HTML_TAG.test(html) ? html : `<html>${html}</html>`)
    .document.body;
}

/** Index of the first child starting a `--` signature or Outlook history run. */
function runStart(parent: Node): number {
  const starts = [
    signatureDelimiterIndex(tree, parent),
    outlookHistoryIndex(tree, parent),
  ].filter((index) => index >= 0);
  return starts.length ? Math.min(...starts) : -1;
}

export type TranslationRegions = {
  /**
   * The body with each protected node replaced by `<x p="N"></x>`, or, for
   * table parts (`tr`, `td`, ...), emptied to `<tr x-p="N"></tr>`.
   */
  html: string;
  /** `regions[N]` is the serialization of the node placeholder N replaced. */
  regions: string[];
};

/**
 * Replaces the parts of an email that must never be translated or sent to a
 * model (signatures, quoted history, hidden content) with numbered
 * placeholders, in document order, without descending into them. A node after
 * a `--` delimiter or an Outlook reply header is protected along with it,
 * whatever its type. The placeholder always has an explicit close tag: an
 * HTML parser reads `<x p="0"/>` as an open tag that swallows its siblings.
 */
export function protectTranslationRegions(html: string): TranslationRegions {
  const body = parseBody(html);
  // linkedom splits text at every character reference; merge it back so a
  // text node is all of its text and `a &amp; --` is not read as a delimiter.
  body.normalize();
  const document = body.ownerDocument;
  const regions: string[] = [];
  const visit = (parent: Node) => {
    const start = runStart(parent);
    const inTable = TABLE_PARENTS.has(tree.tag(parent) ?? '');
    Array.from(parent.childNodes).forEach((child, index) => {
      if ((start >= 0 && index >= start) || isProtected(child)) {
        const tag = tree.tag(child);
        // Text or comments directly in table structure render nowhere useful
        // and a placeholder there would move: leave them.
        if (inTable && tag === undefined) return;
        const region = String(regions.length);
        // linkedom serializes a text node as its HTML-escaped text, the same
        // escaping it uses for the text in the returned body.
        regions.push(tag ? (child as Element).outerHTML : String(child));
        if (tag && TABLE_PARTS.has(tag)) {
          const element = child as Element;
          for (const name of element.getAttributeNames())
            element.removeAttribute(name);
          element.replaceChildren();
          element.setAttribute('x-p', region);
          return;
        }
        const placeholder = document.createElement('x');
        placeholder.setAttribute('p', region);
        parent.replaceChild(placeholder, child);
      } else if (
        child.nodeType === ELEMENT_NODE &&
        !OPAQUE_CONTROLS.has(tree.tag(child) ?? '')
      ) {
        visit(child);
      }
    });
  };
  visit(body);
  return { html: body.innerHTML, regions };
}

const translationRegionsRequest = z.object({
  html: z.string(),
});

const translationRegionsResponse = z.object({
  html: z.string(),
  regions: z.array(z.string()),
});

export class TranslationRegionsEndpoint extends OpenAPIRoute {
  schema = {
    summary: 'Protect the parts of an email that must not be translated',
    description:
      'Replaces signatures, quoted history and hidden content in an email body with numbered `<x p="N"></x>` placeholders (table parts are emptied and carry `x-p="N"`) and returns their original HTML in `regions`, so message translation never sends them to the model. A full document returns its body innerHTML; whitespace and attributes are left as parsed.',
    request: {
      body: {
        content: {
          'application/json': {
            schema: translationRegionsRequest,
          },
        },
      },
    },
    responses: {
      200: {
        description: 'The email with its protected regions replaced',
        content: {
          'application/json': {
            schema: translationRegionsResponse,
          },
        },
      },
      ...standardErrorResponses,
    },
  };

  async handle(c: Context) {
    try {
      const { body } = await this.getValidatedData<typeof this.schema>();
      return c.json(protectTranslationRegions(body.html));
    } catch (error) {
      return handleEndpointError(error, c);
    }
  }
}
