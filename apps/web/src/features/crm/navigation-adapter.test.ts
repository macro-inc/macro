import type { EntityData } from '@entity';
import { expect, it, vi } from 'vitest';
import {
  copyCrmPipelineLink,
  copyCrmRecordLink,
  createAppCrmNavigation,
} from './navigation-adapter';

const openEntityInSplit = vi.hoisted(() => vi.fn(async () => undefined));
const customersSplit = vi.hoisted(() => ({ id: 'customers' }));

vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({}),
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanel: () => ({ handle: customersSplit }),
}));
const toast = vi.hoisted(() => ({ success: vi.fn(), failure: vi.fn() }));
vi.mock('@core/component/Toast/Toast', () => ({ toast }));
vi.mock('@core/util/webOrigin', () => ({
  getWebOrigin: () => 'https://macro.com',
}));
vi.mock('../next-soup/utils', () => ({
  openEntityInSplitFromUnifiedList: openEntityInSplit,
}));

const file = { type: 'document', id: 'file-1', name: 'Contract' } as EntityData;

it('opens a row from the Customers split, in a new split only when asked to', () => {
  const navigation = createAppCrmNavigation();
  navigation.openEntity(file, { newSplit: true });
  navigation.openEntity(file);
  expect(openEntityInSplit).toHaveBeenNthCalledWith(1, file, {
    openInNewSplit: true,
    splitHandle: customersSplit,
  });
  expect(openEntityInSplit).toHaveBeenNthCalledWith(2, file, {
    openInNewSplit: undefined,
    splitHandle: customersSplit,
  });
});

it('copies record and pipeline links for controls that check in place', async () => {
  const writeText = vi.fn(async (_text: string) => undefined);
  vi.stubGlobal('navigator', { clipboard: { writeText } });
  expect(await copyCrmRecordLink({ type: 'company', id: 'c1' })).toBe(true);
  expect(await copyCrmPipelineLink('p1')).toBe(true);
  expect(writeText).toHaveBeenLastCalledWith(
    'https://macro.com/app/companies/pipeline/p1'
  );
  expect(toast.success).not.toHaveBeenCalled();

  writeText.mockRejectedValueOnce(new Error('denied'));
  expect(await copyCrmPipelineLink('p1')).toBe(false);
  expect(toast.failure).toHaveBeenCalledOnce();
  vi.unstubAllGlobals();
});
