import type {
  EventReplacementPreview,
  EventReplacementRequest,
} from '../core/event-replacement';

/** Provider-independent operations required by the replacement confirmation controller. */
export interface EventReplacementSource {
  prepare(request: EventReplacementRequest): Promise<EventReplacementPreview>;
  confirm(operationId: string): Promise<EventReplacementPreview>;
  status(operationId: string): Promise<EventReplacementPreview>;
  discard(operationId: string): Promise<void>;
}

/**
 * A replacement step that failed, with the provider's own explanation when
 * it gave one; the dialog says which step it was in the interface language.
 */
export interface EventReplacementError {
  step: 'prepare' | 'confirm' | 'check';
  detail?: string;
}

/** Presentation contract; the view owns the reactive controller and production source. */
export interface EventReplacementController {
  open(): boolean;
  close(): void;
  pending(): boolean;
  error(): EventReplacementError | undefined;
  preview(): EventReplacementPreview | undefined;
  confirmationAttempted(): boolean;
  start(request: EventReplacementRequest): Promise<void>;
  prepare(): Promise<void>;
  confirm(): Promise<void>;
  check(): Promise<void>;
}
