import {
  Component,
  ElementRef,
  OnInit,
  computed,
  effect,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Title } from '@angular/platform-browser';
import { Router, RouterLink } from '@angular/router';
import { ObjectCardComponent } from '../../components/object-card.component';
import {
  ExhibitionSummary,
  FacetBucket,
  ObjectSummary,
  SuggestItem,
} from '../../models/curio.models';
import { AuthService } from '../../services/auth.service';
import { CurioApiService } from '../../services/curio-api.service';

interface MuseumWing {
  id: string;
  label: string;
  count: number | null;
}

const DEFAULT_WINGS: { id: string; label: string }[] = [
  { id: 'nasm', label: 'National Air and Space Museum' },
  { id: 'nmah', label: 'National Museum of American History' },
  { id: 'chndm', label: 'Cooper Hewitt, Smithsonian Design Museum' },
  { id: 'nmnh', label: 'National Museum of Natural History' },
  { id: 'met', label: 'The Metropolitan Museum of Art' },
  { id: 'mia', label: 'Minneapolis Institute of Art' },
  { id: 'aic', label: 'Art Institute of Chicago' },
  { id: 'va', label: 'Victoria and Albert Museum' },
  { id: 'smg', label: 'Science Museum Group' },
  { id: 'cma', label: 'Cleveland Museum of Art' },
];

@Component({
  selector: 'app-home',
  standalone: true,
  imports: [FormsModule, RouterLink, ObjectCardComponent],
  host: {
    '(document:keydown)': 'onGlobalKeydown($event)',
  },
  template: `
    <section class="container hero">
      <div class="hero-copy">
        <h1 class="hero-title">Open museum collections.</h1>
        <p class="hero-lead">
          @if (totalCatalogCount(); as total) {
            <span class="tabular">{{ formatCount(total) }}</span> works spanning
          } @else {
            Thousands of works spanning
          }
          <span class="tabular">4000 BCE</span> to the present—from the Smithsonian, The Met,
          Art Institute of Chicago, V&amp;A, and six more institutions.
        </p>

        <form class="search-box" (ngSubmit)="submitSearch()" role="search">
          <div class="search-field">
            <svg
              class="search-icon"
              width="16"
              height="16"
              viewBox="0 0 16 16"
              fill="none"
              aria-hidden="true"
            >
              <circle cx="7" cy="7" r="4.75" stroke="currentColor" stroke-width="1.5" />
              <path
                d="M10.75 10.75L14 14"
                stroke="currentColor"
                stroke-width="1.5"
                stroke-linecap="round"
              />
            </svg>
            <input
              #searchInput
              type="search"
              name="q"
              aria-label="Search museum collections"
              [attr.aria-expanded]="suggestions().length > 0"
              aria-controls="home-suggest-list"
              [attr.aria-activedescendant]="
                activeSuggestIndex() >= 0 ? 'home-suggest-' + activeSuggestIndex() : null
              "
              [(ngModel)]="query"
              (focus)="searchFocused.set(true)"
              (input)="onQueryInput()"
              (keydown)="onSearchKeydown($event)"
              (blur)="onSearchBlur()"
              placeholder="Search objects or makers..."
              autocomplete="off"
            />
            @if (!searchFocused() && !query.trim()) {
              <kbd class="kbd-hint" aria-hidden="true">/</kbd>
            }
          </div>
          <button type="submit" class="btn btn-primary search-submit">Search</button>

          @if (suggestions().length > 0) {
            <ul id="home-suggest-list" class="suggest-list" role="listbox">
              @for (s of suggestions(); track s.kind + ':' + s.text; let idx = $index) {
                <li
                  [id]="'home-suggest-' + idx"
                  role="option"
                  [attr.aria-selected]="activeSuggestIndex() === idx"
                >
                  <button
                    type="button"
                    [class.active]="activeSuggestIndex() === idx"
                    (mouseenter)="activeSuggestIndex.set(idx)"
                    (mousedown)="pickSuggestion(s)"
                  >
                    <span class="suggest-kind">{{ s.kind }}</span>
                    <span class="suggest-text">{{ s.text }}</span>
                  </button>
                </li>
              }
            </ul>
          }
        </form>

        <div class="quick-links" aria-label="Quick discovery">
          <a routerLink="/timeline">
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
              <path d="M2 8h12M5 5v6M11 4v8" stroke-linecap="round" />
            </svg>
            Timeline
          </a>
          <a [routerLink]="['/collections']" [queryParams]="{ public_domain: 'true' }">
            <span class="pd-dot" aria-hidden="true"></span>
            Public Domain
          </a>
          <button
            type="button"
            class="wander-link"
            [disabled]="wandering()"
            (click)="wanderRandom()"
          >
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path
                d="M2.5 4.5H5.5L10.5 11.5H13.5M13.5 11.5L11.5 9.5M13.5 11.5L11.5 13.5M2.5 11.5H5.5L7.1 9.25M13.5 4.5H10.5L8.9 6.75M13.5 4.5L11.5 2.5M13.5 4.5L11.5 6.5"
                stroke="currentColor"
                stroke-width="1.5"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
            {{ wandering() ? 'Picking from the archive...' : 'Surprise me' }}
          </button>
        </div>
      </div>

      <div class="hero-plate">
        @if (loading()) {
          <div class="skeleton-plate" aria-busy="true" aria-label="Loading featured work">
            <div class="sk-frame"></div>
            <div class="sk-line"></div>
            <div class="sk-line short"></div>
          </div>
        } @else if (leadItem(); as lead) {
          <app-object-card [item]="lead" [eager]="true" [featured]="true" />
        }
      </div>
    </section>

    @if (homeExhibitions().length > 0) {
      <section class="container exhibitions-preview" aria-label="Curated exhibitions">
        <div class="section-header">
          <h2>Exhibitions</h2>
          <a class="view-all" routerLink="/exhibitions">
            All exhibitions
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path
                d="M6 3.5L10.5 8L6 12.5"
                stroke="currentColor"
                stroke-width="1.5"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </a>
        </div>

        <div class="ex-preview-grid">
          @for (ex of homeExhibitions(); track ex.slug) {
            <a class="ex-card" [routerLink]="['/exhibitions', ex.slug]">
              <div class="ex-cover">
                @if (ex.cover_items[0]?.primary_image_url && !failedExImages().has(ex.slug)) {
                  <img
                    [src]="ex.cover_items[0].primary_image_url"
                    [alt]="ex.cover_items[0].primary_alt_text || ex.title"
                    loading="lazy"
                    decoding="async"
                    (error)="onExImgError(ex.slug)"
                  />
                } @else {
                  <div class="ex-cover-fallback">
                    <span>{{ ex.title }}</span>
                  </div>
                }
              </div>
              <h3 class="ex-title">{{ ex.title }}</h3>
              <p class="ex-sub">{{ ex.subtitle }}</p>
              <span class="ex-meta tabular">
                {{ ex.museum_count }} {{ ex.museum_count === 1 ? 'museum' : 'museums' }}
              </span>
            </a>
          }
        </div>
      </section>
    }

    <section class="container wings-section" aria-label="Browse by museum">
      <div class="directory-head">
        <h2>Museum Wings</h2>
        @if (totalCatalogCount(); as total) {
          <span class="directory-note tabular">{{ formatCount(total) }} works</span>
        }
      </div>
      <div class="wings-strip">
        @for (wing of museumWings(); track wing.id) {
          <a
            class="wing-tile"
            [style.--tile-accent]="'var(--museum-' + wing.id + ')'"
            [routerLink]="['/collections']"
            [queryParams]="{ source: wing.id }"
          >
            <span class="wing-name">
              <span class="museum-dot" [class]="wing.id" aria-hidden="true"></span>
              {{ wing.label }}
            </span>
            @if (wing.count !== null) {
              <span class="wing-count tabular">{{ formatCount(wing.count) }}</span>
            }
          </a>
        }
      </div>
    </section>

    @if (recommended().length > 0) {
      <section class="container featured" aria-label="Recommended for you">
        <div class="section-header">
          <h2>Recommended for You</h2>
          <a class="view-all" routerLink="/saved">
            Your collections
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path
                d="M6 3.5L10.5 8L6 12.5"
                stroke="currentColor"
                stroke-width="1.5"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </a>
        </div>

        <div class="gallery-grid">
          @for (item of recommended(); track item.id; let idx = $index) {
            <app-object-card [item]="item" [eager]="idx < 4" />
          }
        </div>
      </section>
    }

    <section class="container featured" aria-label="Selected works">
      <div class="section-header">
        <div class="section-title-group">
          <h2>Selected Works</h2>
          <span class="section-sub tabular">{{ todayLabel }}</span>
        </div>
        <a class="view-all" routerLink="/collections">
          Browse all
          <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <path
              d="M6 3.5L10.5 8L6 12.5"
              stroke="currentColor"
              stroke-width="1.5"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </a>
      </div>

      @if (loading()) {
        <div class="gallery-grid" aria-busy="true" aria-label="Loading curated objects">
          @for (n of skeletons; track n) {
            <div class="skeleton-plate">
              <div class="sk-frame"></div>
              <div class="sk-line"></div>
              <div class="sk-line short"></div>
            </div>
          }
        </div>
      } @else if (loadError()) {
        <div class="empty-state" role="status">
          <p>Could not load curated works right now.</p>
          <button type="button" class="btn" (click)="loadFeatured()">Try again</button>
        </div>
      } @else {
        @if (diptychItems().length > 0) {
          <div class="diptych-grid">
            @for (item of diptychItems(); track item.id) {
              <app-object-card [item]="item" [eager]="true" [featured]="true" />
            }
          </div>
        }
        @if (archiveItems().length > 0) {
          <div class="gallery-grid">
            @for (item of archiveItems(); track item.id; let idx = $index) {
              <app-object-card [item]="item" [eager]="idx < 2" />
            }
          </div>
        }
      }
    </section>

    @if (highlights3d().length > 0) {
      <section class="container featured shelf-3d" aria-label="Interactive 3D highlights">
        <div class="section-header">
          <h2>Interactive 3D</h2>
          <a class="view-all" [routerLink]="['/collections']" [queryParams]="{ has_3d: 'true' }">
            All 3D models
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path
                d="M6 3.5L10.5 8L6 12.5"
                stroke="currentColor"
                stroke-width="1.5"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </a>
        </div>

        <div class="gallery-grid">
          @for (item of highlights3d(); track item.id) {
            <app-object-card [item]="item" />
          }
        </div>
      </section>
    }
  `,
  styles: `
    .hero {
      display: grid; grid-template-columns: minmax(0, 0.94fr) minmax(0, 1.06fr);
      gap: 48px; align-items: center; padding-top: 40px; padding-bottom: 44px;
    }
    .hero-copy { display: flex; flex-direction: column; align-items: flex-start; }
    .hero-title {
      font-family: var(--font-serif); font-size: clamp(2.85rem, 6vw, 4.4rem); font-weight: 400;
      line-height: 0.98; letter-spacing: -0.025em; margin: 0 0 14px; max-width: 11ch;
    }
    .hero-lead {
      margin: 0 0 26px; font-size: var(--text-body); line-height: 1.55;
      color: var(--ink-muted); max-width: 44ch;
    }

    .search-box { position: relative; display: flex; gap: 8px; width: 100%; max-width: 560px; margin-bottom: 14px; }
    .search-field { position: relative; flex: 1; display: flex; align-items: center; }
    .search-icon { position: absolute; left: 14px; color: var(--ink-faint); pointer-events: none; }
    .search-field input {
      width: 100%; padding: 11px 38px; font-size: var(--text-body);
      border: 1px solid var(--border-strong); border-radius: var(--radius-sm);
      background: var(--surface); outline: none; transition: border-color 140ms ease;
    }
    .search-field input::placeholder { color: var(--ink-faint); }
    .search-field input:focus { border-color: var(--accent); }
    .kbd-hint {
      position: absolute; right: 12px; padding: 2px 7px; border-radius: var(--radius-sm);
      border: 1px solid var(--border); background: var(--bg); color: var(--ink-faint);
      font-family: inherit; font-size: var(--text-label); line-height: 1.25; pointer-events: none;
    }
    .search-submit { padding: 11px 20px; flex-shrink: 0; }

    .suggest-list {
      position: absolute; top: calc(100% + 6px); left: 0; right: 92px;
      background: var(--surface); border: 1px solid var(--border-strong);
      border-radius: var(--radius-md); list-style: none; margin: 0; padding: 6px;
      text-align: left; z-index: 20;
    }
    .suggest-list button {
      width: 100%; border: none; background: transparent; padding: 8px 10px;
      border-radius: 6px; display: flex; align-items: center; gap: 10px;
      cursor: pointer; text-align: left;
    }
    .suggest-list button:hover, .suggest-list button.active { background: var(--surface-subtle); }
    .suggest-kind { font-size: var(--text-label); text-transform: capitalize; color: var(--ink-faint); min-width: 48px; }
    .suggest-text { font-size: var(--text-meta); }

    .quick-links { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 20px; font-size: var(--text-meta); color: var(--ink-muted); }
    .quick-links a, .wander-link {
      padding: 8px 0; min-height: 40px; display: inline-flex; align-items: center; gap: 6px;
      border: none; border-bottom: 1px solid transparent; background: none;
      font-size: inherit; color: inherit; cursor: pointer;
      transition: color 120ms ease, border-color 120ms ease;
    }
    .quick-links a:hover, .wander-link:hover:not(:disabled) { color: var(--ink); border-bottom-color: var(--ink); }
    .wander-link:disabled { opacity: 0.5; cursor: wait; }
    .pd-dot { width: 7px; height: 7px; border-radius: 999px; background: var(--pd-ink); flex-shrink: 0; }
    .wander-link { color: var(--accent); font-weight: 500; border-bottom-color: var(--accent-border); }
    .wander-link:hover:not(:disabled) { color: var(--accent-hover); border-bottom-color: var(--accent-hover); }

    .hero-plate { width: 100%; }

    .exhibitions-preview { padding-top: 24px; padding-bottom: 20px; }
    .ex-preview-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 24px; }
    .ex-card { display: flex; flex-direction: column; text-decoration: none; color: inherit; }
    .ex-cover {
      aspect-ratio: 4 / 3; background: var(--surface-subtle); border-radius: var(--radius-sm);
      overflow: hidden; margin-bottom: 10px;
      img {
        width: 100%; height: 100%; object-fit: cover; display: block;
        transition: transform 280ms cubic-bezier(0.22, 1, 0.36, 1);
      }
    }
    .ex-card:hover .ex-cover img { transform: scale(1.02); }
    .ex-cover-fallback {
      width: 100%; height: 100%; padding: 16px; display: flex; align-items: flex-end;
      border: 1px solid var(--border); border-radius: var(--radius-sm);
      font-family: var(--font-serif); font-size: 1.25rem; color: var(--ink);
    }
    .ex-title {
      margin: 0 0 3px; font-family: var(--font-serif); font-size: 1.35rem;
      font-weight: 400; line-height: 1.2; color: var(--ink);
    }
    .ex-card:hover .ex-title { text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 3px; }
    .ex-sub { margin: 0 0 4px; font-size: var(--text-meta); color: var(--ink-muted); line-height: 1.4; }
    .ex-meta { font-size: var(--text-label); color: var(--ink-faint); }

    .wings-section { padding-top: 32px; padding-bottom: 12px; }
    .directory-head { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; margin-bottom: 14px; }
    .directory-head h2 { font-family: var(--font-serif); font-size: 1.375rem; font-weight: 400; line-height: 1.2; margin: 0; }
    .directory-note, .wing-count { font-size: var(--text-label); color: var(--ink-faint); }

    .wings-strip {
      display: grid; grid-template-columns: repeat(5, minmax(0, 1fr));
      border-top: 1px solid var(--border); border-bottom: 1px solid var(--border);
    }
    .wing-tile {
      position: relative; display: flex; flex-direction: column; justify-content: space-between;
      gap: 6px; padding: 14px; border-right: 1px solid var(--border); border-bottom: 1px solid var(--border);
      transition: background 140ms ease;
    }
    .wing-tile:nth-child(5n), .wing-tile:last-child { border-right: none; }
    .wing-tile:nth-child(n + 6) { border-bottom: none; }
    .wing-tile:hover { background: var(--surface-subtle); }
    .wing-tile::before {
      content: ''; position: absolute; top: -1px; left: 0; right: 0; height: 2px;
      background: var(--tile-accent, var(--accent)); transform: scaleX(0);
      transform-origin: left center; transition: transform 220ms cubic-bezier(0.16, 1, 0.3, 1);
      pointer-events: none;
    }
    .wing-tile:hover::before, .wing-tile:focus-visible::before { transform: scaleX(1); }
    .wing-name { display: inline-flex; align-items: flex-start; gap: 7px; font-size: var(--text-meta); font-weight: 500; line-height: 1.3; }
    .wing-name .museum-dot { margin-top: 5px; }
    .wing-count { padding-left: 14px; }

    .featured { padding-top: 40px; padding-bottom: 24px; }
    .diptych-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 28px; margin-bottom: 32px; }
    .shelf-3d { padding-bottom: 72px; }

    .section-header {
      display: flex; align-items: baseline; justify-content: space-between; gap: 16px;
      margin-bottom: 20px;
    }
    .section-header h2 {
      font-family: var(--font-serif); font-size: var(--text-title); font-weight: 400;
      line-height: 1.2; letter-spacing: -0.01em; margin: 0;
    }
    .section-title-group { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 14px; }
    .section-sub, .view-all, .empty-state p { font-size: var(--text-meta); color: var(--ink-muted); }
    .view-all { display: inline-flex; align-items: center; gap: 4px; white-space: nowrap; flex-shrink: 0; }
    .view-all:hover { color: var(--ink); }

    .empty-state {
      padding: 36px 24px; border: 1px solid var(--border); border-radius: var(--radius-sm);
      background: var(--surface-subtle); display: flex; align-items: center;
      justify-content: space-between; gap: 16px;
    }
    .empty-state p { margin: 0; }

    @media (prefers-reduced-motion: reduce) {
      .wing-tile::before { transform: none; opacity: 0; transition: opacity 120ms ease; }
      .wing-tile:hover::before, .wing-tile:focus-visible::before { opacity: 1; }
    }
    @media (hover: none) { .kbd-hint { display: none; } }

    @media (max-width: 960px) {
      .hero { grid-template-columns: 1fr; gap: 32px; padding-top: 32px; padding-bottom: 32px; }
      .hero-title { max-width: none; }
      .ex-preview-grid { grid-template-columns: 1fr; gap: 24px; }
      .wings-strip { grid-template-columns: repeat(2, minmax(0, 1fr)); }
      .wing-tile { border-right: 1px solid var(--border); border-bottom: 1px solid var(--border); }
      .wing-tile:nth-child(5n) { border-right: 1px solid var(--border); }
      .wing-tile:nth-child(n + 6) { border-bottom: 1px solid var(--border); }
      .wing-tile:nth-child(2n) { border-right: none; }
      .wing-tile:nth-child(odd):last-child { grid-column: 1 / -1; border-right: none; }
      .wing-tile:last-child, .wing-tile:nth-last-child(2):nth-child(odd) { border-bottom: none; }
    }
    @media (max-width: 640px) {
      .hero { padding-top: 24px; padding-bottom: 28px; gap: 24px; }
      .hero-title { margin-bottom: 20px; }
      .search-box { gap: 6px; }
      .search-field input { padding-right: 14px; }
      .kbd-hint { display: none; }
      .search-submit { padding: 11px 16px; }
      .suggest-list { right: 0; }
      .wing-tile { padding: 12px 10px; }
      .featured { padding-top: 32px; }
      .diptych-grid { grid-template-columns: 1fr; gap: 24px; margin-bottom: 24px; }
      .shelf-3d { padding-bottom: 56px; }
      .empty-state { flex-direction: column; align-items: flex-start; }
    }
  `,
})
export class HomeComponent implements OnInit {
  private readonly api = inject(CurioApiService);
  private readonly auth = inject(AuthService);
  private readonly router = inject(Router);
  private readonly title = inject(Title);
  private readonly searchInputRef = viewChild<ElementRef<HTMLInputElement>>('searchInput');

  query = '';
  readonly todayLabel = new Intl.DateTimeFormat('en-US', {
    month: 'short',
    day: 'numeric',
  }).format(new Date());
  readonly skeletons = [1, 2, 3, 4, 5, 6];
  readonly items = signal<ObjectSummary[]>([]);
  readonly exhibitions = signal<ExhibitionSummary[]>([]);
  readonly failedExImages = signal<Set<string>>(new Set());
  readonly recommended = signal<ObjectSummary[]>([]);
  readonly raw3d = signal<ObjectSummary[]>([]);
  readonly sourceFacets = signal<FacetBucket[]>([]);
  readonly loading = signal(true);
  readonly loadError = signal(false);
  readonly wandering = signal(false);
  readonly searchFocused = signal(false);
  readonly suggestions = signal<SuggestItem[]>([]);
  readonly activeSuggestIndex = signal(-1);
  private suggestTimer: ReturnType<typeof setTimeout> | null = null;

  readonly leadItem = computed(() => this.items()[0] ?? null);
  readonly diptychItems = computed(() => this.items().slice(1, 3));
  readonly archiveItems = computed(() => this.items().slice(3, 7));

  readonly homeExhibitions = computed(() => {
    const list = this.exhibitions();
    if (list.length === 0) return [];
    const featured = list.find((e) => e.is_featured);
    const ordered = featured ? [featured, ...list.filter((e) => e.slug !== featured.slug)] : list;
    return ordered.slice(0, 3);
  });

  onExImgError(slug: string): void {
    this.failedExImages.update((prev) => {
      const next = new Set(prev);
      next.add(slug);
      return next;
    });
  }

  readonly highlights3d = computed(() => {
    const shownIds = new Set(this.items().map((i) => i.id));
    const all3d = this.raw3d();
    const fresh = all3d.filter((item) => !shownIds.has(item.id));
    if (fresh.length >= 4) return fresh.slice(0, 4);
    const seen = new Set(fresh.map((i) => i.id));
    return [...fresh, ...all3d.filter((i) => !seen.has(i.id))].slice(0, 4);
  });

  readonly museumWings = computed<MuseumWing[]>(() => {
    const facets = this.sourceFacets();
    if (facets.length === 0) {
      return DEFAULT_WINGS.map((w) => ({ ...w, count: null }));
    }
    const byId = new Map(facets.map((f) => [f.value, f.count]));
    return DEFAULT_WINGS.map((w) => ({
      ...w,
      count: byId.get(w.id) ?? null,
    }));
  });

  readonly totalCatalogCount = computed<number | null>(() => {
    const facets = this.sourceFacets();
    if (facets.length === 0) return null;
    return facets.reduce((sum, f) => sum + f.count, 0);
  });

  constructor() {
    effect(() => {
      if (this.auth.user()) {
        this.auth.getRecommendations(4).subscribe({
          next: (recs) => this.recommended.set(recs),
          error: () => this.recommended.set([]),
        });
      } else {
        this.recommended.set([]);
      }
    });
  }

  ngOnInit(): void {
    this.title.setTitle('Curio — Open Museum Collections');
    this.loadFeatured();
    this.api.getExhibitions().subscribe({
      next: (res) => this.exhibitions.set(res.exhibitions),
      error: () => this.exhibitions.set([]),
    });
    this.api.searchObjects({ has_3d: true, limit: 24, sort: 'discovery' }).subscribe({
      next: (res) => this.raw3d.set(res.items),
      error: () => this.raw3d.set([]),
    });
  }

  loadFeatured(): void {
    this.loading.set(true);
    this.loadError.set(false);
    this.api.searchObjects({ limit: 7, sort: 'discovery' }).subscribe({
      next: (res) => {
        this.items.set(res.items);
        this.sourceFacets.set(res.facets?.sources ?? []);
        this.loading.set(false);
      },
      error: () => {
        this.loading.set(false);
        this.loadError.set(true);
      },
    });
  }

  onGlobalKeydown(event: KeyboardEvent): void {
    if (event.key !== '/' || event.metaKey || event.ctrlKey || event.altKey) return;
    const target = event.target as HTMLElement | null;
    if (
      target &&
      (target.tagName === 'INPUT' ||
        target.tagName === 'TEXTAREA' ||
        target.tagName === 'SELECT' ||
        target.isContentEditable)
    ) {
      return;
    }
    const input = this.searchInputRef()?.nativeElement;
    if (input) {
      event.preventDefault();
      input.focus();
    }
  }

  onSearchKeydown(event: KeyboardEvent): void {
    const list = this.suggestions();
    if (list.length === 0) return;

    if (event.key === 'ArrowDown') {
      event.preventDefault();
      this.activeSuggestIndex.update((i) => (i + 1) % list.length);
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      this.activeSuggestIndex.update((i) => (i <= 0 ? list.length - 1 : i - 1));
    } else if (event.key === 'Enter') {
      const idx = this.activeSuggestIndex();
      if (idx >= 0 && idx < list.length) {
        event.preventDefault();
        this.pickSuggestion(list[idx]);
      }
    } else if (event.key === 'Escape') {
      this.suggestions.set([]);
      this.activeSuggestIndex.set(-1);
    }
  }

  onQueryInput(): void {
    if (this.suggestTimer) clearTimeout(this.suggestTimer);
    this.activeSuggestIndex.set(-1);
    const trimmed = this.query.trim();
    if (trimmed.length < 2) {
      this.suggestions.set([]);
      return;
    }
    this.suggestTimer = setTimeout(() => {
      this.api.suggest(trimmed, 6).subscribe({
        next: (list) => {
          this.suggestions.set(list);
          this.activeSuggestIndex.set(-1);
        },
        error: () => this.suggestions.set([]),
      });
    }, 180);
  }

  pickSuggestion(s: SuggestItem): void {
    this.suggestions.set([]);
    this.activeSuggestIndex.set(-1);
    if (s.kind === 'maker') {
      this.router.navigate(['/collections'], { queryParams: { maker: s.text } });
    } else if (s.kind === 'tag') {
      this.router.navigate(['/collections'], { queryParams: { tag: s.text } });
    } else {
      this.router.navigate(['/collections'], { queryParams: { q: s.text } });
    }
  }

  onSearchBlur(): void {
    this.searchFocused.set(false);
    setTimeout(() => {
      this.suggestions.set([]);
      this.activeSuggestIndex.set(-1);
    }, 150);
  }

  submitSearch(): void {
    this.suggestions.set([]);
    this.activeSuggestIndex.set(-1);
    const q = this.query.trim();
    this.router.navigate(['/collections'], {
      queryParams: q ? { q } : {},
    });
  }

  wanderRandom(): void {
    this.wandering.set(true);
    this.api.searchObjects({ limit: 48, sort: 'discovery' }).subscribe({
      next: (res) => {
        this.wandering.set(false);
        if (res.items.length > 0) {
          const pick = res.items[Math.floor(Math.random() * res.items.length)];
          this.router.navigate(['/collections', pick.id]);
        }
      },
      error: () => this.wandering.set(false),
    });
  }

  formatCount(n: number): string {
    return n.toLocaleString('en-US');
  }
}
