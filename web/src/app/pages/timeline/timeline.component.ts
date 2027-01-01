import { Component, DestroyRef, HostListener, OnInit, computed, inject, signal } from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { FormsModule } from '@angular/forms';
import { ActivatedRoute, Router, RouterLink } from '@angular/router';
import { ObjectCardComponent } from '../../components/object-card.component';
import {
  ObjectSummary,
  TimelineEraBucket,
  TimelineResponse,
  museumName,
} from '../../models/curio.models';
import { CurioApiService } from '../../services/curio-api.service';

@Component({
  selector: 'app-timeline',
  standalone: true,
  imports: [FormsModule, RouterLink, ObjectCardComponent],
  template: `
    <div class="container tl-page">
      <header class="tl-head">
        <div class="tl-head-main">
          <h1>Through the Centuries</h1>
          @if (data(); as d) {
            <p class="tl-sub">
              <span class="tabular">{{ formatSpan(d.from, d.to) }}</span>
              @if (activeEraLabel(); as eraName) {
                <span class="sep" aria-hidden="true">·</span>
                <span>{{ eraName }}</span>
              }
              <span class="sep" aria-hidden="true">·</span>
              <span class="tabular">{{ d.total_in_window.toLocaleString() }} works</span>
              across
              <span class="tabular">{{ d.museums.length }}</span>
              {{ d.museums.length === 1 ? 'museum' : 'museums' }}
            </p>
          } @else {
            <p class="tl-sub">
              Compare art, design, natural history, and invention created in the same era across ten museum collections.
            </p>
          }
        </div>

        @if (data(); as d) {
          <a
            class="btn-secondary tl-browse-link"
            [routerLink]="['/collections']"
            [queryParams]="{ year_min: d.from, year_max: d.to, sort: 'oldest' }"
          >
            Browse all {{ d.total_in_window.toLocaleString() }} in Collections
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
              <path d="M3 8h10M9 4l4 4-4 4" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </a>
        }
      </header>

      <!-- Archival Chronology Scrubber -->
      <section class="ruler-section" aria-label="Historical eras">
        <div class="ruler-bar" role="tablist" aria-label="Select historical era">
          @for (era of eras(); track era.slug) {
            <button
              type="button"
              role="tab"
              class="era-cell"
              [class.active]="isEraActive(era)"
              [attr.aria-selected]="isEraActive(era)"
              (click)="selectEra(era)"
            >
              <span class="era-bars" aria-hidden="true">
                <span class="era-fill" [style.height.%]="barHeight(era.count)"></span>
              </span>
              <span class="era-short tabular">{{ era.short_label }}</span>
              <span class="era-name">{{ era.label }}</span>
              <span class="era-count tabular">{{ era.count.toLocaleString() }}</span>
            </button>
          }
        </div>

        <!-- Ledger Controls: Era Step + Custom Year Window + View Mode -->
        <div class="ledger-row">
          <div class="view-tabs" role="tablist" aria-label="Timeline layout">
            <button
              type="button"
              role="tab"
              class="ledger-tab"
              [class.active]="viewMode() === 'wings'"
              [attr.aria-selected]="viewMode() === 'wings'"
              (click)="viewMode.set('wings')"
            >
              Parallel wings
            </button>
            <button
              type="button"
              role="tab"
              class="ledger-tab"
              [class.active]="viewMode() === 'stream'"
              [attr.aria-selected]="viewMode() === 'stream'"
              (click)="viewMode.set('stream')"
            >
              Chronological stream
            </button>
          </div>

          <form class="range-form" (ngSubmit)="applyCustomRange()">
            <label class="range-field">
              <span>From</span>
              <input
                type="number"
                name="yearFrom"
                [(ngModel)]="customFrom"
                min="-4000"
                max="2030"
                placeholder="-500"
                class="tabular"
                aria-label="Start year (use negative for BCE)"
              />
            </label>
            <span class="range-dash" aria-hidden="true">–</span>
            <label class="range-field">
              <span>To</span>
              <input
                type="number"
                name="yearTo"
                [(ngModel)]="customTo"
                min="-4000"
                max="2030"
                placeholder="1900"
                class="tabular"
                aria-label="End year (use negative for BCE)"
              />
            </label>
            <button type="submit" class="btn-secondary range-apply">Jump</button>

            <div class="step-group" aria-label="Step between eras">
              <button
                type="button"
                class="step-btn"
                [disabled]="!canStepPrev()"
                (click)="stepEra(-1)"
                aria-label="Previous era"
                title="Previous era (Left arrow)"
              >
                <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                  <path d="M10 3.5 5.5 8l4.5 4.5" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
              <button
                type="button"
                class="step-btn"
                [disabled]="!canStepNext()"
                (click)="stepEra(1)"
                aria-label="Next era"
                title="Next era (Right arrow)"
              >
                <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                  <path d="M6 3.5 10.5 8 6 12.5" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
            </div>
          </form>
        </div>
      </section>

      @if (error()) {
        <div class="tl-state" role="alert">
          <p>{{ error() }}</p>
          <button type="button" class="btn-secondary" (click)="reload()">Try again</button>
        </div>
      } @else if (loading() && !data()) {
        <div class="tl-lanes" aria-busy="true" aria-label="Loading timeline">
          @for (s of [1, 2, 3]; track s) {
            <div class="lane-skeleton">
              <div class="skel-bar"></div>
              <div class="lane-grid">
                <div class="skel-card"></div>
                <div class="skel-card"></div>
                <div class="skel-card"></div>
              </div>
            </div>
          }
        </div>
      } @else if (data(); as d) {
        @if (d.museums.length === 0) {
          <div class="tl-state">
            <h2>No dated works in {{ formatSpan(d.from, d.to) }}</h2>
            <p>Try widening the year window or selecting one of the historical eras above.</p>
            <button type="button" class="btn-secondary" (click)="resetToDefault()">
              Return to 1850–1899
            </button>
          </div>
        } @else if (viewMode() === 'wings') {
          <div class="tl-lanes" [class.is-refreshing]="loading()">
            @for (lane of d.museums; track lane.source_id) {
              <section class="museum-lane" [attr.aria-label]="displayMuseum(lane.source_id, lane.source_name)">
                <div class="lane-head">
                  <div class="lane-title">
                    <span class="museum-dot" [class]="lane.source_id" aria-hidden="true"></span>
                    <h2>{{ displayMuseum(lane.source_id, lane.source_name) }}</h2>
                    <span class="lane-count tabular">
                      {{ lane.total_count.toLocaleString() }} {{ lane.total_count === 1 ? 'work' : 'works' }}
                    </span>
                  </div>
                  <a
                    class="lane-more"
                    [routerLink]="['/collections']"
                    [queryParams]="{
                      source: lane.source_id,
                      year_min: d.from,
                      year_max: d.to,
                      sort: 'oldest'
                    }"
                  >
                    View all
                    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                      <path d="M3 8h10M9 4l4 4-4 4" stroke-linecap="round" stroke-linejoin="round" />
                    </svg>
                  </a>
                </div>

                <div class="lane-grid">
                  @for (item of lane.items; track item.id) {
                    <app-object-card [item]="item" />
                  }
                </div>
              </section>
            }
          </div>
        } @else {
          <div class="tl-stream" [class.is-refreshing]="loading()">
            @for (group of chronologicalGroups(); track group.yearLabel) {
              <section class="year-band">
                <div class="year-marker">
                  <span class="year-num tabular">{{ group.yearLabel }}</span>
                </div>
                <div class="stream-grid">
                  @for (item of group.items; track item.id) {
                    <app-object-card [item]="item" />
                  }
                </div>
              </section>
            }
          </div>
        }
      }
    </div>
  `,
  styles: `
    .tl-page {
      padding-top: 2.25rem;
      padding-bottom: 4.5rem;
    }

    .tl-head {
      display: flex;
      align-items: flex-end;
      justify-content: space-between;
      gap: 1.5rem;
      margin-bottom: 1.75rem;
      flex-wrap: wrap;
    }

    .tl-head h1 {
      font-family: var(--font-serif);
      font-size: var(--text-headline);
      font-weight: 400;
      line-height: 1.1;
      letter-spacing: -0.015em;
      margin: 0 0 0.45rem;
    }

    .tl-sub {
      margin: 0;
      font-size: var(--text-meta);
      color: var(--ink-muted);
      max-width: 68ch;
    }

    .sep {
      margin: 0 0.4rem;
      color: var(--border-strong);
    }

    .tl-browse-link {
      display: inline-flex;
      align-items: center;
      gap: 0.45rem;
      white-space: nowrap;
      text-decoration: none;
    }

    /* Archival chronology ruler */
    .ruler-section {
      margin-bottom: 2.25rem;
    }

    .ruler-bar {
      display: grid;
      grid-template-columns: repeat(10, minmax(92px, 1fr));
      gap: 0.25rem;
      overflow-x: auto;
      padding-bottom: 0.5rem;
      border-bottom: 1px solid var(--border);
      scrollbar-width: thin;
    }

    .era-cell {
      appearance: none;
      background: transparent;
      border: 0;
      border-bottom: 2px solid transparent;
      padding: 0.5rem 0.45rem 0.65rem;
      display: flex;
      flex-direction: column;
      align-items: flex-start;
      gap: 0.2rem;
      cursor: pointer;
      text-align: left;
      color: var(--ink-muted);
      transition: color 150ms ease, border-color 150ms ease, background-color 150ms ease;

      &:hover {
        color: var(--ink);
        background: var(--surface-subtle);
      }

      &.active {
        color: var(--ink);
        border-bottom-color: var(--accent);
      }
    }

    .era-bars {
      width: 100%;
      height: 2.25rem;
      display: flex;
      align-items: flex-end;
      margin-bottom: 0.35rem;
    }

    .era-fill {
      width: 100%;
      min-height: 4px;
      background: var(--border-strong);
      border-radius: 2px 2px 0 0;
      transition: background-color 180ms ease, height 220ms cubic-bezier(0.22, 1, 0.36, 1);
    }

    .era-cell:hover .era-fill {
      background: var(--ink-muted);
    }

    .era-cell.active .era-fill {
      background: var(--accent);
    }

    .era-short {
      font-size: var(--text-label);
      font-weight: 600;
      color: var(--ink);
      white-space: nowrap;
    }

    .era-name {
      font-size: 0.72rem;
      color: var(--ink-faint);
      line-height: 1.25;
      display: -webkit-box;
      -webkit-line-clamp: 1;
      -webkit-box-orient: vertical;
      overflow: hidden;
    }

    .era-count {
      font-size: 0.72rem;
      color: var(--ink-faint);
    }

    /* Ledger row */
    .ledger-row {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 1rem;
      padding: 0.75rem 0;
      border-bottom: 1px solid var(--border);
      flex-wrap: wrap;
    }

    .view-tabs {
      display: flex;
      gap: 1.25rem;
    }

    .ledger-tab {
      appearance: none;
      background: transparent;
      border: 0;
      border-bottom: 2px solid transparent;
      padding: 0.45rem 0.1rem;
      font-size: var(--text-meta);
      font-weight: 500;
      color: var(--ink-muted);
      cursor: pointer;
      transition: color 150ms ease, border-color 150ms ease;

      &:hover {
        color: var(--ink);
      }

      &.active {
        color: var(--ink);
        border-bottom-color: var(--accent);
      }
    }

    .range-form {
      display: flex;
      align-items: center;
      gap: 0.5rem;
      flex-wrap: wrap;
    }

    .range-field {
      display: inline-flex;
      align-items: center;
      gap: 0.35rem;
      font-size: var(--text-label);
      color: var(--ink-faint);

      input {
        width: 5.25rem;
        padding: 0.38rem 0.5rem;
        font-size: var(--text-meta);
        color: var(--ink);
        background: var(--surface);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-sm);
      }
    }

    .range-dash {
      color: var(--border-strong);
    }

    .range-apply {
      padding: 0.38rem 0.75rem;
      font-size: var(--text-meta);
    }

    .step-group {
      display: inline-flex;
      gap: 0.25rem;
      margin-left: 0.25rem;
    }

    .step-btn {
      appearance: none;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      width: 2.1rem;
      height: 2.1rem;
      background: transparent;
      color: var(--ink);
      border: 1px solid var(--border-strong);
      border-radius: var(--radius-sm);
      cursor: pointer;

      &:hover:not(:disabled) {
        background: var(--surface-subtle);
        border-color: var(--ink);
      }

      &:disabled {
        opacity: 0.35;
        cursor: not-allowed;
      }
    }

    /* Parallel museum lanes */
    .tl-lanes,
    .tl-stream {
      display: flex;
      flex-direction: column;
      gap: 2.5rem;
      transition: opacity 160ms ease;
    }

    .is-refreshing {
      opacity: 0.55;
    }

    .museum-lane {
      padding-bottom: 2rem;
      border-bottom: 1px solid var(--border);

      &:last-child {
        border-bottom: 0;
        padding-bottom: 0;
      }
    }

    .lane-head {
      display: flex;
      align-items: baseline;
      justify-content: space-between;
      gap: 1rem;
      margin-bottom: 1rem;
      flex-wrap: wrap;
    }

    .lane-title {
      display: flex;
      align-items: center;
      gap: 0.55rem;
      flex-wrap: wrap;

      h2 {
        margin: 0;
        font-family: var(--font-serif);
        font-size: 1.5rem;
        font-weight: 400;
        line-height: 1.2;
      }
    }

    .lane-count {
      font-size: var(--text-label);
      color: var(--ink-faint);
    }

    .lane-more {
      display: inline-flex;
      align-items: center;
      gap: 0.3rem;
      font-size: var(--text-meta);
      color: var(--ink-muted);
      text-decoration: none;

      &:hover {
        color: var(--accent);
      }
    }

    .lane-grid {
      display: grid;
      grid-template-columns: repeat(3, minmax(0, 1fr));
      gap: 1.5rem;
    }

    /* Chronological stream */
    .year-band {
      display: grid;
      grid-template-columns: 7.5rem minmax(0, 1fr);
      gap: 1.5rem;
      padding-bottom: 2rem;
      border-bottom: 1px solid var(--border);
    }

    .year-num {
      font-family: var(--font-serif);
      font-size: 1.65rem;
      line-height: 1.1;
      color: var(--ink);
      position: sticky;
      top: 4.5rem;
      display: block;
    }

    .stream-grid {
      display: grid;
      grid-template-columns: repeat(3, minmax(0, 1fr));
      gap: 1.5rem;
    }

    /* Empty / Error / Loading states */
    .tl-state {
      padding: 3rem 1rem;
      text-align: center;
      color: var(--ink-muted);

      h2 {
        font-family: var(--font-serif);
        font-size: 1.65rem;
        font-weight: 400;
        color: var(--ink);
        margin: 0 0 0.5rem;
      }

      p {
        margin: 0 auto 1.25rem;
      }
    }

    .skel-bar {
      height: 1.5rem;
      width: 14rem;
      background: var(--surface-subtle);
      border-radius: var(--radius-sm);
      margin-bottom: 1rem;
    }

    .skel-card {
      aspect-ratio: 4 / 3;
      background: var(--surface-subtle);
      border-radius: var(--radius-sm);
    }

    @media (max-width: 900px) {
      .lane-grid,
      .stream-grid {
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 1.1rem;
      }

      .year-band {
        grid-template-columns: 1fr;
        gap: 0.75rem;
      }

      .year-num {
        position: static;
      }
    }

    @media (max-width: 640px) {
      .lane-grid,
      .stream-grid {
        grid-template-columns: 1fr;
      }

      .ledger-tab,
      .step-btn,
      .range-apply {
        min-height: 44px;
      }
    }
  `,
})
export class TimelineComponent implements OnInit {
  private readonly api = inject(CurioApiService);
  private readonly route = inject(ActivatedRoute);
  private readonly router = inject(Router);
  private readonly destroyRef = inject(DestroyRef);

  readonly data = signal<TimelineResponse | null>(null);
  readonly loading = signal<boolean>(true);
  readonly error = signal<string | null>(null);
  readonly viewMode = signal<'wings' | 'stream'>('wings');

  customFrom: number | null = 1850;
  customTo: number | null = 1899;

  readonly eras = computed(() => this.data()?.eras ?? []);

  readonly maxEraCount = computed(() => {
    const counts = this.eras().map((e) => e.count);
    return Math.max(1, ...counts);
  });

  readonly activeEraIndex = computed(() => {
    const slug = this.data()?.active_era;
    if (!slug) return -1;
    return this.eras().findIndex((e) => e.slug === slug);
  });

  readonly activeEraLabel = computed(() => {
    const idx = this.activeEraIndex();
    return idx >= 0 ? this.eras()[idx].label : null;
  });

  readonly canStepPrev = computed(() => {
    const idx = this.activeEraIndex();
    return idx > 0;
  });

  readonly canStepNext = computed(() => {
    const idx = this.activeEraIndex();
    return idx >= 0 && idx < this.eras().length - 1;
  });

  readonly chronologicalGroups = computed(() => {
    const items = this.data()?.chronological ?? [];
    const groups: { yearLabel: string; items: ObjectSummary[] }[] = [];
    const map = new Map<string, ObjectSummary[]>();
    for (const item of items) {
      const key = item.year_start !== null ? this.formatYear(item.year_start) : 'Undated';
      let bucket = map.get(key);
      if (!bucket) {
        bucket = [];
        map.set(key, bucket);
        groups.push({ yearLabel: key, items: bucket });
      }
      bucket.push(item);
    }
    return groups;
  });

  ngOnInit(): void {
    this.route.queryParamMap
      .pipe(takeUntilDestroyed(this.destroyRef))
      .subscribe((params) => {
        const era = params.get('era') || undefined;
        const fromRaw = params.get('from');
        const toRaw = params.get('to');
        const from = fromRaw !== null && !Number.isNaN(Number(fromRaw)) ? Number(fromRaw) : undefined;
        const to = toRaw !== null && !Number.isNaN(Number(toRaw)) ? Number(toRaw) : undefined;
        const source = params.get('source') || undefined;
        this.fetchTimeline({ era, from, to, source, per_museum: 3 });
      });
  }

  @HostListener('window:keydown', ['$event'])
  onKeyDown(ev: KeyboardEvent): void {
    const target = ev.target as HTMLElement | null;
    if (target && ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName)) return;
    if (ev.key === 'ArrowLeft' && this.canStepPrev()) {
      ev.preventDefault();
      this.stepEra(-1);
    } else if (ev.key === 'ArrowRight' && this.canStepNext()) {
      ev.preventDefault();
      this.stepEra(1);
    }
  }

  isEraActive(era: TimelineEraBucket): boolean {
    return this.data()?.active_era === era.slug;
  }

  barHeight(count: number): number {
    if (count <= 0) return 6;
    const ratio = Math.log10(count + 1) / Math.log10(this.maxEraCount() + 1);
    return Math.max(12, Math.round(ratio * 100));
  }

  selectEra(era: TimelineEraBucket): void {
    this.router.navigate(['/timeline'], {
      queryParams: { era: era.slug },
    });
  }

  stepEra(delta: -1 | 1): void {
    const list = this.eras();
    const idx = this.activeEraIndex();
    const next = list[idx + delta];
    if (next) {
      this.selectEra(next);
    }
  }

  applyCustomRange(): void {
    if (this.customFrom === null || this.customTo === null) return;
    const lo = Math.min(this.customFrom, this.customTo);
    const hi = Math.max(this.customFrom, this.customTo);
    this.router.navigate(['/timeline'], {
      queryParams: { from: lo, to: hi },
    });
  }

  resetToDefault(): void {
    this.router.navigate(['/timeline'], { queryParams: { era: 'late-19th' } });
  }

  reload(): void {
    const d = this.data();
    if (d) {
      this.fetchTimeline({ from: d.from, to: d.to, per_museum: 3 });
    } else {
      this.fetchTimeline({ era: 'late-19th', per_museum: 3 });
    }
  }

  displayMuseum(sourceId: string, fallback: string): string {
    return museumName(sourceId) || fallback;
  }

  formatYear(year: number): string {
    if (year < 0) return `${Math.abs(year)} BCE`;
    if (year === 0) return '1 BCE';
    return `${year} CE`.replace(' CE', year >= 1000 ? '' : ' CE');
  }

  formatSpan(from: number, to: number): string {
    if (from === -4000 && to === -501) return 'Pre-500 BCE';
    if (to >= 2025 && from >= 1950) return `${from}–Present`;
    return `${this.formatYear(from)} – ${this.formatYear(to)}`;
  }

  private fetchTimeline(params: {
    era?: string;
    from?: number;
    to?: number;
    source?: string;
    per_museum?: number;
  }): void {
    this.loading.set(true);
    this.error.set(null);
    this.api
      .getTimeline(params)
      .pipe(takeUntilDestroyed(this.destroyRef))
      .subscribe({
        next: (res) => {
          this.data.set(res);
          this.customFrom = res.from;
          this.customTo = res.to;
          this.loading.set(false);
        },
        error: () => {
          this.error.set('Could not load the timeline right now.');
          this.loading.set(false);
        },
      });
  }
}
