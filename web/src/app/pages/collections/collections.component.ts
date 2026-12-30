import { Component, OnDestroy, OnInit, computed, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Title } from '@angular/platform-browser';
import { ActivatedRoute, Params, Router } from '@angular/router';
import { Subject, Subscription, of } from 'rxjs';
import { catchError, map, switchMap } from 'rxjs/operators';
import { ObjectCardComponent } from '../../components/object-card.component';
import {
  ObjectSummary,
  SearchFacets,
  SearchParams,
  licenseLabel,
} from '../../models/curio.models';
import { CurioApiService } from '../../services/curio-api.service';
import { CollectionsStateService } from '../../services/collections-state.service';

@Component({
  selector: 'app-collections',
  standalone: true,
  imports: [FormsModule, ObjectCardComponent],
  template: `
    <div class="container browse-page">
      <header class="toolbar">
        <div class="toolbar-primary v1-ledger">
          <form (ngSubmit)="applySearchText()" class="v1-search" role="search">
            <input
              type="search"
              name="q"
              aria-label="Search collections"
              [(ngModel)]="qInput"
              (input)="onSearchInput()"
              placeholder="Search titles, makers, mediums..."
              autocomplete="off"
            />
          </form>

          <div class="v1-wings" role="group" aria-label="Filter by museum">
            <button
              type="button"
              class="v1-wing"
              [class.active]="selectedSources().length === 0"
              (click)="updateQuery({ source: null })"
            >
              All
            </button>
            @if (facets(); as f) {
              @for (b of f.sources; track b.value) {
                <button
                  type="button"
                  class="v1-wing"
                  [class]="b.value"
                  [class.active]="selectedSources().includes(b.value)"
                  (click)="toggleSource(b.value)"
                >
                  <span>{{ shortSource(b.value) }}</span>
                  <sup class="v1-count tabular">{{ b.count }}</sup>
                </button>
              }
            }
          </div>

          <div class="v1-controls">
            <button
              type="button"
              class="v1-action"
              [class.active]="moreOpen() || secondaryFilterCount() > 0"
              (click)="moreOpen.set(!moreOpen())"
              [attr.aria-expanded]="moreOpen()"
            >
              Filters{{ secondaryFilterCount() > 0 ? ' (' + secondaryFilterCount() + ')' : '' }}
            </button>
            <label class="v1-sort-wrap">
              <span class="v1-sort-label">Sort</span>
              <select
                aria-label="Sort objects"
                class="v1-sort"
                [ngModel]="sort()"
                (ngModelChange)="updateQuery({ sort: $event })"
              >
                <option value="discovery">Discovery</option>
                <option value="relevance">Relevance</option>
                <option value="date_asc">Oldest first</option>
                <option value="date_desc">Newest date</option>
                <option value="newest">Recently added</option>
              </select>
            </label>
          </div>
        </div>

        @if (moreOpen()) {
          <div class="drawer">
            <div class="drawer-field">
              <span class="field-label">Access</span>
              <div class="inline-checks">
                <label class="check">
                  <input
                    type="checkbox"
                    [checked]="publicDomain() === true"
                    (change)="toggleBoolean('public_domain', $any($event.target).checked)"
                  />
                  <span>Public Domain / CC0</span>
                </label>
                <label class="check">
                  <input
                    type="checkbox"
                    [checked]="has3d() === true"
                    (change)="toggleBoolean('has_3d', $any($event.target).checked)"
                  />
                  <span>3D Models ({{ facets()?.has_3d_count ?? 0 }})</span>
                </label>
              </div>
            </div>

            <div class="drawer-field">
              <span class="field-label">Year range (negative = BCE)</span>
              <div class="year-pair">
                <input
                  type="number"
                  name="yearMin"
                  [(ngModel)]="yearMinInput"
                  placeholder="From"
                  (change)="applyYears()"
                />
                <input
                  type="number"
                  name="yearMax"
                  [(ngModel)]="yearMaxInput"
                  placeholder="To"
                  (change)="applyYears()"
                />
              </div>
            </div>

            @if (facets(); as f) {
              <div class="drawer-field">
                <label class="field-label" for="license-select">License</label>
                <select
                  id="license-select"
                  [ngModel]="license() || ''"
                  (ngModelChange)="updateQuery({ license: $event || null })"
                >
                  <option value="">Any license</option>
                  @for (b of f.licenses; track b.value) {
                    <option [value]="b.value">
                      {{ b.label || labelForLicense(b.value) }} ({{ b.count }})
                    </option>
                  }
                </select>
              </div>

              <div class="drawer-field">
                <label class="field-label" for="type-select">Object type</label>
                <select
                  id="type-select"
                  [ngModel]="objectType() || ''"
                  (ngModelChange)="updateQuery({ object_type: $event || null })"
                >
                  <option value="">Any type</option>
                  @for (b of f.object_types; track b.value) {
                    <option [value]="b.value">{{ b.value }} ({{ b.count }})</option>
                  }
                </select>
              </div>
            }
          </div>
        }

        @if (hasActiveFilters()) {
          <div class="active-bar">
            @if (maker()) {
              <button type="button" class="active-tag" (click)="updateQuery({ maker: null })">
                Maker: {{ maker() }}
                <svg width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>
                </svg>
              </button>
            }
            @if (tag()) {
              <button type="button" class="active-tag" (click)="updateQuery({ tag: null })">
                Tag: {{ tag() }}
                <svg width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>
                </svg>
              </button>
            }
            <button type="button" class="reset-link" (click)="clearFilters()">Clear all filters</button>
          </div>
        }
      </header>

      <section aria-label="Collection results">
        @if (loading() && items().length === 0) {
          <div class="gallery-grid" aria-busy="true" aria-label="Searching collections">
            @for (n of skeletons; track n) {
              <div class="skeleton-plate">
                <div class="sk-frame"></div>
                <div class="sk-line"></div>
                <div class="sk-line short"></div>
              </div>
            }
          </div>
        } @else if (items().length === 0) {
          <div class="empty-state">
            <p>No objects match these filters.</p>
            <div class="empty-actions">
              <button type="button" class="btn btn-primary" (click)="clearFilters()">Clear filters</button>
              <button type="button" class="btn" (click)="wanderRandom()">Surprise me</button>
            </div>
          </div>
        } @else {
          <div class="gallery-grid">
            @for (item of items(); track item.id; let idx = $index) {
              <app-object-card [item]="item" [eager]="idx < 4" />
            }
          </div>

          @if (nextCursor()) {
            <div class="load-more">
              <button
                type="button"
                class="btn"
                [disabled]="loadingMore()"
                (click)="loadMore()"
              >
                {{ loadingMore() ? 'Loading...' : 'Load more' }}
              </button>
            </div>
          }
        }
      </section>
    </div>
  `,
  styles: `
    .browse-page {
      padding-top: 24px;
      padding-bottom: 72px;
    }

    .toolbar {
      display: flex;
      flex-direction: column;
      gap: 14px;
      padding-bottom: 20px;
      margin-bottom: 28px;
      border-bottom: 1px solid var(--border);
    }

    .toolbar-primary.v1-ledger {
      display: flex;
      flex-wrap: wrap;
      align-items: baseline;
      gap: 16px 28px;
    }

    .v1-search {
      flex: 1 1 200px;
      max-width: 280px;

      input {
        width: 100%;
        padding: 6px 0;
        border: none;
        border-bottom: 1px solid var(--border-strong);
        border-radius: 0;
        background: transparent;
        font-size: var(--text-meta);
        outline: none;

        &:focus {
          border-bottom-color: var(--accent);
        }
      }
    }

    .v1-wings {
      display: flex;
      flex-wrap: wrap;
      gap: 8px 20px;
    }

    .v1-wing {
      --wing-rule: var(--ink);
      display: inline-flex;
      align-items: baseline;
      gap: 3px;
      padding: 6px 0;
      border: none;
      border-bottom: 2px solid transparent;
      border-radius: 0;
      background: transparent;
      color: var(--ink-muted);
      font-size: var(--text-meta);
      cursor: pointer;
      transition: color 140ms ease, border-color 140ms ease;

      &.nasm { --wing-rule: var(--museum-nasm); }
      &.nmah { --wing-rule: var(--museum-nmah); }
      &.met { --wing-rule: var(--museum-met); }
      &.aic { --wing-rule: var(--museum-aic); }
      &.va { --wing-rule: var(--museum-va); }
      &.smg { --wing-rule: var(--museum-smg); }
      &.cma { --wing-rule: var(--museum-cma); }

      &:hover {
        color: var(--ink);
      }

      &.active {
        color: var(--ink);
        font-weight: 500;
        border-bottom-color: var(--wing-rule);
      }
    }

    .v1-count {
      font-size: 0.6875rem;
      color: var(--ink-faint);
    }

    .v1-controls {
      margin-left: auto;
      display: flex;
      align-items: baseline;
      gap: 18px;
      font-size: var(--text-meta);
    }

    .v1-action {
      padding: 6px 0;
      border: none;
      border-bottom: 1px solid var(--border-strong);
      border-radius: 0;
      background: transparent;
      color: var(--ink);
      font-size: var(--text-meta);
      cursor: pointer;

      &.active {
        color: var(--accent);
        border-bottom-color: var(--accent);
        font-weight: 500;
      }
    }

    .v1-sort-wrap {
      display: inline-flex;
      align-items: baseline;
      gap: 6px;
    }

    .v1-sort-label {
      font-size: var(--text-label);
      color: var(--ink-faint);
    }

    .v1-sort {
      padding: 6px 2px;
      border: none;
      border-bottom: 1px solid var(--border-strong);
      border-radius: 0;
      background: transparent;
      font-size: var(--text-meta);
      cursor: pointer;
    }

    .drawer {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
      gap: 16px 24px;
      padding: 16px 0 4px;
      border-top: 1px solid var(--border);
    }

    .drawer-field {
      display: flex;
      flex-direction: column;
      gap: 6px;

      select,
      input[type='number'] {
        padding: 7px 10px;
        border: 1px solid var(--border-strong);
        border-radius: 8px;
        background: var(--surface);
        font-size: 13.5px;
      }
    }

    .field-label {
      font-size: 12px;
      color: var(--ink-faint);
      font-weight: 500;
    }

    .inline-checks {
      display: flex;
      flex-direction: column;
      gap: 6px;
    }

    .check {
      display: inline-flex;
      align-items: center;
      gap: 8px;
      font-size: 13.5px;
      cursor: pointer;
    }

    .year-pair {
      display: grid;
      grid-template-columns: 1fr 1fr;
      gap: 8px;
    }

    .active-bar {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 10px;
      font-size: 13px;
    }

    .active-tag {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      padding: 6px 10px;
      border-radius: var(--radius-sm);
      border: 1px solid var(--accent-border);
      background: var(--accent-soft);
      color: var(--accent-hover);
      font-size: 12.5px;
      cursor: pointer;
    }

    @media (pointer: coarse), (max-width: 640px) {
      .v1-wing,
      .v1-action,
      .v1-sort,
      .active-tag {
        min-height: 44px;
        padding-top: 10px;
        padding-bottom: 10px;
      }
    }

    .reset-link {
      border: none;
      background: none;
      color: var(--ink-muted);
      font-size: 13px;
      text-decoration: underline;
      cursor: pointer;
      padding: 0;

      &:hover {
        color: var(--ink);
      }
    }

    .load-more {
      display: flex;
      justify-content: center;
      margin-top: 40px;
    }

    .empty-state {
      padding: 64px 20px;
      text-align: center;
      color: var(--ink-muted);

      p {
        margin: 0 auto 18px;
      }
    }

    .empty-actions {
      display: flex;
      justify-content: center;
      gap: 10px;
    }

    .muted {
      color: var(--ink-muted);
    }
  `,
})
export class CollectionsComponent implements OnInit, OnDestroy {
  private readonly api = inject(CurioApiService);
  private readonly collectionsState = inject(CollectionsStateService);
  private readonly route = inject(ActivatedRoute);
  private readonly router = inject(Router);
  private readonly title = inject(Title);

  qInput = '';
  yearMinInput: number | null = null;
  yearMaxInput: number | null = null;
  readonly skeletons = [1, 2, 3, 4, 5, 6, 7, 8];

  private searchTimer: ReturnType<typeof setTimeout> | null = null;
  private currentParamKey = '';
  private readonly fetchTrigger$ = new Subject<{ append: boolean }>();
  private readonly subs = new Subscription();

  readonly moreOpen = signal(false);
  readonly q = signal<string | undefined>(undefined);
  readonly selectedSources = signal<string[]>([]);
  readonly objectType = signal<string | undefined>(undefined);
  readonly license = signal<string | undefined>(undefined);
  readonly publicDomain = signal<boolean | undefined>(undefined);
  readonly has3d = signal<boolean | undefined>(undefined);
  readonly yearMin = signal<number | null>(null);
  readonly yearMax = signal<number | null>(null);
  readonly maker = signal<string | undefined>(undefined);
  readonly tag = signal<string | undefined>(undefined);
  readonly sort = signal<string>('discovery');

  readonly items = signal<ObjectSummary[]>([]);
  readonly facets = signal<SearchFacets | null>(null);
  readonly nextCursor = signal<string | null>(null);
  readonly loading = signal(true);
  readonly loadingMore = signal(false);

  readonly secondaryFilterCount = computed(() => {
    let n = 0;
    if (this.publicDomain() !== undefined) n++;
    if (this.has3d() !== undefined) n++;
    if (this.yearMin() !== null || this.yearMax() !== null) n++;
    if (this.license()) n++;
    if (this.objectType()) n++;
    return n;
  });

  readonly hasActiveFilters = computed(
    () =>
      Boolean(this.q()) ||
      this.selectedSources().length > 0 ||
      this.secondaryFilterCount() > 0 ||
      Boolean(this.maker()) ||
      Boolean(this.tag())
  );

  ngOnInit(): void {
    this.title.setTitle('Collections — Curio');
    this.subs.add(
      this.fetchTrigger$
        .pipe(
          switchMap(({ append }) => {
            if (append) {
              this.loadingMore.set(true);
            } else {
              this.loading.set(true);
              this.loadingMore.set(false);
            }
            const cursor = append ? this.nextCursor() || undefined : undefined;
            return this.api.searchObjects(this.currentSearchParams(cursor)).pipe(
              catchError(() => of(null)),
              map((res) => ({ res, append }))
            );
          })
        )
        .subscribe(({ res, append }) => {
          if (res) {
            if (append) {
              this.items.update((prev) => [...prev, ...res.items]);
            } else {
              this.items.set(res.items);
            }
            this.facets.set(res.facets);
            this.nextCursor.set(res.next_cursor);
          }
          this.loading.set(false);
          this.loadingMore.set(false);
        })
    );

    this.subs.add(
      this.route.queryParams.subscribe((params) => {
        this.syncSignalsFromParams(params);
        const paramKey = JSON.stringify(
          Object.keys(params)
            .sort()
            .reduce<Record<string, unknown>>((acc, k) => {
              acc[k] = params[k];
              return acc;
            }, {})
        );
        this.currentParamKey = paramKey;

        const saved = this.collectionsState.peek(paramKey);
        if (saved && saved.items.length > 0 && this.items().length === 0) {
          this.items.set(saved.items);
          this.facets.set(saved.facets);
          this.nextCursor.set(saved.nextCursor);
          this.loading.set(false);
          this.loadingMore.set(false);
          const targetY = saved.scrollY;
          requestAnimationFrame(() => {
            window.scrollTo({ top: targetY, behavior: 'instant' as ScrollBehavior });
          });
          return;
        }
        this.fetchTrigger$.next({ append: false });
      })
    );
  }

  ngOnDestroy(): void {
    if (this.searchTimer) clearTimeout(this.searchTimer);
    if (this.items().length > 0) {
      this.collectionsState.save({
        key: this.currentParamKey,
        items: this.items(),
        facets: this.facets(),
        nextCursor: this.nextCursor(),
        scrollY: typeof window !== 'undefined' ? window.scrollY : 0,
      });
    }
    this.subs.unsubscribe();
  }

  private syncSignalsFromParams(p: Params): void {
    const q = p['q'] || undefined;
    this.q.set(q);
    this.qInput = q || '';

    const srcStr: string = p['source'] || '';
    this.selectedSources.set(
      srcStr
        .split(',')
        .map((s: string) => s.trim())
        .filter(Boolean)
    );

    this.objectType.set(p['object_type'] || undefined);
    this.license.set(p['license'] || undefined);
    this.publicDomain.set(
      p['public_domain'] === 'true' ? true : p['public_domain'] === 'false' ? false : undefined
    );
    this.has3d.set(p['has_3d'] === 'true' ? true : undefined);

    const ymin = p['year_min'] !== undefined && p['year_min'] !== '' ? Number(p['year_min']) : null;
    const ymax = p['year_max'] !== undefined && p['year_max'] !== '' ? Number(p['year_max']) : null;
    this.yearMin.set(Number.isFinite(ymin) ? ymin : null);
    this.yearMax.set(Number.isFinite(ymax) ? ymax : null);
    this.yearMinInput = this.yearMin();
    this.yearMaxInput = this.yearMax();

    this.maker.set(p['maker'] || undefined);
    this.tag.set(p['tag'] || undefined);
    this.sort.set(p['sort'] || (q ? 'relevance' : 'discovery'));
  }

  private currentSearchParams(cursor?: string): SearchParams {
    return {
      q: this.q(),
      source: this.selectedSources().length ? this.selectedSources().join(',') : undefined,
      object_type: this.objectType(),
      license: this.license(),
      public_domain: this.publicDomain(),
      has_3d: this.has3d(),
      year_min: this.yearMin(),
      year_max: this.yearMax(),
      maker: this.maker(),
      tag: this.tag(),
      sort: this.sort(),
      cursor,
      limit: 24,
    };
  }

  loadMore(): void {
    if (this.nextCursor()) {
      this.fetchTrigger$.next({ append: true });
    }
  }

  updateQuery(patch: Params, replaceUrl = false): void {
    this.router.navigate([], {
      relativeTo: this.route,
      queryParams: patch,
      queryParamsHandling: 'merge',
      replaceUrl,
    });
  }

  onSearchInput(): void {
    if (this.searchTimer) clearTimeout(this.searchTimer);
    this.searchTimer = setTimeout(() => {
      const trimmed = this.qInput.trim();
      if ((trimmed || undefined) !== this.q()) {
        this.updateQuery({ q: trimmed || null }, true);
      }
    }, 280);
  }

  applySearchText(): void {
    if (this.searchTimer) {
      clearTimeout(this.searchTimer);
      this.searchTimer = null;
    }
    const trimmed = this.qInput.trim();
    this.updateQuery({ q: trimmed || null });
  }

  applyYears(): void {
    this.updateQuery({
      year_min: this.yearMinInput !== null && String(this.yearMinInput) !== '' ? this.yearMinInput : null,
      year_max: this.yearMaxInput !== null && String(this.yearMaxInput) !== '' ? this.yearMaxInput : null,
    });
  }

  toggleSource(src: string): void {
    const current = new Set(this.selectedSources());
    if (current.has(src)) {
      current.delete(src);
    } else {
      current.add(src);
    }
    const joined = Array.from(current).join(',');
    this.updateQuery({ source: joined || null });
  }

  toggleBoolean(key: 'public_domain' | 'has_3d', checked: boolean): void {
    this.updateQuery({ [key]: checked ? 'true' : null });
  }

  clearFilters(): void {
    this.router.navigate(['/collections']);
  }

  wanderRandom(): void {
    this.api.searchObjects({ limit: 48, sort: 'discovery' }).subscribe({
      next: (res) => {
        if (res.items.length > 0) {
          const pick = res.items[Math.floor(Math.random() * res.items.length)];
          this.router.navigate(['/collections', pick.id]);
        }
      },
    });
  }

  shortSource(id: string): string {
    switch (id) {
      case 'nasm': return 'Air & Space';
      case 'nmah': return 'American History';
      case 'met': return 'The Met';
      case 'aic': return 'Art Institute';
      case 'va': return 'V&A';
      case 'smg': return 'Science Museum';
      case 'cma': return 'Cleveland';
      default: return id.toUpperCase();
    }
  }

  labelForLicense(lic: string): string {
    return licenseLabel(lic);
  }
}
