import { errAsync, okAsync } from 'neverthrow';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { markSignedOffline } from '../core/lifecycle';
import { SARAH, TYPED_SIGNATURE, testContext } from '../tests/packets';
import {
  disposeRoots,
  EMPTY_SHEET,
  fakeSigningDeps,
  NETWORK_FAILURE,
  pdfBlob,
  refusal,
  rooted,
  sent,
  when,
} from '../tests/server-store';
import { createServerSigning } from './server-signing';

afterEach(disposeRoots);

describe('a signing link', () => {
  const LINK = 'link-secret-0123456789';

  function openLink(deps = fakeSigningDeps()) {
    const signing = rooted(() => createServerSigning(deps, LINK));
    return { deps, signing };
  }

  it('opens the packet for the signer it belongs to', async () => {
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(
      okAsync({ mode: 'sign', recipientId: SARAH, packet: sent('a') })
    );
    const { signing } = openLink(deps);
    expect(signing.session()).toEqual({ t: 'loading' });
    await when(() => signing.session().t !== 'loading');

    const session = signing.session();
    expect(session.t === 'ready' && session.recipient.name).toBe('Sarah Chen');
    expect(deps.client.session).toHaveBeenCalledWith(LINK);
  });

  it('opens a completed packet for a party to read, not to sign', async () => {
    const context = testContext();
    const completed = markSignedOffline(
      sent('a'),
      'Avery Lee',
      context
    )._unsafeUnwrap();
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(
      okAsync({ mode: 'view', recipientId: SARAH, packet: completed })
    );
    deps.client.getDocument.mockReturnValue(okAsync(pdfBlob()));
    const { signing } = openLink(deps);
    await when(() => signing.session().t !== 'loading');

    const session = signing.session();
    expect(session.t === 'completed' && session.packet.completedAt).toBe(
      context.now
    );
    // A party downloads the packet through their link.
    const pdf = await signing.executedPdf({
      packet: completed,
      sheet: EMPTY_SHEET,
      formatDate: (iso) => iso,
    });
    expect(pdf._unsafeUnwrap().size).toBe(2);
    expect(deps.client.getDocument).toHaveBeenCalledWith(LINK, {
      documentId: 'msa',
    });
  });

  it('opens nothing for a link the service refuses', async () => {
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(errAsync(refusal('link_unavailable')));
    const { signing } = openLink(deps);
    await when(() => signing.session().t !== 'loading');
    expect(signing.session()).toEqual({ t: 'unavailable' });
  });

  it('opens nothing for a recipient who is not on the packet', async () => {
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(
      okAsync({ mode: 'sign', recipientId: 'stranger', packet: sent('a') })
    );
    const { signing } = openLink(deps);
    await when(() => signing.session().t !== 'loading');
    expect(signing.session()).toEqual({ t: 'unavailable' });
  });

  it('sends the link’s secret with every step and keeps it out of the cache key', async () => {
    const deps = fakeSigningDeps();
    const { client } = deps;
    const packet = sent('a');
    client.session.mockReturnValue(
      okAsync({ mode: 'sign', recipientId: SARAH, packet })
    );
    client.recordView.mockReturnValue(okAsync(null));
    client.acceptDisclosure.mockReturnValue(okAsync(null));
    client.sign.mockReturnValue(
      okAsync({
        mode: 'sign',
        recipientId: SARAH,
        packet: { ...packet, completedAt: '2026-11-10T19:26:47.000Z' },
      })
    );
    client.decline.mockReturnValue(okAsync(null));
    const { signing } = openLink(deps);
    await when(() => signing.session().t === 'ready');

    (await signing.recordView('Safari'))._unsafeUnwrap();
    (await signing.acceptDisclosure())._unsafeUnwrap();
    const input = { ...TYPED_SIGNATURE, values: { 'sarah-title': 'VP' } };
    const signed = (await signing.sign(input))._unsafeUnwrap();
    (await signing.decline('Changed my mind'))._unsafeUnwrap();

    expect(signed.completedAt).toBe('2026-11-10T19:26:47.000Z');
    // The service records the browser itself; none is sent.
    expect(client.recordView).toHaveBeenCalledWith(LINK);
    expect(client.acceptDisclosure).toHaveBeenCalledWith(LINK);
    expect(client.sign).toHaveBeenCalledWith(LINK, input);
    expect(client.decline).toHaveBeenCalledWith(LINK, {
      reason: 'Changed my mind',
    });
    const keys = deps.queryClient
      .getQueryCache()
      .getAll()
      .map((query) => JSON.stringify(query.queryKey));
    expect(keys).toHaveLength(1);
    expect(keys[0]).not.toContain(LINK);
  });

  it('closes the page when a step finds the link no longer works', async () => {
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(
      okAsync({ mode: 'sign', recipientId: SARAH, packet: sent('a') })
    );
    deps.client.acceptDisclosure.mockReturnValue(
      errAsync(refusal('link_unavailable'))
    );
    const { signing } = openLink(deps);
    await when(() => signing.session().t === 'ready');

    const accepted = await signing.acceptDisclosure();

    expect(accepted._unsafeUnwrapErr()).toEqual({ kind: 'not_found' });
    await when(() => signing.session().t === 'unavailable');
  });

  it('says the link may have signed when it dies after a sign that was never answered', async () => {
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(
      okAsync({ mode: 'sign', recipientId: SARAH, packet: sent('a') })
    );
    deps.client.acceptDisclosure.mockReturnValue(okAsync(null));
    // The signature is recorded, but the answer is lost on the way back.
    deps.client.sign.mockReturnValue(errAsync(NETWORK_FAILURE));
    const { signing } = openLink(deps);
    await when(() => signing.session().t === 'ready');
    const input = { ...TYPED_SIGNATURE, values: { 'sarah-title': 'VP' } };

    const first = await signing
      .acceptDisclosure()
      .andThen(() => signing.sign(input));
    expect(first._unsafeUnwrapErr()).toEqual({ kind: 'storage_failed' });
    expect(signing.session().t).toBe('ready');

    // Finish is pressed again; the link stopped working when it signed.
    deps.client.acceptDisclosure.mockReturnValue(
      errAsync(refusal('link_unavailable'))
    );
    await signing.acceptDisclosure();

    await when(() => signing.session().t === 'possibly_signed');
  });

  it('gives up on a link the service keeps failing to open, and opens it when asked again', async () => {
    vi.useFakeTimers();
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(errAsync(refusal('internal')));
    const { signing } = openLink(deps);
    const failed = when(() => signing.session().t === 'failed');

    // Each try waits longer than the one before.
    await vi.advanceTimersByTimeAsync(60_000);
    await failed;
    // The first try, and two more.
    expect(deps.client.session).toHaveBeenCalledTimes(3);

    deps.client.session.mockReturnValue(
      okAsync({ mode: 'sign', recipientId: SARAH, packet: sent('a') })
    );
    signing.reload();
    const ready = when(() => signing.session().t === 'ready');
    await vi.advanceTimersByTimeAsync(1_000);
    await ready;
    vi.useRealTimers();
  });

  it('waits out a lost connection longer than a failing service', async () => {
    vi.useFakeTimers();
    const deps = fakeSigningDeps();
    const { signing } = openLink(deps);
    const failed = when(() => signing.session().t === 'failed');

    await vi.advanceTimersByTimeAsync(60_000);
    await failed;
    // The first try, and four more.
    expect(deps.client.session).toHaveBeenCalledTimes(5);
    vi.useRealTimers();
  });

  it('keeps the signer’s place when a step merely fails', async () => {
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(
      okAsync({ mode: 'sign', recipientId: SARAH, packet: sent('a') })
    );
    const { signing } = openLink(deps);
    await when(() => signing.session().t === 'ready');

    const accepted = await signing.acceptDisclosure();

    expect(accepted._unsafeUnwrapErr()).toEqual({ kind: 'storage_failed' });
    expect(signing.session().t).toBe('ready');
  });
});
