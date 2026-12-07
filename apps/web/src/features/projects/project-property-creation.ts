import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { triggerFocusNewElement } from '@core/directive/focusInput';
import { lazyNamed } from '@core/util/lazyNamed';
import type {
  CreatedEntity,
  EntityCreation,
} from '@property/editors/selectors/types';
import { queryClient } from '@queries/client';
import { getGraphqlSoupCacheHost } from '@service-storage/graphql-soup';
import { initiativeClient } from '@service-storage/initiative';
import { openDialog } from '@ui';
import type { Owner } from 'solid-js';
import type { ProjectDetail } from './core/project';
import { NEW_PROJECT_NAME_SELECTOR } from './new-project-name-focus';
import type { ProjectComposerDraft } from './primitives/create-project';
import { createProjectMutation } from './queries/create-project';

const CreateProjectDialog = lazyNamed(
  () => import('./create-project-dialog'),
  'CreateProjectDialog'
);

const created = (project: ProjectDetail): CreatedEntity => ({
  id: project.id,
  entity_type: 'INITIATIVE',
  name: project.name,
});

/**
 * Creating a project from a task's Project picker, through the same create
 * as the project composer. A typed name creates the project at once, shared
 * with the team as the composer starts; New project opens the composer.
 */
export function useProjectPropertyCreation(options: {
  /** Owns the composer dialog: the property's pill, which outlives the picker. */
  owner: Owner | null;
  /** Selects the project the composer created. */
  onComposerCreated: (project: CreatedEntity) => void;
}): EntityCreation {
  const create = createProjectMutation(
    initiativeClient,
    queryClient,
    useUserId(),
    getGraphqlSoupCacheHost
  );
  return {
    label: () => t('create.newProject'),
    namedLabel: (name) => t('create.pickerCreateProjectNamed', { name }),
    createNamed: async (name) => {
      try {
        return created(
          await create.mutateAsync({
            name,
            description: '',
            shareWithTeam: true,
            properties: [],
          })
        );
      } catch (error) {
        toast.failure(t('create.couldNotCreateProject'), {
          subtext: error instanceof Error ? error.message : undefined,
        });
        return undefined;
      }
    },
    // On touch the tap raises the keyboard for the name field to come.
    openComposer: () => {
      triggerFocusNewElement(NEW_PROJECT_NAME_SELECTOR, { touchOnly: true });
      openComposer();
    },
  };

  // A failed create opens the composer again with its draft and the reason.
  function openComposer(initialDraft?: ProjectComposerDraft) {
    openDialog(
      CreateProjectDialog,
      {
        initialDraft,
        onCreated: (project: ProjectDetail) =>
          options.onComposerCreated(created(project)),
        onFailed: openComposer,
      },
      { owner: options.owner }
    );
  }
}
