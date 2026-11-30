import type { ContractsFetchError } from '@service-storage/contracts';
import type { ContractsErrorCode } from '@service-storage/generated/schemas/contractsErrorCode';
import { QueryClient } from '@tanstack/solid-query';
import { errAsync } from 'neverthrow';
import { createEffect, createRoot } from 'solid-js';
import { vi } from 'vitest';
import type { CertificateSheet } from '../core/certificate-sheet';
import { sendPacket } from '../core/lifecycle';
import type { Packet } from '../core/packet';
import type { OpenedPdf } from '../queries/pdf-document';
import type {
  ContractsClient,
  ServerContractsDeps,
} from '../queries/server-contracts';
import type {
  ContractSigningClient,
  ServerSigningDeps,
} from '../queries/server-signing';
import { acmeDraft, testContext } from './packets';

const disposers: (() => void)[] = [];

/** Create an adapter under a Solid owner that `disposeRoots` ends. */
export function rooted<T>(create: () => T): T {
  return createRoot((dispose) => {
    disposers.push(dispose);
    return create();
  });
}

/** End every owner `rooted` made, as a test file does after each test. */
export function disposeRoots(): void {
  for (const dispose of disposers.splice(0)) dispose();
}

export const EMPTY_SHEET: CertificateSheet = {
  title: '',
  subtitle: '',
  facts: [],
  wideFacts: [],
  signersHeading: '',
  signers: [],
  hashesHeading: '',
  hashes: [],
  eventsHeading: '',
  events: [],
  footer: '',
};

/** A packet out for signature. */
export function sent(id: string): Packet {
  const context = testContext();
  return sendPacket({ ...acmeDraft(context), id }, context)._unsafeUnwrap();
}

/** A failure the contracts service explained with one of its codes. */
export function refusal(
  code: ContractsErrorCode,
  fieldIds?: string[]
): ContractsFetchError[] {
  return [
    {
      code: 'HTTP_ERROR',
      message: code,
      refusal: { code, message: code, fieldIds },
    },
  ];
}

/** A request that never reached the service. */
export const NETWORK_FAILURE: ContractsFetchError[] = [
  { code: 'NETWORK_ERROR', message: 'Network error occurred', refusal: null },
];

const unscripted = () => errAsync(NETWORK_FAILURE);

/**
 * The sender's client with no network behind it. Every route fails until a
 * test scripts an answer for it, and records how it was called.
 */
function fakeContractsClient() {
  return {
    workspace: vi.fn<ContractsClient['workspace']>(unscripted),
    listPackets: vi.fn<ContractsClient['listPackets']>(unscripted),
    listChanges: vi.fn<ContractsClient['listChanges']>(unscripted),
    createPacket: vi.fn<ContractsClient['createPacket']>(unscripted),
    getPacket: vi.fn<ContractsClient['getPacket']>(unscripted),
    deleteDraft: vi.fn<ContractsClient['deleteDraft']>(unscripted),
    saveFields: vi.fn<ContractsClient['saveFields']>(unscripted),
    send: vi.fn<ContractsClient['send']>(unscripted),
    remind: vi.fn<ContractsClient['remind']>(unscripted),
    markSignedOffline: vi.fn<ContractsClient['markSignedOffline']>(unscripted),
    voidPacket: vi.fn<ContractsClient['voidPacket']>(unscripted),
    merge: vi.fn<ContractsClient['merge']>(unscripted),
    replaceDocument: vi.fn<ContractsClient['replaceDocument']>(unscripted),
    createSigningLink: vi.fn<ContractsClient['createSigningLink']>(unscripted),
    checkAuditLog: vi.fn<ContractsClient['checkAuditLog']>(unscripted),
    createDatabase: vi.fn<ContractsClient['createDatabase']>(unscripted),
    importDocument: vi.fn<ContractsClient['importDocument']>(unscripted),
    getDocument: vi.fn<ContractsClient['getDocument']>(unscripted),
    discardDocument: vi.fn<ContractsClient['discardDocument']>(unscripted),
  } satisfies ContractsClient;
}

/** The signing-link client with no network behind it. */
function fakeSigningClient() {
  return {
    session: vi.fn<ContractSigningClient['session']>(unscripted),
    getDocument: vi.fn<ContractSigningClient['getDocument']>(unscripted),
    recordView: vi.fn<ContractSigningClient['recordView']>(unscripted),
    acceptDisclosure:
      vi.fn<ContractSigningClient['acceptDisclosure']>(unscripted),
    sign: vi.fn<ContractSigningClient['sign']>(unscripted),
    decline: vi.fn<ContractSigningClient['decline']>(unscripted),
  } satisfies ContractSigningClient;
}

/** A PDF as a document route answers with it. jsdom's Blob cannot be read. */
export function pdfBlob(text = '%PDF-1.7'): Blob {
  return Object.assign(new Blob([text], { type: 'application/pdf' }), {
    arrayBuffer: async () => new TextEncoder().encode(text).buffer,
  });
}

/** What both server adapters need besides their client. */
function fakeTools() {
  /** Every PDF opened, in order, so a test can see which were closed. */
  const opened: (OpenedPdf & { release: ReturnType<typeof vi.fn> })[] = [];
  return {
    opened,
    // Retries would only repeat a scripted failure.
    queryClient: new QueryClient({
      defaultOptions: { queries: { retry: false } },
    }),
    openPdf: vi.fn(async (_bytes: ArrayBuffer) => {
      const pdf = {
        pageCount: 3,
        pageAspectRatio: async () => 0.77,
        renderPage: async () => {},
        pageText: async () => 'Order Form',
        pageSize: async () => ({ width: 612, height: 792 }),
        paintPage: async () => {},
        release: vi.fn(async () => {}),
      };
      opened.push(pdf);
      return pdf;
    }),
    // One byte per opened document, so a test can see what was drawn.
    buildExecutedPdf: vi.fn(
      async (input: { documents: unknown[] }) =>
        new Blob(['x'.repeat(input.documents.length)], {
          type: 'application/pdf',
        })
    ),
  };
}

export function fakeServerDeps() {
  return {
    ...fakeTools(),
    client: fakeContractsClient(),
    clock: () => '2026-11-09T21:02:11.000Z',
    signingUrl: (token: string) => `https://app.example/sign#${token}`,
  } satisfies ServerContractsDeps;
}

export function fakeSigningDeps() {
  return {
    ...fakeTools(),
    client: fakeSigningClient(),
  } satisfies ServerSigningDeps;
}

/**
 * Resolves once `condition` holds, as soon as what it reads says so. A query
 * reaches its readers a moment after its answer arrives.
 */
export function when(condition: () => boolean): Promise<void> {
  return new Promise((resolve) => {
    createRoot((dispose) => {
      createEffect(() => {
        if (!condition()) return;
        resolve();
        // Not from inside the effect that is running.
        queueMicrotask(dispose);
      });
    });
  });
}
