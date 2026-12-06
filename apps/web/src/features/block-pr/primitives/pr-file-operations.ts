import { t } from '@app/lib/i18n';
import type { FileOperation } from '@components/app/split-layout/components/SplitFileMenu';
import { toast } from '@core/component/Toast/Toast';
import { openExternalUrl } from '@core/util/url';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import GitBranch from '@icon/system/regular/git-branch.svg';
import Link from '@icon/system/regular/link.svg';
import type { Accessor } from 'solid-js';
import type { PrForeignEntityData } from '../data/queries';
import { prHtmlUrl } from '../util/prKey';
import type { PrActions } from './create-pr-actions';

/** Menu copy rows close with no toast; failures toast. */
async function copyToClipboard(text: string, failure: string) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    toast.failure(failure);
    return false;
  }
}

/**
 * A pull request's "…" menu: the state changes it offers now (Merge only
 * once checks pass and no conflict is known, as on the header button), its
 * GitHub link, and its branch.
 */
export function usePrFileOperations(
  detail: Accessor<PrForeignEntityData | undefined>,
  actions: PrActions
): Accessor<FileOperation[]> {
  return () => {
    const data = detail();
    if (!data) return [];
    const githubUrl = data.pullRequest.url || prHtmlUrl(data.prRef);
    const operations: FileOperation[] = actions
      .all()
      .filter((action) => !action.disabledReason)
      .map((action) => ({
        id: `pr-lifecycle-${action.key}`,
        label: action.label,
        icon: action.icon,
        action: action.run,
      }));

    operations.push(
      {
        group: 'sharing',
        label: t('entityActions.copyGithubLink'),
        icon: Link,
        copy: true,
        action: () =>
          copyToClipboard(
            githubUrl,
            t('entityActions.toastGithubLinkCopyFailed')
          ),
      },
      {
        group: 'sharing',
        label: t('entityActions.openOnGitHub'),
        icon: ArrowSquareOutIcon,
        action: () => openExternalUrl(githubUrl),
      }
    );
    const headBranch = data.headBranch;
    if (headBranch) {
      operations.push({
        group: 'sharing',
        label: t('entityActions.copyBranchName'),
        icon: GitBranch,
        copy: true,
        action: () =>
          copyToClipboard(
            headBranch,
            t('entityActions.toastCopyFailed', { count: 1 })
          ),
      });
    }
    return operations;
  };
}
