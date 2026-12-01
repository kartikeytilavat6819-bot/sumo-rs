import { Icon } from './Icon';

const CHECKS = [
  {
    title: 'Crosswalk and signal visibility',
    source: 'Federal MUTCD',
    edition: '11th Edition · Revision 1',
    section: 'Part 3 · catalog mapping pending',
    applicability: 'Signalized intersection',
    severity: 'warning',
    href: 'https://mutcd.fhwa.dot.gov/kno_11th_Editionr1.htm',
  },
  {
    title: 'Massachusetts amendments',
    source: 'MassDOT',
    edition: 'January 2026',
    section: 'Amendments · catalog mapping pending',
    applicability: 'Massachusetts public roads',
    severity: 'warning',
    href: 'https://www.mass.gov/lists/mutcd-massachusetts-amendments',
  },
  {
    title: 'Cross-section and roadside elements',
    source: 'MassDOT PDDG',
    edition: 'Current public edition',
    section: 'Chapter 5',
    applicability: 'MassDOT highway projects',
    severity: 'warning',
    href: 'https://www.mass.gov/info-details/pddg-chapter-5-cross-section-roadside-elements',
  },
  {
    title: 'Bus stop placement and accessibility',
    source: 'MBTA',
    edition: 'Bus Stop Planning & Design Guide',
    section: 'Stop placement · catalog mapping pending',
    applicability: 'MBTA stop areas',
    severity: 'warning',
    href: 'https://cdn.mbta.com/sites/default/files/engineering/001-design-standards-and-guidelines/2018-04-01-bus-stop-planning-and-design-guide.pdf',
  },
];

export function StandardsPanel() {
  return (
    <div className="panel-stack">
      <div className="panel-intro">
        <span className="eyebrow">Public source registry</span>
        <h2>Standards</h2>
        <p>Source-linked placeholders for the future rule engine. Nothing has been evaluated.</p>
      </div>

      <div className="status-grid" aria-label="Standards evaluation summary">
        <div><strong>0</strong><span>Evaluated</span></div>
        <div><strong>0</strong><span>Warnings</span></div>
        <div><strong>0</strong><span>Exceptions</span></div>
        <div><strong>4</strong><span>Not evaluated</span></div>
      </div>

      <div className="standards-list">
        {CHECKS.map((check) => (
          <article className="standard-card" key={check.title}>
            <div className="standard-card-heading">
              <span className="status-badge status-pending">Not evaluated</span>
              <a href={check.href} target="_blank" rel="noreferrer" aria-label={`Open ${check.source} source`}>
                <Icon name="external" size={15} />
              </a>
            </div>
            <h3>{check.title}</h3>
            <dl>
              <div><dt>Source</dt><dd>{check.source}</dd></div>
              <div><dt>Edition</dt><dd>{check.edition}</dd></div>
              <div><dt>Section</dt><dd>{check.section}</dd></div>
              <div><dt>Applicability</dt><dd>{check.applicability}</dd></div>
              <div><dt>Severity</dt><dd>{check.severity}</dd></div>
            </dl>
          </article>
        ))}
      </div>
      <p className="fine-print">This scaffold does not claim full or partial standards compliance.</p>
    </div>
  );
}
