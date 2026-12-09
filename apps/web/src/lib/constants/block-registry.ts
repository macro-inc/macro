/** Block types accepted by the application. Keep this module free of BlockLoader imports. */
export const BlockRegistry = [
  'call',
  'calendar',
  'chat',
  'database',
  // A questionnaire whose answers are rows of a database table.
  'form',
  'write',
  'pdf',
  'md',
  'code',
  'image',
  'canvas',
  'spreadsheet',
  // PowerPoint presentations, edited in the browser.
  'pptx',
  // Photoshop documents, edited in the browser.
  'psd',
  // Figma files, viewed in the browser.
  'fig',
  // An agent-written HTML page, shown in Macro's frame.
  'artifact',
  // Illustrator files, edited in the browser.
  'ai',
  'channel',
  'project',
  'unknown',
  'video',
  'email',
  'contact',
  'company',
  'routine',
  'pr',
  'agent',
  // A task project (`project` is a folder).
  'initiative',
  // A CRM pipeline, shown in the Customers view.
  'pipeline',
] as const;

/** Aliases for block types that share a concrete block implementation. */
export const BlockAliasRegistry = [
  'csv',
  'task',
  'snippet',
  'skill',
  // A slide deck: a canvas opened as its slides.
  'slides',
] as const;
