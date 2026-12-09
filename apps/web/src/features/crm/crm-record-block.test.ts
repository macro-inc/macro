import { describe, expect, it, vi } from 'vitest';
import {
  createRecordBackAction,
  type RecordBackHandle,
} from './crm-record-block';

function createBackHandle(initialCanGoBack: boolean) {
  let canGoBack = initialCanGoBack;
  const goBack = vi.fn();
  const replace = vi.fn();
  const handle: RecordBackHandle = {
    canGoBack: () => canGoBack,
    goBack,
    replace,
  };
  return {
    handle,
    goBack,
    replace,
    setCanGoBack(next: boolean) {
      canGoBack = next;
    },
  };
}

describe('createRecordBackAction', () => {
  it.each(['company', 'contact'] as const)(
    'steps back in split history when a %s page has history',
    (record) => {
      const stub = createBackHandle(true);
      const back = createRecordBackAction(stub.handle, record);

      expect(back.label()).toBe('Go back');
      back.goBack();

      expect(stub.goBack).toHaveBeenCalledOnce();
      expect(stub.replace).not.toHaveBeenCalled();
    }
  );

  it('replaces a cold company page with Companies', () => {
    const stub = createBackHandle(false);
    const back = createRecordBackAction(stub.handle, 'company');

    expect(back.label()).toBe('Back to Companies');
    back.goBack();

    expect(stub.goBack).not.toHaveBeenCalled();
    expect(stub.replace).toHaveBeenCalledExactlyOnceWith({
      next: {
        type: 'component',
        id: 'companies',
        entryMetadata: {
          route: {
            matches: [
              { id: 'app', params: {} },
              { id: 'view-companies', params: {} },
            ],
          },
          search: {},
        },
      },
      mergeHistory: true,
    });
  });

  it('replaces a cold contact page with People', () => {
    const stub = createBackHandle(false);
    const back = createRecordBackAction(stub.handle, 'contact');

    expect(back.label()).toBe('Back to People');
    back.goBack();

    expect(stub.goBack).not.toHaveBeenCalled();
    expect(stub.replace).toHaveBeenCalledExactlyOnceWith({
      next: {
        type: 'component',
        id: 'companies',
        entryMetadata: {
          route: {
            matches: [
              { id: 'app', params: {} },
              { id: 'view-companies', params: {} },
            ],
          },
          search: { crm: { tab: ['people'] } },
        },
      },
      mergeHistory: true,
    });
  });

  it('follows live changes to split back availability', () => {
    const stub = createBackHandle(false);
    const back = createRecordBackAction(stub.handle, 'company');

    expect(back.label()).toBe('Back to Companies');
    stub.setCanGoBack(true);
    expect(back.label()).toBe('Go back');
    back.goBack();

    expect(stub.goBack).toHaveBeenCalledOnce();
    expect(stub.replace).not.toHaveBeenCalled();
  });
});
