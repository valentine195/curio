import { Component, DestroyRef, HostListener, OnInit, computed, inject, signal } from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { FormsModule } from '@angular/forms';
import { ActivatedRoute, Router, RouterLink } from '@angular/router';
import { ObjectCardComponent } from '../../components/object-card.component';
import {
  ObjectSummary,
  TimelineEraBucket,
  TimelineParams,
  TimelineResponse,
  museumName,
} from '../../models/curio.models';
import { CurioApiService } from '../../services/curio-api.service';
import { TimelineChronometerComponent } from './timeline-chronometer.component';

const ALL_MUSEUMS = [
  { id: 'aic', short: 'Art Institute' },
  { id: 'cma', short: 'Cleveland' },
  { id: 'chndm', short: 'Cooper Hewitt' },
  { id: 'met', short: 'The Met' },
  { id: 'mia', short: 'Mia' },
  { id: 'nasm', short: 'Air & Space' },
  { id: 'nmah', short: 'American History' },
  { id: 'nmnh', short: 'Natural History' },
  { id: 'smg', short: 'Science Museum' },
  { id: 'va', short: 'V&A' },
];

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
            [queryParams]="collectionsQueryParams()"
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
          [activeFrom]="data()?.from ?? null"
          [activeTo]="data()?.to ?? null"
          (eraSelect)="selectEra($event)"
          (rangeSelect)="selectCustomRange($event)"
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
            <button
              type="button"
              class="filter-toggle"
              [class.active]="filtersOpen() || activeFilterCount() > 0"
              [attr.aria-expanded]="filtersOpen()"
              (click)="filtersOpen.set(!filtersOpen())"
            >
              <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                <path d="M2.5 4h11M4.5 8h7M6.5 12h3" stroke-linecap="round" />
              </svg>
              Filters
              @if (activeFilterCount() > 0) {
                <span class="filter-count tabular">{{ activeFilterCount() }}</span>
              }
            </button>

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

        <!-- Progressive-disclosure Filter Shelf -->
        @if (filtersOpen()) {
          <div class="filter-shelf" role="region" aria-label="Filter timeline">
            <div class="shelf-top">
              <form class="shelf-search" (ngSubmit)="applyKeyword()">
                <input
                  type="search"
                  name="timelineQuery"
                  [(ngModel)]="queryDraft"
                  placeholder="Filter by subject, medium, or maker (e.g. ceramic, sword, moon)..."
                  aria-label="Filter timeline by keyword"
                />
                <button type="submit" class="control-btn">Filter</button>
              </form>

              <div class="shelf-toggles">
                <button
                  type="button"
                  class="toggle-chip"
                  [class.on]="publicDomainOnly()"
                  [attr.aria-pressed]="publicDomainOnly()"
                  (click)="togglePublicDomain()"
                >
                  Public domain
                </button>
                <button
                  type="button"
                  class="toggle-chip"
                  [class.on]="has3dOnly()"
                  [attr.aria-pressed]="has3dOnly()"
                  (click)="toggle3d()"
                >
                  3D models
                </button>
              </div>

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
                <button type="submit" class="control-btn">Years</button>
              </form>
            </div>

            <div class="museum-chips" role="group" aria-label="Filter by museum">
              @for (m of allMuseums; track m.id) {
                <button
                  type="button"
                  class="museum-chip"
                  [class.selected]="isSourceSelected(m.id)"
                  [attr.aria-pressed]="isSourceSelected(m.id)"
                  (click)="toggleSource(m.id)"
                >
                  <span class="museum-dot" [class]="m.id" aria-hidden="true"></span>
                  {{ m.short }}
                </button>
              }
            </div>
          </div>
        }

        <!-- Active Filter Chips (only visible when filters are active) -->
        @if (activeFilterCount() > 0 || isCustomSlice()) {
          <div class="active-strip" aria-label="Active timeline filters">
            @if (isCustomSlice() && data(); as d) {
              <button type="button" class="active-chip" (click)="resetRangeToEra()">
                <span class="tabular">{{ formatSpan(d.from, d.to) }}</span>
                <span aria-hidden="true">×</span>
              </button>
            }
            @if (activeQuery(); as q) {
              <button type="button" class="active-chip" (click)="clearQuery()">
                “{{ q }}” <span aria-hidden="true">×</span>
              </button>
            }
            @for (sid of selectedSources(); track sid) {
              <button type="button" class="active-chip" (click)="toggleSource(sid)">
                <span class="museum-dot" [class]="sid" aria-hidden="true"></span>
                {{ shortMuseum(sid) }} <span aria-hidden="true">×</span>
              </button>
            }
            @if (publicDomainOnly()) {
              <button type="button" class="active-chip" (click)="togglePublicDomain()">
                Public domain <span aria-hidden="true">×</span>
              </button>
            }
            @if (has3dOnly()) {
              <button type="button" class="active-chip" (click)="toggle3d()">
                3D models <span aria-hidden="true">×</span>
              </button>
            }
            <button type="button" class="clear-all" (click)="clearAllFilters()">Clear all</button>
          </div>
        }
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
            <h2>No matching works in {{ formatSpan(d.from, d.to) }}</h2>
            @if (bestEraWithMatches(); as best) {
              <p>
                Your filters match
                <span class="tabular">{{ best.count.toLocaleString() }}</span>
                {{ best.count === 1 ? 'work' : 'works' }} in {{ best.short_label }}.
              </p>
              <button type="button" class="control-btn" (click)="selectEra(best)">
                Jump to {{ best.short_label }}
              </button>
            } @else {
              <p>Try broadening your filters or choosing another era above.</p>
              <button type="button" class="control-btn" (click)="clearAllFilters()">
                Clear filters
              </button>
            }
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
                    <button
                      type="button"
                      class="lane-focus-btn"
                      (click)="toggleSource(lane.source_id)"
                      [title]="isSourceSelected(lane.source_id) ? 'Show all museums' : 'Isolate ' + displayMuseum(lane.source_id, lane.source_name) + ' across all eras'"
                    >
                      <span class="museum-dot" [class]="lane.source_id" aria-hidden="true"></span>
                      <h2>{{ displayMuseum(lane.source_id, lane.source_name) }}</h2>
                    </button>
                    <span class="lane-count tabular">
                      {{ lane.total_count.toLocaleString() }} {{ lane.total_count === 1 ? 'work' : 'works' }}
                    </span>
                  </div>
                  <a
                    class="lane-more"
                    [routerLink]="['/collections']"
                    [queryParams]="laneQueryParams(lane.source_id)"
                  >
                    View all
                    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                      <path d="M3 8h10M9 4l4 4-4 4" stroke-linecap="round" stroke-linejoin="round" />
                    </svg>
                  </a>
                </div>

                <div class="lane-grid">
                  @for (item of lane.items; track item.id) {
                    <app-object-card
                      [item]="item"
                      [returnTo]="currentTimelineUrl()"
                      [returnLabel]="timelineReturnLabel()"
                    />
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
                    <app-object-card
                      [item]="item"
                      [returnTo]="currentTimelineUrl()"
                      [returnLabel]="timelineReturnLabel()"
                    />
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
    .tl-page { padding: 1.75rem 0 4.5rem; }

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

    .tl-browse-link, .lane-more {
      display: inline-flex;
      align-items: center;
      gap: 0.35rem;
      font-size: var(--text-meta);
      color: var(--ink-muted);
      text-decoration: none;
      white-space: nowrap;
      &:hover { color: var(--accent); }
    }

    .ruler-section { margin-bottom: 2rem; }

    .ledger-row {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 1rem;
      padding: 0.65rem 0;
      border-bottom: 1px solid var(--border);
      flex-wrap: wrap;
    }

    .view-tabs { display: flex; gap: 1.25rem; }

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
      &:hover { color: var(--ink); }
      &.active { color: var(--ink); border-bottom-color: var(--accent); }
    }

    .ledger-controls { display: flex; align-items: center; gap: 0.65rem; }

    .filter-toggle, .control-btn, .step-btn, .toggle-chip, .museum-chip {
      appearance: none;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 0.35rem;
      background: transparent;
      color: var(--ink);
      border: 1px solid var(--border-strong);
      border-radius: var(--radius-sm);
      font-size: var(--text-meta);
      cursor: pointer;
      transition: background-color 140ms ease, border-color 140ms ease, color 140ms ease;
      &:hover:not(:disabled) { background: var(--surface-subtle); border-color: var(--ink); }
      &:disabled { opacity: 0.35; cursor: not-allowed; }
    }

    .filter-toggle, .control-btn { padding: 0.34rem 0.7rem; }
    .filter-toggle.active { border-color: var(--accent); color: var(--accent); background: var(--accent-soft); }
    .filter-count { font-size: var(--text-label); font-weight: 600; }

    .step-group { display: inline-flex; gap: 0.25rem; }
    .step-btn { width: 2rem; height: 2rem; }

    .filter-shelf {
      padding: 0.9rem 0;
      border-bottom: 1px solid var(--border);
      display: flex;
      flex-direction: column;
      gap: 0.75rem;
    }

    .shelf-top {
      display: flex;
      align-items: center;
      gap: 0.65rem;
      flex-wrap: wrap;
    }

    .shelf-search {
      display: flex;
      gap: 0.4rem;
      flex: 1 1 260px;
      input {
        flex: 1;
        min-width: 0;
        padding: 0.36rem 0.6rem;
        font-size: var(--text-meta);
        color: var(--ink);
        background: var(--surface);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-sm);
      }
    }

    .shelf-toggles, .range-form { display: inline-flex; align-items: center; gap: 0.4rem; flex-wrap: wrap; }
    .range-form input {
      width: 4.7rem;
      padding: 0.36rem 0.45rem;
      font-size: var(--text-meta);
      color: var(--ink);
      background: var(--surface);
      border: 1px solid var(--border-strong);
      border-radius: var(--radius-sm);
    }
    .range-dash { color: var(--border-strong); }

    .toggle-chip, .museum-chip {
      padding: 0.32rem 0.62rem;
      font-size: var(--text-label);
      color: var(--ink-muted);
      border-color: var(--border);
      background: var(--surface);
    }
    .toggle-chip.on, .museum-chip.selected {
      color: var(--accent);
      border-color: var(--accent);
      background: var(--accent-soft);
    }
    .museum-chips { display: flex; flex-wrap: wrap; gap: 0.4rem; }

    .active-strip {
      display: flex;
      align-items: center;
      gap: 0.45rem;
      flex-wrap: wrap;
      padding-top: 0.65rem;
    }

    .active-chip {
      appearance: none;
      display: inline-flex;
      align-items: center;
      gap: 0.35rem;
      padding: 0.24rem 0.55rem;
      font-size: var(--text-label);
      color: var(--ink);
      background: var(--surface-subtle);
      border: 1px solid var(--border-strong);
      border-radius: var(--radius-sm);
      cursor: pointer;
      &:hover { border-color: var(--accent); color: var(--accent); }
    }

    .clear-all {
      appearance: none;
      background: transparent;
      border: 0;
      padding: 0.25rem 0.35rem;
      font-size: var(--text-label);
      color: var(--ink-faint);
      cursor: pointer;
      &:hover { color: var(--accent); }
    }

    .tl-lanes, .tl-stream {
      display: flex;
      flex-direction: column;
      gap: 2.25rem;
      transition: opacity 150ms ease;
    }
    .is-refreshing { opacity: 0.55; }
    .enter-forward { animation: tl-fwd 220ms cubic-bezier(0.16, 1, 0.3, 1) both; }
    .enter-backward { animation: tl-bwd 220ms cubic-bezier(0.16, 1, 0.3, 1) both; }
    @keyframes tl-fwd { from { opacity: 0.35; transform: translateX(12px); } to { opacity: 1; transform: translateX(0); } }
    @keyframes tl-bwd { from { opacity: 0.35; transform: translateX(-12px); } to { opacity: 1; transform: translateX(0); } }

    .museum-lane {
      padding-bottom: 1.75rem;
      border-bottom: 1px solid var(--border);
      &:last-child { border-bottom: 0; padding-bottom: 0; }
    }

    .lane-head {
      display: flex;
      align-items: baseline;
      justify-content: space-between;
      gap: 1rem;
      margin-bottom: 0.9rem;
      flex-wrap: wrap;
    }

    .lane-title { display: flex; align-items: center; gap: 0.55rem; flex-wrap: wrap; }

    .lane-focus-btn {
      appearance: none;
      display: inline-flex;
      align-items: center;
      gap: 0.55rem;
      background: transparent;
      border: 0;
      padding: 0;
      color: var(--ink);
      cursor: pointer;
      text-align: left;
      h2 {
        margin: 0;
        font-family: var(--font-serif);
        font-size: 1.5rem;
        font-weight: 400;
        line-height: 1.2;
      }
      &:hover h2 {
        text-decoration: underline;
        text-decoration-color: var(--border-strong);
        text-underline-offset: 4px;
      }
    }

    .lane-count { font-size: var(--text-label); color: var(--ink-faint); }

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
      h2 { font-family: var(--font-serif); font-size: 1.6rem; font-weight: 400; color: var(--ink); margin: 0 0 0.5rem; }
      p { margin: 0 auto 1.25rem; }
    }

    .skel-bar { height: 1.4rem; width: 13rem; background: var(--surface-subtle); border-radius: var(--radius-sm); margin-bottom: 0.9rem; }
    .skel-card { aspect-ratio: 4 / 3; background: var(--surface-subtle); border-radius: var(--radius-sm); }

    @media (max-width: 900px) {
      .lane-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 1.1rem; }
      .year-band { grid-template-columns: 1fr; gap: 0.75rem; }
      .year-num { position: static; }
    }

    @media (max-width: 640px) {
      .lane-grid { grid-template-columns: 1fr; }
      .ledger-tab, .filter-toggle, .step-btn, .control-btn, .toggle-chip, .museum-chip { min-height: 44px; }
    }

    @media (prefers-reduced-motion: reduce) {
      .enter-forward, .enter-backward { animation: none; }
    }
  `,
})
export class TimelineComponent implements OnInit {
  private readonly api = inject(CurioApiService);
  private readonly route = inject(ActivatedRoute);
  private readonly router = inject(Router);
  private readonly destroyRef = inject(DestroyRef);

  readonly allMuseums = ALL_MUSEUMS;
  readonly data = signal<TimelineResponse | null>(null);
  readonly loading = signal<boolean>(true);
  readonly error = signal<string | null>(null);
  readonly viewMode = signal<'wings' | 'stream'>('wings');
  readonly filtersOpen = signal<boolean>(false);
  readonly transitionDir = signal<'none' | 'forward' | 'backward'>('none');

  readonly selectedSources = signal<string[]>([]);
  readonly activeQuery = signal<string>('');
  readonly publicDomainOnly = signal<boolean>(false);
  readonly has3dOnly = signal<boolean>(false);

  private lastFromYear: number | null = null;
  private readonly eraCache = new Map<string, TimelineResponse>();
  private readonly inflightPrefetch = new Set<string>();

  queryDraft = '';
  customFrom: number | null = 1850;
  customTo: number | null = 1899;

  readonly eras = computed(() => this.data()?.eras ?? []);

  readonly activeEraIndex = computed(() => {
    const slug = this.data()?.active_era;
    if (!slug) return -1;
    return this.eras().findIndex((e) => e.slug === slug);
  });

  readonly isCustomSlice = computed(() => this.data() !== null && this.activeEraIndex() < 0);

  readonly timelineReturnLabel = computed(() => {
    const d = this.data();
    return d ? `Timeline · ${this.formatSpan(d.from, d.to)}` : 'Timeline';
  });

  currentTimelineUrl(): string {
    return this.router.url.startsWith('/timeline') ? this.router.url : '/timeline';
  }

  readonly activeFilterCount = computed(
    () =>
      this.selectedSources().length +
      (this.activeQuery() ? 1 : 0) +
      (this.publicDomainOnly() ? 1 : 0) +
      (this.has3dOnly() ? 1 : 0)
  );

  readonly bestEraWithMatches = computed(() => {
    const nonEmpty = this.eras().filter((e) => e.count > 0);
    if (nonEmpty.length === 0) return null;
    return [...nonEmpty].sort((a, b) => b.count - a.count)[0];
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
        const sourceParam = params.get('source') || '';
        const sources = sourceParam
          .split(',')
          .map((s) => s.trim().toLowerCase())
          .filter(Boolean);
        const q = (params.get('q') || '').trim();
        const public_domain = params.get('public_domain') === 'true';
        const has_3d = params.get('has_3d') === 'true';

        this.selectedSources.set(sources);
        this.activeQuery.set(q);
        this.queryDraft = q;
        this.publicDomainOnly.set(public_domain);
        this.has3dOnly.set(has_3d);

        this.fetchTimeline({
          era,
          from,
          to,
          source: sources.length > 0 ? sources.join(',') : undefined,
          q: q || undefined,
          public_domain: public_domain || undefined,
          has_3d: has_3d || undefined,
          per_museum: 3,
        });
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

  isSourceSelected(id: string): boolean {
    return this.selectedSources().includes(id);
  }

  selectEra(era: TimelineEraBucket): void {
    this.navigateWith({ era: era.slug, from: null, to: null });
  }

  selectCustomRange(range: { from: number; to: number }): void {
    this.navigateWith({ era: null, from: range.from, to: range.to });
  }

  stepEra(delta: -1 | 1): void {
    const next = this.eras()[this.activeEraIndex() + delta];
    if (next) this.selectEra(next);
  }

  toggleSource(id: string): void {
    const curr = this.selectedSources();
    const next = curr.includes(id) ? curr.filter((s) => s !== id) : [...curr, id];
    this.navigateWith({ source: next.length > 0 ? next.join(',') : null });
  }

  applyKeyword(): void {
    const trimmed = this.queryDraft.trim();
    this.navigateWith({ q: trimmed || null });
  }

  clearQuery(): void {
    this.queryDraft = '';
    this.navigateWith({ q: null });
  }

  togglePublicDomain(): void {
    this.navigateWith({ public_domain: this.publicDomainOnly() ? null : 'true' });
  }

  toggle3d(): void {
    this.navigateWith({ has_3d: this.has3dOnly() ? null : 'true' });
  }

  applyCustomRange(): void {
    if (this.customFrom === null || this.customTo === null) return;
    this.navigateWith({
      era: null,
      from: Math.min(this.customFrom, this.customTo),
      to: Math.max(this.customFrom, this.customTo),
    });
  }

  resetRangeToEra(): void {
    this.navigateWith({ era: 'late-19th', from: null, to: null });
  }

  clearAllFilters(): void {
    this.queryDraft = '';
    this.router.navigate(['/timeline'], { queryParams: { era: this.data()?.active_era || 'late-19th' } });
  }

  reload(): void {
    const d = this.data();
    this.fetchTimeline({
      from: d?.from,
      to: d?.to,
      source: this.selectedSources().join(',') || undefined,
      q: this.activeQuery() || undefined,
      public_domain: this.publicDomainOnly() || undefined,
      has_3d: this.has3dOnly() || undefined,
      per_museum: 3,
    });
  }

  collectionsQueryParams(): Record<string, string | number | boolean> {
    const d = this.data();
    const qp: Record<string, string | number | boolean> = { sort: 'oldest' };
    if (d) {
      qp['year_min'] = d.from;
      qp['year_max'] = d.to;
    }
    if (this.selectedSources().length > 0) qp['source'] = this.selectedSources().join(',');
    if (this.activeQuery()) qp['q'] = this.activeQuery();
    if (this.publicDomainOnly()) qp['public_domain'] = true;
    if (this.has3dOnly()) qp['has_3d'] = true;
    return qp;
  }

  laneQueryParams(sourceId: string): Record<string, string | number | boolean> {
    return { ...this.collectionsQueryParams(), source: sourceId };
  }

  displayMuseum(sourceId: string, fallback: string): string {
    return museumName(sourceId) || fallback;
  }

  shortMuseum(sourceId: string): string {
    return ALL_MUSEUMS.find((m) => m.id === sourceId)?.short ?? sourceId.toUpperCase();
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

  private navigateWith(patch: Record<string, string | number | null>): void {
    this.router.navigate(['/timeline'], {
      queryParams: patch,
      queryParamsHandling: 'merge',
    });
  }

  private cacheKey(params: TimelineParams): string {
    return JSON.stringify([
      params.era ?? (params.from === undefined && params.to === undefined ? 'late-19th' : ''),
      params.from ?? '',
      params.to ?? '',
      params.source ?? '',
      params.q ?? '',
      params.public_domain ?? false,
      params.has_3d ?? false,
      params.per_museum ?? 3,
    ]);
  }

  private applyResponse(res: TimelineResponse, params: TimelineParams): void {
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
    this.prefetchNeighbors(res, params);
  }

  private prefetchNeighbors(res: TimelineResponse, base: TimelineParams): void {
    if (!res.active_era) return;
    const idx = res.eras.findIndex((e) => e.slug === res.active_era);
    if (idx < 0) return;
    for (const neighborIdx of [idx - 1, idx + 1]) {
      const era = res.eras[neighborIdx];
      if (!era) continue;
      const nextParams: TimelineParams = {
        era: era.slug,
        source: base.source,
        q: base.q,
        public_domain: base.public_domain,
        has_3d: base.has_3d,
        per_museum: 3,
      };
      const key = this.cacheKey(nextParams);
      if (this.eraCache.has(key) || this.inflightPrefetch.has(key)) continue;
      this.inflightPrefetch.add(key);
      this.api
        .getTimeline(nextParams)
        .pipe(takeUntilDestroyed(this.destroyRef))
        .subscribe({
          next: (prefetched) => {
            this.eraCache.set(key, prefetched);
            this.inflightPrefetch.delete(key);
          },
          error: () => this.inflightPrefetch.delete(key),
        });
    }
  }

  private fetchTimeline(params: TimelineParams): void {
    const key = this.cacheKey(params);
    const cached = this.eraCache.get(key);
    if (cached) {
      this.error.set(null);
      this.applyResponse(cached, params);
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
          this.applyResponse(res, params);
        },
        error: () => {
          this.error.set('Could not load the timeline right now.');
          this.loading.set(false);
        },
      });
  }
}
