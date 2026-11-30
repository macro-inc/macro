import type { JSX } from 'solid-js';

/** App-owned capabilities shared by the explicit desktop and mobile views. */
export type PrPageViewProps = {
  hosted?: boolean;
  onBack?: () => void;
  onAskMacro?: () => void;
  fileMenu?: JSX.Element;
  /** Production-owned linked sessions; absent in samples and gallery views. */
  agentSessions?: (onOpen?: () => void) => JSX.Element;
  share: () => void;
  shareEnabled?: boolean;
  shareModal?: JSX.Element;
  onTask: (id: string, event: MouseEvent) => void;
};
