/** @vitest-environment jsdom */
import { SERVER_HOSTS } from '@core/constant/servers';
import {
  type FetchWithTokenInit,
  fetchWithToken,
} from '@core/util/fetchWithToken';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { contractSigningClient, contractsClient } from './contracts';

vi.mock('@core/util/fetchWithToken', () => ({ fetchWithToken: vi.fn() }));
const senderFetch = vi.mocked(fetchWithToken);

const LINK = 'link-secret-0123456789';
const PACKET = '0199a000-0000-7000-8000-000000000001';
const SIGNED_PACKET = { mode: 'sign', recipientId: PACKET, packet: {} };

/** A request's address within the document storage service. */
function route(input: RequestInfo | URL): URL {
  const host = SERVER_HOSTS['document-storage-service'];
  const address = String(input);
  if (!address.startsWith(host)) throw new Error(`Not the service: ${address}`);
  return new URL(address.slice(host.length), 'https://service.example');
}

/** The service refuses the sender with `status` and `body`. */
function refuseSender(status: number, body: string) {
  senderFetch.mockImplementation(
    async (_input: RequestInfo, init?: FetchWithTokenInit<string>) => {
      const handler = init?.errorResponseHandler;
      if (!handler) throw new Error('the client must word its own failures');
      return err([await handler(new Response(body, { status }))]);
    }
  );
}

const originalFetch = globalThis.fetch;
const signingFetch = vi.fn<typeof fetch>();

beforeEach(() => {
  senderFetch.mockReset();
  signingFetch.mockReset();
  signingFetch.mockImplementation(
    async () =>
      new Response(JSON.stringify(SIGNED_PACKET), {
        headers: { 'Content-Type': 'application/json' },
      })
  );
  globalThis.fetch = signingFetch;
});
afterEach(() => {
  globalThis.fetch = originalFetch;
});

describe('sender routes', () => {
  it('uploads a PDF as the body, with its name in a header and the rest in the query', async () => {
    senderFetch.mockResolvedValue(ok({}));
    const pdf = new Blob(['%PDF-1.7'], { type: 'application/pdf' });

    await contractsClient.importDocument(pdf, {
      name: 'Términos & Conditions',
      pageCount: 14,
      source: 'drive',
      convertedFrom: 'docx',
    });

    const [input, init] = senderFetch.mock.calls[0];
    const url = route(input);
    expect(url.pathname).toBe('/contracts/documents');
    // A name can say what the document is about; it stays out of the URL.
    expect(Object.fromEntries(url.searchParams)).toEqual({
      pageCount: '14',
      source: 'drive',
      convertedFrom: 'docx',
    });
    expect(init?.method).toBe('POST');
    expect(init?.headers).toEqual({
      'Content-Type': 'application/pdf',
      'x-macro-document-name': 'T%C3%A9rminos%20%26%20Conditions',
    });
    expect(init?.body).toBe(pdf);
  });

  it('leaves out what an upload does not say', async () => {
    senderFetch.mockResolvedValue(ok({}));
    await contractsClient.importDocument(new Blob(['%PDF-1.7']), {
      name: 'Order Form',
      pageCount: 2,
    });
    const url = route(senderFetch.mock.calls[0][0]);
    expect([...url.searchParams.keys()]).toEqual(['pageCount']);
  });

  it('pages from the packet the page before ended on', async () => {
    senderFetch.mockResolvedValue(ok({ packets: [] }));
    await contractsClient.listPackets({ before: PACKET });
    const url = route(senderFetch.mock.calls[0][0]);
    expect(`${url.pathname}${url.search}`).toBe(
      `/contracts/packets?before=${PACKET}`
    );
  });

  it('keeps the service’s refusal with the fields it names', async () => {
    refuseSender(
      400,
      JSON.stringify({
        code: 'fields_incomplete',
        message: 'required fields are incomplete',
        fieldIds: ['f1', 'f2'],
      })
    );

    const sent = await contractsClient.send({ packetId: PACKET });

    expect(sent._unsafeUnwrapErr()).toEqual([
      {
        code: 'HTTP_ERROR',
        message: 'required fields are incomplete',
        refusal: {
          code: 'fields_incomplete',
          message: 'required fields are incomplete',
          fieldIds: ['f1', 'f2'],
        },
      },
    ]);
  });

  it('reads a gateway’s bare 413 as a file that is too large', async () => {
    // A proxy in front of the service refuses the body before it is read.
    refuseSender(413, '<html>Request Entity Too Large</html>');
    const uploaded = await contractsClient.importDocument(
      new Blob(['%PDF-1.7']),
      { name: 'Huge', pageCount: 900 }
    );
    expect(uploaded._unsafeUnwrapErr()[0].refusal?.code).toBe('too_large');
  });

  it('carries no refusal for a code it does not know or a plain failure', async () => {
    refuseSender(409, JSON.stringify({ code: 'on_hold', message: 'later' }));
    const held = await contractsClient.send({ packetId: PACKET });
    expect(held._unsafeUnwrapErr()).toEqual([
      { code: 'CONFLICT', message: 'later', refusal: null },
    ]);

    senderFetch.mockResolvedValue(
      err([{ code: 'NETWORK_ERROR', message: 'Network error occurred' }])
    );
    const offline = await contractsClient.send({ packetId: PACKET });
    expect(offline._unsafeUnwrapErr()).toEqual([
      {
        code: 'NETWORK_ERROR',
        message: 'Network error occurred',
        refusal: null,
      },
    ]);
  });
});

describe('signing routes', () => {
  it('sends the link’s secret in its header on every request, never in a URL', async () => {
    await contractSigningClient.session(LINK);
    await contractSigningClient.getDocument(LINK, { documentId: PACKET });
    await contractSigningClient.recordView(LINK);
    await contractSigningClient.acceptDisclosure(LINK);
    await contractSigningClient.sign(LINK, {
      signature: { kind: 'typed', text: 'Sarah Chen', style: 'script-1' },
      initials: { kind: 'typed', text: 'SC', style: 'script-1' },
      values: {},
    });
    await contractSigningClient.decline(LINK, { reason: '' });

    expect(signingFetch).toHaveBeenCalledTimes(6);
    const paths = signingFetch.mock.calls.map(([input, init]) => {
      expect(String(input)).not.toContain(LINK);
      expect(new Headers(init?.headers).get('x-macro-signing-link')).toBe(LINK);
      // No Macro session is sent along.
      expect(init?.credentials).toBeUndefined();
      expect(new Headers(init?.headers).has('Authorization')).toBe(false);
      return `${init?.method ?? 'GET'} ${route(input).pathname}`;
    });
    expect(paths).toEqual([
      'GET /contracts/signing/session',
      `GET /contracts/signing/documents/${PACKET}`,
      'POST /contracts/signing/view',
      'POST /contracts/signing/disclosure',
      'POST /contracts/signing/sign',
      'POST /contracts/signing/decline',
    ]);
    // The service notes the browser and address itself: a view sends no body.
    expect(signingFetch.mock.calls[2][1]?.body).toBeUndefined();
    expect(senderFetch).not.toHaveBeenCalled();
  });

  it('reads a document as a PDF', async () => {
    signingFetch.mockResolvedValue(
      new Response('%PDF-1.7', {
        headers: { 'Content-Type': 'application/pdf' },
      })
    );
    const document = (
      await contractSigningClient.getDocument(LINK, { documentId: PACKET })
    )._unsafeUnwrap();
    expect(document).toBeInstanceOf(Blob);
    expect(document.type).toBe('application/pdf');
    expect(document.size).toBe('%PDF-1.7'.length);
  });

  it('reads a dead link and a spent budget as the service’s refusals', async () => {
    signingFetch.mockResolvedValueOnce(
      new Response(
        JSON.stringify({ code: 'link_unavailable', message: 'gone' }),
        { status: 404 }
      )
    );
    const dead = await contractSigningClient.session(LINK);
    expect(dead._unsafeUnwrapErr()[0].refusal?.code).toBe('link_unavailable');

    // The rate limiter answers without a body.
    signingFetch.mockResolvedValueOnce(new Response('', { status: 429 }));
    const limited = await contractSigningClient.session(LINK);
    expect(limited._unsafeUnwrapErr()[0].refusal?.code).toBe('rate_limited');
  });
});
