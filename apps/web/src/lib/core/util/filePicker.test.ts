import { expect, it, vi } from 'vitest';
import { openFilePicker } from './filePicker';

const pick = vi.hoisted(() => vi.fn<() => Promise<File[]>>());

vi.mock('@core/util/desktopUploadPicker', () => ({
  acceptList: () => [],
  pickUploadFilesOrOpenInput: pick,
}));

const PICKED = [new File(['x'], '.env'), new File(['x'], 'report.pdf')];

it('leaves dotfiles out of native picks', async () => {
  pick.mockResolvedValue(PICKED);
  const onSelect = vi.fn();

  openFilePicker({ nativeUpload: true }, onSelect);

  await vi.waitFor(() => expect(onSelect).toHaveBeenCalledOnce());
  expect(onSelect.mock.calls[0][0].map((file: File) => file.name)).toEqual([
    'report.pdf',
  ]);
});

it('keeps dotfiles in native picks when asked to', async () => {
  pick.mockResolvedValue(PICKED);
  const onSelect = vi.fn();

  openFilePicker({ nativeUpload: true, filterDotfiles: false }, onSelect);

  await vi.waitFor(() => expect(onSelect).toHaveBeenCalledOnce());
  expect(onSelect.mock.calls[0][0]).toHaveLength(2);
});
