import { DatePipe, DecimalPipe } from '@angular/common';
import { Component, OnInit, inject, signal } from '@angular/core';
import { Title } from '@angular/platform-browser';
import { RouterLink } from '@angular/router';
import { SourceIngestionStatus } from '../../models/curio.models';
import { CurioApiService } from '../../services/curio-api.service';

@Component({
  selector: 'app-status',
  standalone: true,
  imports: [DatePipe, DecimalPipe, RouterLink],
  template: `
    <div class="container status-page">
      <header class="page-head">
        <h1>Ingestion Status</h1>
        <p class="muted">Active object counts, media health, and latest sync runs per museum.</p>
      </header>

      @if (loading()) {
        <p class="muted">Loading status...</p>
      } @else {
        <div class="table-wrap">
          <table class="status-table">
            <thead>
              <tr>
                <th>Museum</th>
                <th class="num">Objects</th>
                <th class="num">Images</th>
                <th class="num">3D</th>
                <th class="num">Broken Media</th>
                <th>Latest Run</th>
              </tr>
            </thead>
            <tbody>
              @for (s of sources(); track s.source_id) {
                <tr>
                  <td>
                    <a
                      class="source-link"
                      [routerLink]="['/collections']"
                      [queryParams]="{ source: s.source_id }"
                    >
                      <span class="museum-dot" [class]="s.source_id" aria-hidden="true"></span>
                      {{ s.display_name }}
                    </a>
                    <div class="sub">{{ s.source_id.toUpperCase() }}</div>
                  </td>
                  <td class="num tabular">{{ s.object_count | number }}</td>
                  <td class="num tabular">{{ s.with_image_count | number }}</td>
                  <td class="num tabular">{{ s.with_3d_count | number }}</td>
                  <td class="num tabular" [class.warn]="s.broken_media_pct > 0">
                    {{ s.broken_media_pct | number:'1.1-1' }}%
                  </td>
                  <td>
                    @if (s.latest_run; as run) {
                      <div class="run-line">
                        <span
                          class="run-status"
                          [class.ok]="run.status === 'completed'"
                          [class.err]="run.status === 'failed'"
                        >
                          {{ run.status }}
                        </span>
                        <span>{{ run.mode }}</span>
                        <span class="sub tabular">{{ run.started_at | date:'short' }}</span>
                      </div>
                      <div class="sub tabular">
                        {{ run.fetched_count }} fetched, {{ run.inserted_count }} new,
                        {{ run.unchanged_count }} unchanged, {{ run.failed_count }} failed
                      </div>
                    } @else {
                      <span class="sub">No runs yet</span>
                    }
                  </td>
                </tr>
              }
            </tbody>
          </table>
        </div>
      }
    </div>
  `,
  styles: `
    .status-page {
      padding-top: 36px;
      padding-bottom: 72px;
    }

    .page-head {
      margin-bottom: 32px;

      h1 {
        font-family: var(--font-serif);
        font-size: var(--text-headline);
        font-weight: 400;
        line-height: 1.1;
        letter-spacing: -0.015em;
        margin: 0 0 8px;
      }

      p {
        margin: 0;
      }
    }

    .table-wrap {
      overflow-x: auto;
    }

    .status-table {
      width: 100%;
      border-collapse: collapse;
      font-size: 14px;

      th {
        text-align: left;
        font-size: 12px;
        font-weight: 500;
        color: var(--ink-faint);
        padding: 10px 14px 10px 0;
        border-bottom: 1px solid var(--border-strong);
      }

      td {
        padding: 16px 14px 16px 0;
        border-bottom: 1px solid var(--border);
        vertical-align: top;
      }

      .num {
        text-align: right;
        padding-right: 24px;
      }
    }

    .source-link {
      display: inline-flex;
      align-items: center;
      gap: 8px;
      font-weight: 500;

      &:hover {
        text-decoration: underline;
      }
    }

    .warn {
      color: var(--warn-ink);
      font-weight: 500;
    }

    .sub {
      font-size: 12.5px;
      color: var(--ink-faint);
      margin-top: 2px;
    }

    .run-line {
      display: flex;
      flex-wrap: wrap;
      align-items: baseline;
      gap: 8px;
    }

    .run-status {
      font-weight: 500;
      text-transform: capitalize;
      color: var(--ink-muted);

      &.ok {
        color: var(--pd-ink);
      }

      &.err {
        color: var(--error-ink);
      }
    }

    .muted {
      color: var(--ink-muted);
    }
  `,
})
export class StatusComponent implements OnInit {
  private readonly api = inject(CurioApiService);
  private readonly title = inject(Title);

  readonly sources = signal<SourceIngestionStatus[]>([]);
  readonly loading = signal(true);

  ngOnInit(): void {
    this.title.setTitle('Status — Curio');
    this.api.getIngestionStatus().subscribe({
      next: (list) => {
        this.sources.set(list);
        this.loading.set(false);
      },
      error: () => this.loading.set(false),
    });
  }
}
