export type TaskDependencyLoad = {
  error: () => boolean;
  appliesTo: (taskId: string) => boolean;
  refresh: () => Promise<void>;
};
