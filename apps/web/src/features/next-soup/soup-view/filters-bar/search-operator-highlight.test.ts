import { createEditor } from 'lexical';
import {
  createComputed,
  createMemo,
  createRoot,
  createSignal,
  onCleanup,
} from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  operatorRanges,
  searchOperatorHighlights,
} from './search-operator-highlight';

function field(html: string) {
  const root = document.createElement('div');
  root.setAttribute('contenteditable', 'true');
  root.innerHTML = html;
  return root;
}

describe('operatorRanges', () => {
  it('covers each typed operator across the field’s text nodes', () => {
    const root = field(
      '<p><span>launch type:</span><span>task </span><span contenteditable="false">Ana Lima</span><span> tag:finance</span></p>'
    );

    expect(operatorRanges(root).map((range) => range.toString())).toEqual([
      'type:task',
      'tag:finance',
    ]);
  });

  it('marks the organizer an event search names', () => {
    const marked = (html: string) =>
      operatorRanges(field(html)).map((range) => range.toString());

    expect(marked('<p><span>type:calendar from:me</span></p>')).toEqual([
      'type:calendar',
      'from:me',
    ]);
    expect(marked('<p><span>author:me type:event</span></p>')).toEqual([
      'author:me',
      'type:event',
    ]);
  });

  it('never runs an operator into a mention pill', () => {
    const root = field(
      '<p><span>tag:fin</span><span contenteditable="false">ance</span></p>'
    );

    expect(operatorRanges(root).map((range) => range.toString())).toEqual([
      'tag:fin',
    ]);
  });
});

describe('searchOperatorHighlights', () => {
  function mountedEditor() {
    const editor = createEditor({
      namespace: 'search-operator-highlight-test',
      onError: (error) => {
        throw error;
      },
    });
    const root = document.createElement('div');
    root.setAttribute('contenteditable', 'true');
    document.body.append(root);
    editor.setRootElement(root);
    return editor;
  }

  it('is torn down cleanly when the view holding it re-runs on data its names derive from', () => {
    // As in the Search bar: the view derives the field's names from data it
    // also reads, and renders the field after them. When that data changes,
    // the view disposes the field while the names are still out of date.
    const [data, setData] = createSignal(0);
    const fields: number[] = [];
    const dispose = createRoot((dispose) => {
      createComputed(() => {
        const version = data();
        const lookup = createMemo(() => data());
        const known = createMemo(() => {
          const tag = `release-${lookup()}`;
          return (_operator: 'tag' | 'in', name: string) => name === tag;
        });
        createComputed(() => {
          fields.push(version);
          onCleanup(
            searchOperatorHighlights(
              () => [],
              () => undefined,
              known
            )(mountedEditor())
          );
        });
      });
      return dispose;
    });

    expect(() => setData(1)).not.toThrow();
    expect(fields).toEqual([0, 1]);
    dispose();
  });

  it('stops drawing once torn down', () => {
    const editor = mountedEditor();
    let reads = 0;
    const teardown = searchOperatorHighlights(
      () => {
        reads++;
        return [];
      },
      () => undefined,
      () => undefined
    )(editor);
    const readsWhileMounted = reads;

    teardown();
    editor.setRootElement(null);

    expect(reads).toBe(readsWhileMounted);
  });
});
