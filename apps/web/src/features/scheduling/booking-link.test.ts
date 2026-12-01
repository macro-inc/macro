import { beforeEach, describe, expect, it, vi } from 'vitest';
import { copyBookingLink } from './booking-link';

const writeClipboardData = vi.hoisted(() =>
  vi.fn(async (_data: Record<string, string | undefined>) => true)
);
const toast = vi.hoisted(() => ({ success: vi.fn(), failure: vi.fn() }));

vi.mock('@core/util/dataTransfer', () => ({ writeClipboardData }));
vi.mock('@core/component/Toast/Toast', () => ({ toast }));
vi.mock('@core/util/webOrigin', () => ({
  getWebOrigin: () => 'https://macro.com',
}));

describe('copyBookingLink', () => {
  beforeEach(() => {
    writeClipboardData.mockClear();
    toast.success.mockClear();
    toast.failure.mockClear();
  });

  it('leaves confirmation to an on-screen copy control when silent', async () => {
    expect(
      await copyBookingLink({ id: 'p 1' }, 'intro', { silent: true })
    ).toBe(true);
    expect(writeClipboardData).toHaveBeenCalledWith({
      'text/plain': 'https://macro.com/app/book/p%201/intro',
    });
    expect(toast.success).not.toHaveBeenCalled();
  });

  it('confirms a copy from a menu that closes with the standard wording', async () => {
    expect(await copyBookingLink({ id: 'p1' })).toBe(true);
    expect(toast.success).toHaveBeenCalledWith('Link copied to clipboard');
  });

  it('reports a refused write and never confirms it', async () => {
    writeClipboardData.mockResolvedValueOnce(false);
    expect(
      await copyBookingLink({ id: 'p1' }, undefined, { silent: true })
    ).toBe(false);
    expect(toast.failure).toHaveBeenCalledOnce();
    expect(toast.success).not.toHaveBeenCalled();
  });
});
