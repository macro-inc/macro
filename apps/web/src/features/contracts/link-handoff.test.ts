/** @vitest-environment jsdom */
import { writeClipboardData } from '@core/util/dataTransfer';
import { getNativeMobilePlatform, isTauri } from '@core/util/platform';
import { openExternalUrl } from '@core/util/url';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { copyWhenReady, openWhenReady } from './link-handoff';

vi.mock('@core/util/dataTransfer', () => ({ writeClipboardData: vi.fn() }));
vi.mock('@core/util/platform', () => ({
  isTauri: vi.fn(() => false),
  getNativeMobilePlatform: vi.fn(() => undefined),
}));
vi.mock('@core/util/url', () => ({ openExternalUrl: vi.fn() }));

const LINK = 'https://app.example/sign#secret';

/** A link that arrives when the test says so. */
function pendingLink() {
  let arrive: (link: string | undefined) => void = () => {};
  const link = new Promise<string | undefined>((resolve) => {
    arrive = resolve;
  });
  return { link, arrive };
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('openWhenReady', () => {
  const claimed = {
    opener: {} as unknown,
    location: { href: 'about:blank' },
    close: vi.fn(),
  };
  const open = vi.fn();

  beforeEach(() => {
    claimed.opener = {};
    claimed.location.href = 'about:blank';
    claimed.close.mockReset();
    open.mockReset();
    open.mockReturnValue(claimed);
    vi.stubGlobal('open', open);
    vi.mocked(isTauri).mockReturnValue(false);
    vi.mocked(getNativeMobilePlatform).mockReturnValue(undefined);
    vi.mocked(openExternalUrl).mockReset();
  });

  it('claims a window inside the press and points it at the link when it arrives', async () => {
    const { link, arrive } = pendingLink();
    const opening = openWhenReady(link);

    // Before anything was awaited: the press is still what opens it.
    expect(open).toHaveBeenCalledWith('', '_blank');
    expect(claimed.opener).toBeNull();
    expect(claimed.location.href).toBe('about:blank');

    arrive(LINK);
    expect(await opening).toBe(true);
    expect(claimed.location.href).toBe(LINK);
    expect(openExternalUrl).not.toHaveBeenCalled();
  });

  it('closes the window it claimed when no link comes', async () => {
    const { link, arrive } = pendingLink();
    const opening = openWhenReady(link);
    arrive(undefined);

    expect(await opening).toBe(false);
    expect(claimed.close).toHaveBeenCalledTimes(1);
    expect(claimed.location.href).toBe('about:blank');
  });

  it('opens the ordinary way when the browser gives no window', async () => {
    open.mockReturnValue(null);
    expect(await openWhenReady(Promise.resolve(LINK))).toBe(true);
    expect(openExternalUrl).toHaveBeenCalledWith(LINK);
  });

  it('claims no window in the desktop app, which routes the link itself', async () => {
    vi.mocked(isTauri).mockReturnValue(true);
    expect(await openWhenReady(Promise.resolve(LINK))).toBe(true);
    expect(open).not.toHaveBeenCalled();
    expect(openExternalUrl).toHaveBeenCalledWith(LINK);

    vi.mocked(openExternalUrl).mockReset();
    expect(await openWhenReady(Promise.resolve(undefined))).toBe(false);
    expect(openExternalUrl).not.toHaveBeenCalled();
  });
});

describe('copyWhenReady', () => {
  /** What a browser's clipboard was asked to write, as it was handed over. */
  class FakeClipboardItem {
    constructor(readonly items: Record<string, Promise<Blob>>) {}
  }
  const write = vi.fn();

  beforeEach(() => {
    write.mockReset();
    vi.mocked(writeClipboardData).mockReset();
    vi.stubGlobal('ClipboardItem', FakeClipboardItem);
    vi.stubGlobal('navigator', { clipboard: { write } });
  });

  it('starts the write inside the press and hands it the text as it arrives', async () => {
    write.mockImplementation(async ([item]: FakeClipboardItem[]) => {
      await item.items['text/plain'];
    });
    const { link, arrive } = pendingLink();
    const copying = copyWhenReady(link);

    // Before anything was awaited: the press is still what writes.
    expect(write).toHaveBeenCalledTimes(1);

    arrive(LINK);
    expect(await copying).toBe(true);
    const [item] = write.mock.calls[0][0] as FakeClipboardItem[];
    const blob = await item.items['text/plain'];
    expect(blob.type).toBe('text/plain');
    expect(blob.size).toBe(LINK.length);
    expect(writeClipboardData).not.toHaveBeenCalled();
  });

  it('writes nothing when no text comes', async () => {
    write.mockImplementation(async ([item]: FakeClipboardItem[]) => {
      await item.items['text/plain'];
    });
    expect(await copyWhenReady(Promise.resolve(undefined))).toBe(false);
    expect(writeClipboardData).not.toHaveBeenCalled();
  });

  it('falls back to a plain write when the browser refuses the pending one', async () => {
    write.mockRejectedValue(new DOMException('refused', 'NotAllowedError'));
    vi.mocked(writeClipboardData).mockResolvedValue(true);

    expect(await copyWhenReady(Promise.resolve(LINK))).toBe(true);
    expect(writeClipboardData).toHaveBeenCalledWith({ 'text/plain': LINK });
  });

  it('falls back to a plain write where there is no ClipboardItem', async () => {
    vi.stubGlobal('ClipboardItem', undefined);
    vi.mocked(writeClipboardData).mockResolvedValue(false);

    expect(await copyWhenReady(Promise.resolve(LINK))).toBe(false);
    expect(write).not.toHaveBeenCalled();
    expect(writeClipboardData).toHaveBeenCalledWith({ 'text/plain': LINK });
  });
});
