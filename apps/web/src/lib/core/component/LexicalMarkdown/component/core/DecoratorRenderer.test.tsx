/**
 * @vitest-environment jsdom
 */

import {
  $createDocumentMentionNode,
  $createPullRequestMentionNode,
  $isPullRequestMentionNode,
} from '@macro-inc/lexical-core';
import { setDecorator } from '@macro-inc/lexical-core/decoratorRegistry';
import { githubLinkStatusQueryOptions } from '@queries/auth/github-link';
import { pullRequestMentionKeys } from '@queries/storage/keys';
import { storageServiceClient } from '@service-storage/client';
import type { ForeignEntity } from '@service-storage/generated/schemas';
import { cleanup, render, waitFor } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import {
  $createParagraphNode,
  $getNodeByKey,
  $getRoot,
  type NodeKey,
} from 'lexical';
import { ok } from 'neverthrow';
import { createRoot } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  createLexicalWrapper,
  type LexicalWrapperBase,
  LexicalWrapperContext,
} from '../../context/LexicalWrapperContext';
import { initializeLexical } from '../../init';
import { defaultSelectionData, type SelectionData } from '../../plugins';
import { DecoratorRenderer } from './DecoratorRenderer';

class ControlledIntersectionObserver implements IntersectionObserver {
  static latest: ControlledIntersectionObserver | undefined;

  readonly root: Element | Document | null = null;
  readonly rootMargin: string;
  readonly scrollMargin = '0px';
  readonly thresholds: ReadonlyArray<number> = [0];
  readonly observed = new Set<Element>();
  private readonly callback: IntersectionObserverCallback;

  constructor(
    callback: IntersectionObserverCallback,
    options?: IntersectionObserverInit
  ) {
    this.callback = callback;
    this.rootMargin = options?.rootMargin ?? '0px';
    ControlledIntersectionObserver.latest = this;
  }

  observe(target: Element): void {
    this.observed.add(target);
  }

  unobserve(target: Element): void {
    this.observed.delete(target);
  }

  disconnect(): void {
    this.observed.clear();
  }

  takeRecords(): IntersectionObserverEntry[] {
    return [];
  }

  intersect(target: Element): void {
    if (!this.observed.has(target)) return;
    const rect = target.getBoundingClientRect();
    const entry: IntersectionObserverEntry = {
      boundingClientRect: rect,
      intersectionRatio: 1,
      intersectionRect: rect,
      isIntersecting: true,
      rootBounds: null,
      target,
      time: 0,
    };
    this.callback([entry], this);
  }
}

function createPrEntity(
  id: string,
  number: number,
  name: string
): ForeignEntity {
  return {
    id,
    foreignEntitySource: 'github_pull_request',
    foreignEntityId: `acme/widgets/pull/${number}`,
    createdAt: '2026-12-01T00:00:00.000Z',
    updatedAt: '2026-12-01T00:00:00.000Z',
    storedForAuthEntity: '',
    storedForId: '',
    metadata: {
      owner: 'acme',
      repo: 'widgets',
      number,
      name,
      status: 'merged',
      url: `https://github.com/acme/widgets/pull/${number}`,
    },
  };
}

let queryClient: QueryClient;

beforeEach(() => {
  ControlledIntersectionObserver.latest?.disconnect();
  vi.stubGlobal('IntersectionObserver', ControlledIntersectionObserver);
  initializeLexical();
  queryClient = new QueryClient({
    defaultOptions: {
      queries: {
        retry: false,
        staleTime: Number.POSITIVE_INFINITY,
      },
    },
  });
  queryClient.setQueryData(githubLinkStatusQueryOptions().queryKey, {
    status: 'linked',
  });
});

afterEach(() => {
  cleanup();
  queryClient.clear();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('DecoratorRenderer WordSeparator batching', () => {
  it('defers getComputedStyle until after portal mounts and deduplicates reads before hiding block separators', async () => {
    const events: string[] = [];
    const originalGetComputedStyle = window.getComputedStyle;
    const computedStyleSpy = vi
      .spyOn(window, 'getComputedStyle')
      .mockImplementation((element, pseudoElt) => {
        events.push(
          `read:${element.getAttribute('data-block-card') ? 'block' : 'inline'}`
        );
        return originalGetComputedStyle.call(window, element, pseudoElt);
      });

    const hiddenDescriptor = Object.getOwnPropertyDescriptor(
      HTMLElement.prototype,
      'hidden'
    );
    const hiddenSetterSpy = vi.spyOn(HTMLElement.prototype, 'hidden', 'set');
    hiddenSetterSpy.mockImplementation(function (
      this: HTMLElement,
      value: boolean | 'until-found'
    ) {
      events.push(`write:${String(value)}`);
      hiddenDescriptor?.set?.call(this, value);
    });

    let disposeWrapper = () => {};
    const wrapper = createRoot((dispose) => {
      disposeWrapper = dispose;
      return createLexicalWrapper({
        type: 'markdown',
        namespace: 'word-separator-batch-test',
        isInteractable: () => true,
      });
    });

    // Register a block-styled inline decorator using BookingLinkMentionNode's
    // slot to verify non-inline siblings hide both adjacent separator images.
    const { $createBookingLinkMentionNode, BookingLinkMentionNode } =
      await import('@macro-inc/lexical-core');
    setDecorator(BookingLinkMentionNode, () => (
      <div data-block-card="true" style={{ display: 'block' }}>
        Card
      </div>
    ));

    const rootElement = document.createElement('div');
    rootElement.contentEditable = 'true';
    document.body.appendChild(rootElement);
    wrapper.editor.setRootElement(rootElement);
    wrapper.editor.setEditable(true);

    render(() => (
      <QueryClientProvider client={queryClient}>
        <LexicalWrapperContext.Provider value={wrapper}>
          <DecoratorRenderer editor={wrapper.editor} />
        </LexicalWrapperContext.Provider>
      </QueryClientProvider>
    ));

    events.length = 0;
    computedStyleSpy.mockClear();

    wrapper.editor.update(
      () => {
        const paragraph = $createParagraphNode();
        paragraph.append(
          $createPullRequestMentionNode({
            id: 'pr-a',
            label: 'acme/widgets#10',
          }),
          $createPullRequestMentionNode({
            id: 'pr-b',
            label: 'acme/widgets#11',
          }),
          $createBookingLinkMentionNode({
            profileId: 'profile-1',
            url: 'https://macro.com/meet/profile-1',
          })
        );
        $getRoot().clear().append(paragraph);
      },
      { discrete: true }
    );

    // Three inline decorators mount 6 WordSeparator images, with zero style
    // reads interleaved during synchronous portal insertion.
    expect(rootElement.querySelectorAll('img[src="data:,"]')).toHaveLength(6);
    expect(computedStyleSpy).not.toHaveBeenCalled();

    await Promise.resolve();

    // Reads run once per unique decorator element (3 reads, not 6), and every
    // read finishes before any `.hidden = true` write mutates the DOM.
    expect(computedStyleSpy).toHaveBeenCalledTimes(3);
    expect(events).toEqual([
      'read:inline',
      'read:inline',
      'read:block',
      'write:true',
      'write:true',
    ]);

    const images = [...rootElement.querySelectorAll('img')];
    expect(images.map((image) => image.hidden)).toEqual([
      false,
      false,
      false,
      false,
      true,
      true,
    ]);

    wrapper.cleanup();
    disposeWrapper();
    rootElement.remove();
  });
});

describe('LazyDecorator offscreen mention gating in LexicalMarkdown', () => {
  it('renders static placeholders offscreen, upgrades on selection or intersection, and stays upgraded across node label updates', async () => {
    const entitiesById: Record<string, ForeignEntity> = {
      'pr-1': createPrEntity('pr-1', 41, 'Fix scroll freeze'),
      'pr-2': createPrEntity('pr-2', 42, 'Keep offscreen'),
    };
    const getForeignEntitySpy = vi
      .spyOn(storageServiceClient, 'getForeignEntity')
      .mockImplementation(async ({ id }) => ok(entitiesById[id]));

    const [selection, setSelection] = createStore<SelectionData>(
      structuredClone(defaultSelectionData)
    );

    let disposeWrapper = () => {};
    const baseWrapper = createRoot((dispose) => {
      disposeWrapper = dispose;
      return createLexicalWrapper({
        type: 'markdown',
        namespace: 'lazy-mention-gating-test',
        isInteractable: () => true,
      });
    });
    const wrapper: LexicalWrapperBase = {
      ...baseWrapper,
      selection,
      // DocumentMentionInner previews depend on GraphQL/document app providers;
      // PullRequestMention exercises live query mounting while DocumentMention
      // exercises selection-driven LazyDecorator upgrade.
    };

    const rootElement = document.createElement('div');
    document.body.appendChild(rootElement);
    wrapper.editor.setRootElement(rootElement);
    wrapper.editor.setEditable(false);

    render(() => (
      <QueryClientProvider client={queryClient}>
        <LexicalWrapperContext.Provider value={wrapper}>
          <DecoratorRenderer editor={wrapper.editor} />
        </LexicalWrapperContext.Provider>
      </QueryClientProvider>
    ));

    let doc1Key!: NodeKey;
    let pr1Key!: NodeKey;

    wrapper.editor.update(
      () => {
        const paragraph = $createParagraphNode();
        const doc1 = $createDocumentMentionNode({
          documentId: 'doc-1',
          documentName: 'Architecture Spec',
          blockName: 'routine',
        });
        const doc2 = $createDocumentMentionNode({
          documentId: 'doc-2',
          documentName: 'Rollout Plan',
          blockName: 'routine',
        });
        const pr1 = $createPullRequestMentionNode({
          id: 'pr-1',
          label: 'acme/widgets#41',
        });
        const pr2 = $createPullRequestMentionNode({
          id: 'pr-2',
          label: 'acme/widgets#42',
        });
        doc1Key = doc1.getKey();
        pr1Key = pr1.getKey();
        paragraph.append(doc1, doc2, pr1, pr2);
        $getRoot().clear().append(paragraph);
      },
      { discrete: true }
    );

    const pr1Query = () =>
      queryClient.getQueryCache().find({
        queryKey: pullRequestMentionKeys.foreignEntity('pr-1').queryKey,
      });
    const pr2Query = () =>
      queryClient.getQueryCache().find({
        queryKey: pullRequestMentionKeys.foreignEntity('pr-2').queryKey,
      });

    const observer = ControlledIntersectionObserver.latest;
    expect(observer).toBeDefined();
    const findObservedWrapper = (selector: string) =>
      [...observer!.observed].find((el) => el.querySelector(selector) !== null);

    // All four offscreen mentions render their static faces and wait on the
    // shared IntersectionObserver, with zero backend PR fetches.
    expect(
      rootElement.querySelectorAll(
        '.__decorator-mount-ref [data-document-mention="true"]'
      )
    ).toHaveLength(2);
    expect(
      rootElement.querySelectorAll(
        '.__decorator-mount-ref [data-pr-mention="true"]'
      )
    ).toHaveLength(2);
    expect(observer!.observed.size).toBe(4);
    expect(getForeignEntitySpy).not.toHaveBeenCalled();
    expect(pr1Query()).toBeUndefined();
    expect(pr2Query()).toBeUndefined();
    expect(
      rootElement
        .querySelector('.__decorator-mount-ref [data-document-id="doc-1"]')
        ?.closest('[role="link"]')
    ).toBeNull();

    // Selecting doc-1 as a Lexical node upgrades it synchronously without
    // waiting for IntersectionObserver.
    setSelection({
      type: 'node',
      nodeKeys: new Set([doc1Key]),
    });

    expect(findObservedWrapper('[data-document-id="doc-1"]')).toBeUndefined();
    expect(
      rootElement
        .querySelector('.__decorator-mount-ref [data-document-id="doc-1"]')
        ?.closest('[role="link"]')
    ).not.toBeNull();
    expect(
      rootElement
        .querySelector('.__decorator-mount-ref [data-document-id="doc-2"]')
        ?.closest('[role="link"]')
    ).toBeNull();

    // Mounting a newly inserted mention while its node key is already selected
    // (`eager = true` on initial mount) records the upgrade so moving
    // selection away and mutating the node does not downgrade it back to the
    // static placeholder.
    entitiesById['pr-3'] = createPrEntity(
      'pr-3',
      43,
      'Inserted while selected'
    );
    let pr3Key!: NodeKey;
    wrapper.editor.update(
      () => {
        const pr3 = $createPullRequestMentionNode({
          id: 'pr-3',
          label: 'acme/widgets#43',
        });
        pr3Key = pr3.getKey();
        setSelection({
          type: 'node',
          nodeKeys: new Set([pr3Key]),
        });
        const paragraph = $getRoot().getFirstChild();
        if (
          paragraph &&
          'append' in paragraph &&
          typeof paragraph.append === 'function'
        ) {
          paragraph.append(pr3);
        }
      },
      { discrete: true }
    );

    await waitFor(() => {
      expect(
        rootElement.querySelector('.__decorator-mount-ref [data-pr-id="pr-3"]')
          ?.textContent
      ).toContain('Inserted while selected');
    });
    expect(findObservedWrapper('[data-pr-id="pr-3"]')).toBeUndefined();

    setSelection({
      type: null,
      nodeKeys: new Set(),
    });
    wrapper.editor.update(
      () => {
        const node = $getNodeByKey(pr3Key);
        if ($isPullRequestMentionNode(node)) {
          node.setUrl('https://github.com/acme/widgets/pull/43');
        }
      },
      { discrete: true }
    );
    expect(findObservedWrapper('[data-pr-id="pr-3"]')).toBeUndefined();

    // Intersecting pr-1 upgrades only pr-1, fetches its PR record once,
    // writes the resolved label back onto the Lexical node, and keeps pr-1
    // upgraded across the resulting node re-decoration.
    const pr1ObservedWrapper = findObservedWrapper('[data-pr-id="pr-1"]');
    expect(pr1ObservedWrapper).toBeDefined();
    observer!.intersect(pr1ObservedWrapper!);

    await waitFor(() => {
      expect(
        rootElement.querySelector('.__decorator-mount-ref [data-pr-id="pr-1"]')
          ?.textContent
      ).toContain('Fix scroll freeze');
    });

    expect(getForeignEntitySpy).toHaveBeenCalledTimes(2);
    expect(getForeignEntitySpy).toHaveBeenCalledWith({ id: 'pr-1' });
    expect(getForeignEntitySpy).not.toHaveBeenCalledWith({ id: 'pr-2' });
    expect(pr2Query()).toBeUndefined();

    const updatedLabel = wrapper.editor.getEditorState().read(() => {
      const node = $getNodeByKey(pr1Key);
      return $isPullRequestMentionNode(node) ? node.getLabel() : undefined;
    });
    expect(updatedLabel).toBe('acme/widgets#41 Fix scroll freeze');

    // Even after node.setLabel triggered re-decoration, pr-1 stays unobserved
    // (upgraded) while offscreen doc-2 and pr-2 remain observed placeholders.
    expect(findObservedWrapper('[data-pr-id="pr-1"]')).toBeUndefined();
    expect(findObservedWrapper('[data-pr-id="pr-2"]')).toBeDefined();
    expect(findObservedWrapper('[data-document-id="doc-2"]')).toBeDefined();

    wrapper.cleanup();
    disposeWrapper();
    rootElement.remove();
  });

  it('matches plain-link PR layout for unlinked viewers and shows a skeleton for whitespace-only document names before upgrade', () => {
    queryClient.setQueryData(githubLinkStatusQueryOptions().queryKey, {
      status: 'unlinked',
    });
    queryClient.setQueryData(
      pullRequestMentionKeys.foreignEntity('pr-cached').queryKey,
      createPrEntity('pr-cached', 55, 'Cached PR title')
    );

    let disposeWrapper = () => {};
    const wrapper = createRoot((dispose) => {
      disposeWrapper = dispose;
      return createLexicalWrapper({
        type: 'markdown',
        namespace: 'lazy-static-parity-test',
        isInteractable: () => true,
      });
    });

    const rootElement = document.createElement('div');
    document.body.appendChild(rootElement);
    wrapper.editor.setRootElement(rootElement);
    wrapper.editor.setEditable(false);

    render(() => (
      <QueryClientProvider client={queryClient}>
        <LexicalWrapperContext.Provider value={wrapper}>
          <DecoratorRenderer editor={wrapper.editor} />
        </LexicalWrapperContext.Provider>
      </QueryClientProvider>
    ));

    wrapper.editor.update(
      () => {
        const paragraph = $createParagraphNode();
        paragraph.append(
          $createPullRequestMentionNode({
            id: '',
            url: 'https://github.com/acme/widgets/pull/77',
            label: '',
          }),
          $createPullRequestMentionNode({
            id: 'pr-cached',
            label: 'acme/widgets#55',
          }),
          $createDocumentMentionNode({
            documentId: 'doc-blank',
            documentName: '  \n ',
            blockName: 'md',
          })
        );
        $getRoot().clear().append(paragraph);
      },
      { discrete: true }
    );

    const plainLink = rootElement.querySelector('a');
    expect(plainLink?.getAttribute('href')).toBe(
      'https://github.com/acme/widgets/pull/77'
    );
    expect(plainLink?.textContent).toBe('acme/widgets#77');

    expect(
      rootElement.querySelector(
        '.__decorator-mount-ref [data-pr-id="pr-cached"]'
      )?.textContent
    ).toContain('Cached PR title');

    const blankDoc = rootElement.querySelector(
      '.__decorator-mount-ref [data-document-id="doc-blank"]'
    );
    expect(blankDoc?.getAttribute('data-document-name')).toBe('');
    expect(blankDoc?.querySelector('[role="status"]')).not.toBeNull();

    wrapper.cleanup();
    disposeWrapper();
    rootElement.remove();
  });
});
