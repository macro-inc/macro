import { createBrowserChangesActions } from '@app/features/changes/browser-host';
import { ChangesProvider } from '@app/features/changes/changes';
import { Layer } from '@ui';
import { createMemo, type JSX } from 'solid-js';
import { PrPageProvider } from '../../context/pr-page-context';
import type { PrPageReadModel } from '../../context/pr-page-read-model';
import {
  createSamplePrPage,
  type PrSampleScenario,
} from '../../data/pr-page-samples';

export type PageChange = (page: PrPageReadModel) => PrPageReadModel;

/** Each preview owns a development-only source and an inert Changes host. */
export function SamplePreview(props: {
  scenario?: PrSampleScenario;
  change?: PageChange;
  reviewWrites?: boolean;
  omittedPatches?: 'none' | 'partial' | 'all';
  children: (page: () => PrPageReadModel) => JSX.Element;
}) {
  const source = createSamplePrPage(props.scenario ?? 'open');
  const { copyText } = createBrowserChangesActions();
  const changesSource = {
    ...source.changesSource,
    summary: () => {
      const summary = source.changesSource.summary();
      if (
        !summary?.changeset ||
        !props.omittedPatches ||
        props.omittedPatches === 'none'
      )
        return summary;
      return {
        ...summary,
        changeset: {
          ...summary.changeset,
          truncated: true,
          files: summary.changeset.files.map((file, index) => ({
            ...file,
            patchOmitted: props.omittedPatches === 'all' || index === 0,
          })),
        },
      };
    },
  };
  const page = createMemo(() => {
    const current = source.page();
    if (!current) throw new Error('PR gallery requires a sample page');
    const modified = {
      ...(props.change ? props.change(current) : current),
      changes: changesSource,
    };
    return props.reviewWrites === false
      ? { ...modified, viewedFiles: undefined }
      : modified;
  });
  const storage = {
    getItem: (_key: string) => null,
    setItem: (_key: string, _value: string) => undefined,
    removeItem: (_key: string) => undefined,
  };
  return (
    <PrPageProvider
      value={{
        ...source,
        page,
        changesSource,
        actions:
          props.reviewWrites === false
            ? {
                ...source.actions,
                markViewed: {
                  ...source.actions.markViewed,
                  available: () => false,
                },
                submitReview: {
                  ...source.actions.submitReview,
                  available: () => false,
                },
              }
            : source.actions,
      }}
    >
      <ChangesProvider
        context={{
          source: changesSource,
          host: {
            scopeKey: () => undefined,
            pullRequestUrl: () => undefined,
            openExternal: () => undefined,
            copyText,
            notify: () => undefined,
          },
        }}
        storage={storage}
      >
        <Layer depth={1}>{props.children(page)}</Layer>
      </ChangesProvider>
    </PrPageProvider>
  );
}
