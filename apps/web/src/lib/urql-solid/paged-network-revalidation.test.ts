import type { Client } from '@urql/core';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createPagedNetworkRevalidation } from './paged-network-revalidation';

const query = () => ({
  refetch: async () => undefined,
  readSince: async () => 'read' as const,
});

function setup() {
  const [chain, setChain] = createSignal('shared');
  const [reads, setReads] = createSignal(true);
  const client = {} as Client;
  const owner = createPagedNetworkRevalidation(query, {
    client: () => client,
    chain,
    reads,
  });
  return { owner, setChain, setReads };
}

describe('createPagedNetworkRevalidation', () => {
  it('keeps the owner of a disabled list that comes back to its chain', () => {
    createRoot((dispose) => {
      const { owner, setChain, setReads } = setup();
      const shared = owner();

      setReads(false);
      setChain('recent');
      // Away from its chain, the list leaves its pages to other readers.
      expect(shared.gone()).toBe(true);
      expect(owner()).toBe(shared);

      setChain('shared');
      setReads(true);
      expect(owner()).toBe(shared);
      expect(shared.gone()).toBe(false);
      expect(shared.active()).toBe(true);
      dispose();
    });
  });

  it('gives a chain the list reads a new owner', () => {
    createRoot((dispose) => {
      const { owner, setChain, setReads } = setup();
      const shared = owner();

      setChain('recent');
      expect(owner()).not.toBe(shared);
      expect(shared.gone()).toBe(true);

      // Reading another chain ended the first one's owner for good.
      const recent = owner();
      setChain('shared');
      expect(owner()).not.toBe(shared);
      expect(owner()).not.toBe(recent);

      setReads(false);
      const disabled = owner();
      setChain('trash');
      setReads(true);
      expect(owner()).not.toBe(disabled);
      dispose();
    });
  });
});
