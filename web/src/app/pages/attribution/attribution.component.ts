import { Component, OnInit, inject } from '@angular/core';
import { Title } from '@angular/platform-browser';
import { RouterLink } from '@angular/router';

interface InstitutionCredit {
  id: string;
  name: string;
  program: string;
  rights: string;
  url: string;
  urlLabel: string;
}

@Component({
  selector: 'app-attribution',
  standalone: true,
  imports: [RouterLink],
  template: `
    <div class="container attr-page">
      <header class="page-head">
        <h1>Attribution &amp; Rights</h1>
        <p class="lead">
          Curio is an independent, non-commercial discovery index aggregating open museum
          collections. It is not affiliated with, sponsored by, or endorsed by any participating
          institution.
        </p>
      </header>

      <section class="attr-section" aria-labelledby="sources-heading">
        <div class="section-head">
          <h2 id="sources-heading">Participating Collections</h2>
        </div>

        <div class="table-wrap">
          <table class="credit-table">
            <thead>
              <tr>
                <th>Institution</th>
                <th>Data Source</th>
                <th>Typical Rights</th>
                <th>Official Record</th>
              </tr>
            </thead>
            <tbody>
              @for (inst of institutions; track inst.id) {
                <tr>
                  <td>
                    <a
                      class="inst-link"
                      [routerLink]="['/collections']"
                      [queryParams]="{ source: inst.id }"
                    >
                      <span class="museum-dot" [class]="inst.id" aria-hidden="true"></span>
                      {{ inst.name }}
                    </a>
                  </td>
                  <td>{{ inst.program }}</td>
                  <td class="rights-cell">{{ inst.rights }}</td>
                  <td>
                    <a
                      class="ext-link"
                      [href]="inst.url"
                      target="_blank"
                      rel="noopener noreferrer"
                    >
                      {{ inst.urlLabel }}
                      <svg width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                        <path
                          d="M6 3.5H12.5V10M12.5 3.5L4 12"
                          stroke="currentColor"
                          stroke-width="1.5"
                          stroke-linecap="round"
                          stroke-linejoin="round"
                        />
                      </svg>
                    </a>
                  </td>
                </tr>
              }
            </tbody>
          </table>
        </div>
      </section>

      <section class="attr-section" aria-labelledby="rights-heading">
        <div class="section-head">
          <h2 id="rights-heading">Rights, Licensing &amp; Citations</h2>
        </div>

        <dl class="rights-list">
          <div class="rights-row">
            <dt><span class="pd-mark">CC0 / Public Domain</span></dt>
            <dd>
              Works marked <span class="pd-mark">CC0</span> or
              <span class="pd-mark">Public Domain</span> are designated by the source institution
              as free of known copyright restrictions. Attribution to the holding museum is still
              good archival practice.
            </dd>
          </div>
          <div class="rights-row">
            <dt>CC BY / CC BY-SA / CC BY-NC</dt>
            <dd>
              Creative Commons licensed works require attribution to the rights holder and museum,
              and may restrict derivative works or commercial use depending on the license shown on
              the object plaque.
            </dd>
          </div>
          <div class="rights-row">
            <dt>In Copyright / Rights Unknown</dt>
            <dd>
              Some catalog records remain under copyright or have undetermined rights status.
              Curio links directly to the canonical museum record so you can check permissions
              with the institution before reproduction.
            </dd>
          </div>
          <div class="rights-row">
            <dt>Verification &amp; Ownership</dt>
            <dd>
              All artwork, photography, 3D volumetric scans, and catalog descriptions remain the
              property of their respective museums and rights holders. Always confirm rights on
              the source institution's page before commercial publication.
            </dd>
          </div>
        </dl>
      </section>
    </div>
  `,
  styles: `
    .attr-page {
      padding-top: 36px;
      padding-bottom: 80px;
    }

    .page-head {
      margin-bottom: 40px;
      padding-bottom: 24px;
      border-bottom: 1px solid var(--border);

      h1 {
        font-family: var(--font-serif);
        font-size: var(--text-headline);
        font-weight: 400;
        line-height: 1.08;
        letter-spacing: -0.015em;
        margin: 0 0 12px;
      }

      .lead {
        margin: 0;
        font-size: var(--text-body);
        color: var(--ink-muted);
        max-width: 62ch;
      }
    }

    .attr-section {
      margin-bottom: 48px;

      &:last-child {
        margin-bottom: 0;
      }
    }

    .section-head {
      margin-bottom: 16px;

      h2 {
        font-family: var(--font-serif);
        font-size: var(--text-title);
        font-weight: 400;
        line-height: 1.2;
        margin: 0;
      }
    }

    .table-wrap {
      overflow-x: auto;
    }

    .credit-table {
      width: 100%;
      border-collapse: collapse;
      font-size: var(--text-meta);

      th,
      td {
        text-align: left;
        padding: 13px 16px 13px 0;
        border-bottom: 1px solid var(--border);
        vertical-align: top;
      }

      th {
        font-size: var(--text-label);
        font-weight: 500;
        color: var(--ink-faint);
        border-top: 1px solid var(--border);
      }

      td:last-child,
      th:last-child {
        padding-right: 0;
      }
    }

    .inst-link {
      display: inline-flex;
      align-items: center;
      gap: 8px;
      font-weight: 500;
      color: var(--ink);

      &:hover {
        text-decoration: underline;
        text-decoration-color: var(--border-strong);
      }
    }

    .rights-cell {
      color: var(--ink-muted);
    }

    .ext-link {
      display: inline-flex;
      align-items: center;
      gap: 5px;
      color: var(--ink-muted);
      white-space: nowrap;

      &:hover {
        color: var(--accent);
        text-decoration: underline;
        text-decoration-color: var(--accent-border);
      }
    }

    .rights-list {
      margin: 0;
      border-top: 1px solid var(--border);
    }

    .rights-row {
      display: grid;
      grid-template-columns: 220px minmax(0, 1fr);
      gap: 12px 32px;
      padding: 16px 0;
      border-bottom: 1px solid var(--border);

      dt {
        font-size: var(--text-meta);
        font-weight: 500;
        color: var(--ink);
      }

      dd {
        margin: 0;
        font-size: var(--text-meta);
        line-height: 1.55;
        color: var(--ink-muted);
        max-width: 65ch;
      }
    }

    .pd-mark {
      color: var(--pd-ink);
      font-weight: 500;
    }

    @media (max-width: 720px) {
      .attr-page {
        padding-top: 24px;
        padding-bottom: 56px;
      }

      .credit-table {
        thead {
          display: none;
        }

        tbody,
        tr,
        td {
          display: block;
          width: 100%;
        }

        tr {
          padding: 14px 0;
          border-bottom: 1px solid var(--border);

          &:first-child {
            border-top: 1px solid var(--border);
          }
        }

        td {
          padding: 2px 0;
          border-bottom: none;
        }

        td:first-child {
          margin-bottom: 4px;
        }

        td:last-child {
          margin-top: 6px;
        }
      }

      .rights-row {
        grid-template-columns: 1fr;
        gap: 6px;
      }
    }
  `,
})
export class AttributionComponent implements OnInit {
  private readonly title = inject(Title);

  readonly institutions: InstitutionCredit[] = [
    {
      id: 'nasm',
      name: 'National Air and Space Museum',
      program: 'Smithsonian Open Access API & Voyager 3D',
      rights: 'CC0 (Open Access) & Rights Restricted',
      url: 'https://www.si.edu/openaccess',
      urlLabel: 'si.edu/openaccess',
    },
    {
      id: 'nmah',
      name: 'National Museum of American History',
      program: 'Smithsonian Open Access API',
      rights: 'CC0 (Open Access) & Rights Restricted',
      url: 'https://www.si.edu/openaccess',
      urlLabel: 'si.edu/openaccess',
    },
    {
      id: 'chndm',
      name: 'Cooper Hewitt, Smithsonian Design Museum',
      program: 'Smithsonian Open Access API',
      rights: 'CC0 (Open Access) & Rights Restricted',
      url: 'https://www.si.edu/openaccess',
      urlLabel: 'si.edu/openaccess',
    },
    {
      id: 'nmnh',
      name: 'National Museum of Natural History',
      program: 'Smithsonian Open Access API (Mineral Sciences & Paleobiology)',
      rights: 'CC0 (Open Access) & Rights Restricted',
      url: 'https://www.si.edu/openaccess',
      urlLabel: 'si.edu/openaccess',
    },
    {
      id: 'met',
      name: 'The Metropolitan Museum of Art',
      program: 'The Metropolitan Museum of Art Open Access API',
      rights: 'CC0 Public Domain',
      url: 'https://www.metmuseum.org/about-the-met/policies-and-documents/open-access',
      urlLabel: 'metmuseum.org',
    },
    {
      id: 'mia',
      name: 'Minneapolis Institute of Art',
      program: 'Minneapolis Institute of Art Open Access Collection',
      rights: 'Public Domain & In Copyright',
      url: 'https://new.artsmia.org/art-artists/open-access',
      urlLabel: 'artsmia.org',
    },
    {
      id: 'aic',
      name: 'Art Institute of Chicago',
      program: 'Art Institute of Chicago API',
      rights: 'CC0 Public Domain & In Copyright',
      url: 'https://www.artic.edu/open-access/public-api',
      urlLabel: 'artic.edu',
    },
    {
      id: 'cma',
      name: 'Cleveland Museum of Art',
      program: 'Cleveland Museum of Art Open Access API',
      rights: 'CC0 Public Domain & In Copyright',
      url: 'https://www.clevelandart.org/open-access',
      urlLabel: 'clevelandart.org',
    },
    {
      id: 'va',
      name: 'Victoria and Albert Museum',
      program: 'Victoria and Albert Museum Collections API',
      rights: 'CC BY / Public Domain / In Copyright',
      url: 'https://developers.vam.ac.uk/',
      urlLabel: 'developers.vam.ac.uk',
    },
    {
      id: 'smg',
      name: 'Science Museum Group',
      program: 'Science Museum Group Collection Open Data',
      rights: 'CC BY / CC BY-NC / Public Domain',
      url: 'https://collection.sciencemuseumgroup.org.uk/about',
      urlLabel: 'sciencemuseumgroup.org.uk',
    },
  ];

  ngOnInit(): void {
    this.title.setTitle('Attribution & Rights — Curio');
  }
}
