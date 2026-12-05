import { describe, expect, it } from 'vitest';
import { prepareMailBody } from './mail-body';

const html =
  '<table width="560"><tr><td><img src="https://images.example.com/hero.png" alt="Hero">' +
  '<p style="background:url(https://images.example.com/bg.png)">Spend is up.</p></td></tr></table>' +
  '<div class="gmail_quote">On Monday, Atlas wrote:<blockquote>Add NAT?</blockquote></div>';
const replylessHtml =
  '<table width="560"><tr><td><img src="https://images.example.com/hero.png" alt="Hero">' +
  '<p style="background:url(https://images.example.com/bg.png)">Spend is up.</p></td></tr></table>';

describe('mail body', () => {
  it('renders HTML with every remote image blocked and the quote folded', () => {
    const folded = prepareMailBody(
      { html, replylessHtml, text: 'Spend is up.' },
      false
    );
    const unfolded = prepareMailBody(
      { html, replylessHtml, text: 'Spend is up.' },
      true
    );

    expect(folded?.kind).toBe('html');
    expect(folded?.html).toContain('Spend is up.');
    expect(folded?.html).not.toContain('images.example.com');
    expect(folded?.html).not.toContain('Add NAT?');
    expect(folded?.hasHiddenContent).toBe(true);
    expect(unfolded?.html).toContain('Add NAT?');
    expect(unfolded?.html).not.toContain('images.example.com');
  });

  it('leaves a message without HTML to its plain text', () => {
    expect(prepareMailBody({ text: 'Spend is up.' }, false)).toBeUndefined();
    expect(
      prepareMailBody({ html: '  ', text: 'Spend is up.' }, false)
    ).toBeUndefined();
  });
});
