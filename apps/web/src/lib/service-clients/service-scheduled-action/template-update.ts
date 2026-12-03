import type {
  ActionConfigurationUpdate,
  RoutineTemplate,
} from './generated/schemas';

// Hand-written until the scheduler's OpenAPI document has the template update
// routes; replace these with the generated types then.

/** A shared routine's template, with the version each publish bumps. */
export type VersionedRoutineTemplate = RoutineTemplate & { version: number };

/**
 * A newer version of the template a routine was made from, offered to the
 * routine's owner: the template now, and as it was at the version the
 * routine last took (null for templates shared before versions).
 */
export type RoutineTemplateUpdate = {
  template: VersionedRoutineTemplate;
  previous: VersionedRoutineTemplate | null;
  accepted_version: number | null;
  ignored_version: number | null;
};

/** `GET /scheduled-actions/{id}/template-update`. */
export type TemplateUpdateResponse = { update: RoutineTemplateUpdate | null };

/** `POST /scheduled-actions/{id}/template-update/ignore`. */
export type IgnoreTemplateUpdate = { version: number };

/** `POST /scheduled-actions/{id}/template-update/accept`. */
export type AcceptTemplateUpdate = {
  version: number;
  routine: ActionConfigurationUpdate;
};
