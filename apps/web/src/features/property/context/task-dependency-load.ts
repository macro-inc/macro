export type TaskDependencyLoad = {
  error: () => boolean;
  retrying?: () => boolean;
  appliesTo: (taskId: string) => boolean;
  refresh: () => Promise<void>;
};
