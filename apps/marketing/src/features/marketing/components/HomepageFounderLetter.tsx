import avatarJacob from '../../../assets/people/jacob.webp';
import './homepage/homepage-founder-letter.css';

export function HomepageFounderLetter() {
  return (
    <section
      class="homepage-founder-letter"
      aria-label="A note from our founder"
    >
      <div class="homepage-founder-letter-body">
        <p>
          At our last company, context was scattered across Slack, email, docs,
          and a dozen SaaS apps held together with MCP. It was a mess.
        </p>
        <p>
          We built Macro to be one{' '}
          <a
            href="https://github.com/macro-inc/macro"
            target="_blank"
            rel="noreferrer"
          >
            open source
          </a>{' '}
          system for the whole company, to save money and keep everything in one
          place.
        </p>
      </div>
      <footer class="homepage-founder-letter-signature">
        <img
          src={avatarJacob}
          alt=""
          width="34"
          height="34"
          loading="lazy"
          decoding="async"
        />
        <div class="homepage-founder-letter-author">
          <span class="homepage-founder-letter-name">Jacob Beckerman</span>
          <span>Co-Founder &amp; CEO, Macro</span>
        </div>
      </footer>
    </section>
  );
}
