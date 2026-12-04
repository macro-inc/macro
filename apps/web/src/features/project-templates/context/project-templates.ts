import type { Property } from '@property/types';
import type { Accessor } from 'solid-js';
import type { TemplateContents } from '../../templates/core/contents';
import type {
  ProjectTemplateContents,
  SavedProjectTemplate,
} from '../core/template';

export type TaskTemplateChoice = {
  teamId?: string | null;
  id: string;
  name: string;
  contents: TemplateContents;
};
export type ProjectTemplateSource = {
  templates: Accessor<readonly SavedProjectTemplate[]>;
  loading: Accessor<boolean>;
  error: Accessor<boolean>;
  hasMore: Accessor<boolean>;
  loadingMore: Accessor<boolean>;
  loadMore(): Promise<unknown>;
  findById(id: string): Promise<SavedProjectTemplate | undefined>;
  refresh(): Promise<unknown>;
};

/** The composer consumes domain capabilities, never service clients. */
export type ProjectTemplates = {
  enabled: Accessor<boolean>;
  userId: Accessor<string | undefined>;
  team: Accessor<{ id: string; name: string } | undefined>;
  source(open: Accessor<boolean>): ProjectTemplateSource;
  editorSources(): {
    templates: {
      items: Accessor<readonly TaskTemplateChoice[]>;
      loading: Accessor<boolean>;
      error: Accessor<boolean>;
      refresh(): Promise<unknown>;
    };
    properties: Accessor<readonly Property[]>;
    loading: Accessor<boolean>;
  };
  save(input: {
    id?: string;
    creationId: string;
    revision?: number;
    name: string;
    teamId: string | null;
    contents: ProjectTemplateContents;
  }): Promise<SavedProjectTemplate>;
  remove(template: SavedProjectTemplate): Promise<void>;
  capture(projectId: string): Promise<ProjectTemplateContents>;
};

/** A separate editing session hosted by the ordinary project form. */
export type ProjectTemplateEditorSession = {
  mode: 'new' | 'editing';
  name: Accessor<string>;
  teamId: Accessor<string | null>;
  team: ProjectTemplates['team'];
  saving: Accessor<boolean>;
  definitions: readonly Property[];
  tasks: Accessor<ProjectTemplateContents['starterTasks']>;
  taskTemplates: ReturnType<ProjectTemplates['editorSources']>['templates'];
  taskProperties: ReturnType<ProjectTemplates['editorSources']>['properties'];
  setName(name: string): void;
  setTeamId(id: string | null): void;
  setTasks(tasks: ProjectTemplateContents['starterTasks']): void;
  onReady?(read: () => TemplateContents): void;
  remove?(): void;
  save(contents: TemplateContents): Promise<void>;
};
