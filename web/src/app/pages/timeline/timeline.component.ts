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
import { TimelineChronometerComponent } from './timeline-chronometer.component';

@Component({
  selector: 'app-timeline',
  standalone: true,
  imports: [FormsModule, RouterLink, ObjectCardComponent, TimelineChronometerComponent],
  template: `
    <div class="container tl-page">
      <header class="tl-head">
        <h1>Through the Centuries</h1>
        @if (data(); as d) {
          <a
            class="tl-browse-link"
            [routerLink]="['/collections']"
            [queryParams]="{ year_min: d.from, year_max: d.to, sort: 'oldest' }"
          >
            Browse all {{ d.total_in_window.toLocaleString() }}
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
              <path d="M3 8h10M9 4l4 4-4 4" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </a>
        }
      </header>

      <section class="ruler-section" aria-label="Historical eras">
        <app-timeline-chronometer
          [eras]="eras()"
          [activeIndex]="activeEraIndex()"
          (eraSelect)="selectEra($event)"
        />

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

          <div class="ledger-controls">
            @if (rangeOpen()) {
              <form class="range-form" (ngSubmit)="applyCustomRange()">
                <input
                  type="number"
                  name="yearFrom"
                  [(ngModel)]="customFrom"
                  min="-4000"
                  max="2030"
                  class="tabular"
                  aria-label="Start year (negative for BCE)"
                />
                <span class="range-dash" aria-hidden="true">–</span>
                <input
                  type="number"
                  name="yearTo"
                  [(ngModel)]="customTo"
                  min="-4000"
                  max="2030"
                  class="tabular"
                  aria-label="End year (negative for BCE)"
                />
                <button type="submit" class="control-btn">Apply</button>
                <button type="button" class="text-btn" (click)="rangeOpen.set(false)">Close</button>
              </form>
            } @else {
              <button type="button" class="text-btn" (click)="rangeOpen.set(true)">
                Custom years
              </button>
            }

            <div class="step-group" aria-label="Step between eras">
              <button
                type="button"
                class="step-btn"
                [disabled]="!canStepPrev()"
                (click)="stepEra(-1)"
                aria-label="Previous era"
                title="Previous era (Left arrow)"
              >
                <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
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
                <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                  <path d="M6 3.5 10.5 8 6 12.5" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
            </div>
          </div>
        </div>
      </section>

      @if (error()) {
        <div class="tl-state" role="alert">
          <p>{{ error() }}</p>
          <button type="button" class="control-btn" (click)="reload()">Try again</button>
        </div>
      } @else if (loading() && !data()) {
        <div class="tl-lanes" aria-busy="true" aria-label="Loading timeline">
          @for (s of [1, 2, 3]; track s) {
            <div>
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
            <p>Widen the year range or choose an era above.</p>
            <button type="button" class="control-btn" (click)="resetToDefault()">
              Return to 1850–1899
            </button>
          </div>
        } @else if (viewMode() === 'wings') {
          <div
            class="tl-lanes"
            [class.is-refreshing]="loading()"
            [class.enter-forward]="transitionDir() === 'forward'"
            [class.enter-backward]="transitionDir() === 'backward'"
          >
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
          <div
            class="tl-stream"
            [class.is-refreshing]="loading()"
            [class.enter-forward]="transitionDir() === 'forward'"
            [class.enter-backward]="transitionDir() === 'backward'"
          >
            @for (group of chronologicalGroups(); track group.yearLabel) {
              <section class="year-band">
                <span class="year-num tabular">{{ group.yearLabel }}</span>
                <div class="lane-grid">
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
      padding: 1.75rem 0 4.5rem;
    }

    .tl-head {
      display: flex;
      align-items: baseline;
      justify-content: space-between;
      gap: 1rem;
      margin-bottom: 1.1rem;
      flex-wrap: wrap;

      h1 {
        font-family: var(--font-serif);
        font-size: var(--text-headline);
        font-weight: 400;
        line-height: 1.08;
        letter-spacing: -0.015em;
        margin: 0;
      }
    }

    .tl-browse-link,
    .lane-more {
      display: inline-flex;
      align-items: center;
      gap: 0.35rem;
      font-size: var(--text-meta);
      color: var(--ink-muted);
      text-decoration: none;
      white-space: nowrap;

      &:hover {
        color: var(--accent);
      }
    }

    .ruler-section {
      margin-bottom: 2rem;
    }

    .ledger-row {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 1rem;
      padding: 0.65rem 0;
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
      padding: 0.4rem 0.1rem;
      font-size: var(--text-meta);
      font-weight: 500;
      color: var(--ink-muted);
      cursor: pointer;

      &:hover {
        color: var(--ink);
      }

      &.active {
        color: var(--ink);
        border-bottom-color: var(--accent);
      }
    }

    .ledger-controls {
      display: flex;
      align-items: center;
      gap: 0.75rem;
      flex-wrap: wrap;
    }

    .range-form {
      display: inline-flex;
      align-items: center;
      gap: 0.4rem;

      input {
        width: 4.8rem;
        padding: 0.32rem 0.45rem;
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

    .text-btn {
      appearance: none;
      background: transparent;
      border: 0;
      padding: 0.35rem 0.2rem;
      font-size: var(--text-meta);
      color: var(--ink-muted);
      cursor: pointer;

      &:hover {
        color: var(--ink);
      }
    }

    .control-btn,
    .step-btn {
      appearance: none;
      display: inline-flex;
      align-items: center;
      justify-content: center;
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

    .control-btn {
      padding: 0.32rem 0.65rem;
      font-size: var(--text-meta);
    }

    .step-group {
      display: inline-flex;
      gap: 0.25rem;
    }

    .step-btn {
      width: 2rem;
      height: 2rem;
    }

    .tl-lanes,
    .tl-stream {
      display: flex;
      flex-direction: column;
      gap: 2.25rem;
      transition: opacity 150ms ease;
    }

    .is-refreshing {
      opacity: 0.55;
    }

    .enter-forward {
      animation: tl-fwd 220ms cubic-bezier(0.16, 1, 0.3, 1) both;
    }

    .enter-backward {
      animation: tl-bwd 220ms cubic-bezier(0.16, 1, 0.3, 1) both;
    }

    @keyframes tl-fwd {
      from { opacity: 0.35; transform: translateX(12px); }
      to { opacity: 1; transform: translateX(0); }
    }

    @keyframes tl-bwd {
      from { opacity: 0.35; transform: translateX(-12px); }
      to { opacity: 1; transform: translateX(0); }
    }

    .museum-lane {
      padding-bottom: 1.75rem;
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
      margin-bottom: 0.9rem;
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

    .lane-grid {
      display: grid;
      grid-template-columns: repeat(3, minmax(0, 1fr));
      gap: 1.5rem;
    }

    .year-band {
      display: grid;
      grid-template-columns: 7rem minmax(0, 1fr);
      gap: 1.5rem;
      padding-bottom: 1.75rem;
      border-bottom: 1px solid var(--border);
    }

    .year-num {
      font-family: var(--font-serif);
      font-size: 1.6rem;
      line-height: 1.1;
      color: var(--ink);
      position: sticky;
      top: 4.5rem;
      align-self: start;
    }

    .tl-state {
      padding: 3rem 1rem;
      text-align: center;
      color: var(--ink-muted);

      h2 {
        font-family: var(--font-serif);
        font-size: 1.6rem;
        font-weight: 400;
        color: var(--ink);
        margin: 0 0 0.5rem;
      }

      p {
        margin: 0 auto 1.25rem;
      }
    }

    .skel-bar {
      height: 1.4rem;
      width: 13rem;
      background: var(--surface-subtle);
      border-radius: var(--radius-sm);
      margin-bottom: 0.9rem;
    }

    .skel-card {
      aspect-ratio: 4 / 3;
      background: var(--surface-subtle);
      border-radius: var(--radius-sm);
    }

    @media (max-width: 900px) {
      .lane-grid {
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
      .lane-grid {
        grid-template-columns: 1fr;
      }

      .ledger-tab,
      .step-btn,
      .control-btn,
      .text-btn {
        min-height: 44px;
      }
    }

    @media (prefers-reduced-motion: reduce) {
      .enter-forward,
      .enter-backward {
        animation: none;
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
  readonly rangeOpen = signal<boolean>(false);
  readonly transitionDir = signal<'none' | 'forward' | 'backward'>('none');

  private lastFromYear: number | null = null;
  private readonly eraCache = new Map<string, TimelineResponse>();
  private readonly inflightPrefetch = new Set<string>();

  customFrom: number | null = 1850;
  customTo: number | null = 1899;

  readonly eras = computed(() => this.data()?.eras ?? []);

  readonly activeEraIndex = computed(() => {
    const slug = this.data()?.active_era;
    if (!slug) return -1;
    return this.eras().findIndex((e) => e.slug === slug);
  });

  readonly canStepPrev = computed(() => this.activeEraIndex() > 0);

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
        if (from !== undefined && to !== undefined && !era) {
          this.rangeOpen.set(true);
        }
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

  selectEra(era: TimelineEraBucket): void {
    this.rangeOpen.set(false);
    this.router.navigate(['/timeline'], { queryParams: { era: era.slug } });
  }

  stepEra(delta: -1 | 1): void {
    const list = this.eras();
    const next = list[this.activeEraIndex() + delta];
    if (next) this.selectEra(next);
  }

  applyCustomRange(): void {
    if (this.customFrom === null || this.customTo === null) return;
    const lo = Math.min(this.customFrom, this.customTo);
    const hi = Math.max(this.customFrom, this.customTo);
    this.router.navigate(['/timeline'], { queryParams: { from: lo, to: hi } });
  }

  resetToDefault(): void {
    this.rangeOpen.set(false);
    this.router.navigate(['/timeline'], { queryParams: { era: 'late-19th' } });
  }

  reload(): void {
    const d = this.data();
    this.fetchTimeline(d ? { from: d.from, to: d.to, per_museum: 3 } : { era: 'late-19th', per_museum: 3 });
  }

  displayMuseum(sourceId: string, fallback: string): string {
    return museumName(sourceId) || fallback;
  }

  formatYear(year: number): string {
    if (year < 0) return `${Math.abs(year)} BCE`;
    if (year === 0) return '1 BCE';
    return year >= 1000 ? `${year}` : `${year} CE`;
  }

  formatSpan(from: number, to: number): string {
    if (from === -4000 && to === -501) return 'Pre-500 BCE';
    if (to >= 2025 && from >= 1950) return `${from}–Present`;
    return `${this.formatYear(from)} – ${this.formatYear(to)}`;
  }

  private cacheKey(params: {
    era?: string;
    from?: number;
    to?: number;
    source?: string;
    per_museum?: number;
  }): string {
    return JSON.stringify([
      params.era ?? (params.from === undefined && params.to === undefined ? 'late-19th' : ''),
      params.from ?? '',
      params.to ?? '',
      params.source ?? '',
      params.per_museum ?? 3,
    ]);
  }

  private applyResponse(res: TimelineResponse): void {
    if (this.lastFromYear !== null && res.from !== this.lastFromYear) {
      this.transitionDir.set(res.from > this.lastFromYear ? 'forward' : 'backward');
    } else {
      this.transitionDir.set('none');
    }
    this.lastFromYear = res.from;
    this.data.set(res);
    this.customFrom = res.from;
    this.customTo = res.to;
    this.loading.set(false);
    this.prefetchNeighbors(res);
  }

  private prefetchNeighbors(res: TimelineResponse): void {
    if (!res.active_era) return;
    const idx = res.eras.findIndex((e) => e.slug === res.active_era);
    if (idx < 0) return;
    for (const neighborIdx of [idx - 1, idx + 1]) {
      const era = res.eras[neighborIdx];
      if (!era) continue;
      const key = this.cacheKey({ era: era.slug, per_museum: 3 });
      if (this.eraCache.has(key) || this.inflightPrefetch.has(key)) continue;
      this.inflightPrefetch.add(key);
      this.api
        .getTimeline({ era: era.slug, per_museum: 3 })
        .pipe(takeUntilDestroyed(this.destroyRef))
        .subscribe({
          next: (prefetched) => {
            this.eraCache.set(key, prefetched);
            this.inflightPrefetch.delete(key);
          },
          error: () => {
            this.inflightPrefetch.delete(key);
          },
        });
    }
  }

  private fetchTimeline(params: {
    era?: string;
    from?: number;
    to?: number;
    source?: string;
    per_museum?: number;
  }): void {
    const key = this.cacheKey(params);
    const cached = this.eraCache.get(key);
    if (cached) {
      this.error.set(null);
      this.applyResponse(cached);
      return;
    }

    this.loading.set(true);
    this.error.set(null);
    this.api
      .getTimeline(params)
      .pipe(takeUntilDestroyed(this.destroyRef))
      .subscribe({
        next: (res) => {
          this.eraCache.set(key, res);
          this.applyResponse(res);
        },
        error: () => {
          this.error.set('Could not load the timeline right now.');
          this.loading.set(false);
        },
      });
  }
}
