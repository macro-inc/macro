/** Customers columns, shared by the rows and header so their tracks line up. */
export function companyGridTemplate(hideIndicator: boolean) {
  return {
    'grid-template-columns': [
      ...(hideIndicator ? [] : ['1rem']),
      'minmax(0, 100%)',
      'var(--company-col-timestamp, 7rem)',
    ].join(' '),
    'grid-template-areas': `"${[
      ...(hideIndicator ? [] : ['indicator']),
      'content',
      'timestamp',
    ].join(' ')}"`,
  };
}
