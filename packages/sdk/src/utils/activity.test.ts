import { describe, expect, test } from 'bun:test';
import {
  observeSdk,
  type RequestActivity,
  setDefaultRequestObserver,
  setDefaultRequestVerbHeader,
} from './activity';

describe('SDK activity', () => {
  test('attaches each verb to its own options during concurrent calls', async () => {
    const seen: string[] = [];
    let release!: () => void;
    const pending = new Promise<void>((resolve) => {
      release = resolve;
    });
    setDefaultRequestVerbHeader(true);
    const sdk = observeSdk(
      {
        async getDocument(options: { headers?: Record<string, string> }) {
          await pending;
          seen.push(options.headers?.['x-macro-sdk-verb'] ?? '');
        },
        async createDocument(options: { headers?: Record<string, string> }) {
          seen.push(options.headers?.['x-macro-sdk-verb'] ?? '');
        },
      },
      'storage',
    );
    const options = { headers: { 'x-test': 'kept' } };
    try {
      const read = sdk.getDocument(options);
      await sdk.createDocument(options);
      release();
      await read;
      expect(seen).toEqual(['created', 'read']);
      expect(options.headers).toEqual({ 'x-test': 'kept' });
    } finally {
      setDefaultRequestVerbHeader(false);
    }
  });
  test('the runtime can opt in to bounded diagnostics for returned and thrown failures', async () => {
    const runtimeEvents: unknown[] = [];
    const publicEvents: RequestActivity[] = [];
    setDefaultRequestObserver(
      (event) => {
        if (event.status === 'failed') runtimeEvents.push(event.error);
      },
      { includeErrors: true },
    );
    const reason = Object.assign(new Error('offline'), { code: 'NETWORK' });
    const response = {
      error: {
        code: 'conflict',
        message: '😀'.repeat(201),
        details: 'private',
      },
      response: new Response(null, { status: 409 }),
      request: new Request('https://api.example.test/items'),
    };
    const sdk = observeSdk(
      {
        async rejected() {
          return response;
        },
        async offline() {
          throw reason;
        },
        async plainText() {
          return {
            response: new Response(null, { status: 502 }),
            error: 'Bad gateway',
          };
        },
        async noMessage() {
          return { response: new Response(null, { status: 503 }), error: {} };
        },
      },
      'storage',
      (event) => {
        publicEvents.push(event);
      },
    );
    try {
      expect(await sdk.rejected()).toBe(response);
      await expect(sdk.offline()).rejects.toBe(reason);
      await sdk.plainText();
      await sdk.noMessage();
      expect(runtimeEvents).toEqual([
        { status: 409, code: 'conflict', message: '😀'.repeat(200) },
        { code: 'NETWORK', message: 'offline' },
        { status: 502, message: 'Bad gateway' },
        { status: 503 },
      ]);
      expect(
        publicEvents.every((event) => !Object.hasOwn(event, 'error')),
      ).toBe(true);
    } finally {
      setDefaultRequestObserver(undefined);
    }
  });
  test('attaches the verb to a call made without options', async () => {
    let seen = '';
    setDefaultRequestVerbHeader(true);
    const sdk = observeSdk(
      {
        async listCrmPipelines(options?: { headers?: Record<string, string> }) {
          seen = options?.headers?.['x-macro-sdk-verb'] ?? '';
        },
      },
      'storage',
    );
    try {
      await sdk.listCrmPipelines();
      expect(seen).toBe('listed');
    } finally {
      setDefaultRequestVerbHeader(false);
    }
  });
  test('correlates concurrent requests and preserves results and errors', async () => {
    const events: RequestActivity[] = [];
    let release!: () => void;
    const pending = new Promise<void>((resolve) => {
      release = resolve;
    });
    const sdk = observeSdk(
      {
        async first() {
          await pending;
          return { data: 1 };
        },
        async second() {
          return { error: 'denied' };
        },
        async third() {
          throw new Error('offline');
        },
      },
      'storage',
      (event) => {
        events.push(event);
      },
    );
    const first = sdk.first();
    expect(await sdk.second()).toEqual({ error: 'denied' });
    await expect(sdk.third()).rejects.toThrow('offline');
    release();
    expect(await first).toEqual({ data: 1 });
    expect(events.map((event) => [event.operation, event.status])).toEqual([
      ['first', 'started'],
      ['second', 'started'],
      ['second', 'failed'],
      ['third', 'started'],
      ['third', 'failed'],
      ['first', 'completed'],
    ]);
    expect(events[0].id).toBe(events[5].id);
    expect(new Set(events.map((event) => event.id)).size).toBe(3);
    expect(Object.keys(events[0]).sort()).toEqual([
      'id',
      'operation',
      'service',
      'status',
    ]);
  });
  test('async observer failures never change operation outcomes', async () => {
    const sdk = observeSdk(
      {
        async call() {
          return 42;
        },
      },
      'storage',
      async () => {
        throw new Error('observer');
      },
    );
    expect(await sdk.call()).toBe(42);
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
  test('observer failures never change operation outcomes', async () => {
    const sdk = observeSdk(
      {
        async call() {
          return 42;
        },
      },
      'storage',
      () => {
        throw new Error('observer');
      },
    );
    expect(await sdk.call()).toBe(42);
  });
});
