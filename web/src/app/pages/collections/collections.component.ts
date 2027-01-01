import {
  Component,
  ElementRef,
  OnDestroy,
  OnInit,
  computed,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Title } from '@angular/platform-browser';
import { ActivatedRoute, Params, Router } from '@angular/router';
import { Subject, Subscription, of } from 'rxjs';
import { catchError, map, switchMap } from 'rxjs/operators';
import { ObjectCardComponent } from '../../components/object-card.component';
import {
  ObjectSummary,
  PIGMENT_SWATCHES,
  SearchFacets,
  SearchParams,
  licenseLabel,
  museumName,
  pigmentLabel,
} from '../../models/curio.models';
import { CollectionsStateService } from '../../services/collections-state.service';
import { CurioApiService } from '../../services/curio-api.service';

interface EraPreset {
  label: string;
  min: number | null;
  max: number | null;
}

const ERA_PRESETS: EraPreset[] = [
  { label: 'Antiquity', min: null, max: 499 },
  { label: 'Medieval', min: 500, max: 1450 },
  { label: 'Early Modern', min: 1451, max: 1799 },
  { label: '19th c.', min: 1800, max: 1899 },
  { label: 'Modern', min: 1900, max: 1959 },
  { label: 'Space Age', min: 1960, max: null },
];

@Component({
  selector: 'app-collections',
  standalone: true,
  imports: [FormsModule, ObjectCardComponent],
  host: {
    '(document:click)': 'onDocumentClick($event)',
    '(document:keydown)': 'onGlobalKeydown($event)',
  },
  template: `
    <div class="page-shell">
      <div class="container page-head">
        <h1 class="page-title">
          @if (headingMuseumId(); as mid) {
            <span class="museum-dot" [class]="mid" aria-hidden="true"></span>
          }
          {{ pageHeading() }}
        </h1>
        @if (totalMatchCount(); as total) {
          <span class="result-count tabular">
            {{ formatCount(total) }} {{ hasActiveFilters() ? 'matching' : 'catalogued' }} works
          </span>
        } @else if (!loading()) {
          <span class="result-count tabular">0 matching works</span>
        }
      </div>

      <header class="toolbar-wrap">
        <div class="container toolbar">
          <div class="toolbar-primary">
          <form (ngSubmit)="applySearchText()" class="search-form" role="search">
            <svg
              class="search-icon"
              width="15"
              height="15"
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
              aria-label="Search collections"
              [(ngModel)]="qInput"
              (focus)="searchFocused.set(true)"
              (blur)="searchFocused.set(false)"
              (input)="onSearchInput()"
              placeholder="Search titles, makers, mediums..."
              autocomplete="off"
            />
            @if (qInput) {
              <button
                type="button"
                class="search-clear"
                aria-label="Clear search"
                (click)="clearSearch()"
              >
                <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path
                    d="M4 4l8 8M12 4l-8 8"
                    stroke="currentColor"
                    stroke-width="1.5"
                    stroke-linecap="round"
                  />
                </svg>
              </button>
            } @else if (!searchFocused()) {
              <kbd class="kbd-hint" aria-hidden="true">/</kbd>
            }
          </form>

          <div class="toolbar-controls">
            <div class="museums-wrap" #museumsWrap>
              <button
                type="button"
                class="tool-btn"
                [class.active]="museumsOpen() || selectedSources().length > 0"
                [attr.aria-expanded]="museumsOpen()"
                aria-haspopup="true"
                (click)="museumsOpen.set(!museumsOpen())"
              >
                @if (selectedSources().length === 1) {
                  <span class="museum-dot" [class]="selectedSources()[0]" aria-hidden="true"></span>
                  <span class="btn-truncate">{{ fullSourceName(selectedSources()[0]) }}</span>
                } @else if (selectedSources().length > 1) {
                  <span>Museums ({{ selectedSources().length }})</span>
                } @else {
                  <span>All museums</span>
                }
                <svg
                  class="chevron"
                  [class.open]="museumsOpen()"
                  width="14"
                  height="14"
                  viewBox="0 0 16 16"
                  fill="none"
                  aria-hidden="true"
                >
                  <path
                    d="M4 6l4 4 4-4"
                    stroke="currentColor"
                    stroke-width="1.5"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                  />
                </svg>
              </button>

              @if (museumsOpen()) {
                <div class="museums-menu" role="group" aria-label="Filter by museum">
                  <div class="menu-head">
                    <span class="menu-title">Museum Wings</span>
                    @if (selectedSources().length > 0) {
                      <button
                        type="button"
                        class="menu-reset"
                        (click)="updateQuery({ source: null })"
                      >
                        Show all
                      </button>
                    }
                  </div>
                  @if (facets(); as f) {
                    @for (b of f.sources; track b.value) {
                      <label class="menu-item">
                        <input
                          type="checkbox"
                          [checked]="selectedSources().includes(b.value)"
                          (change)="toggleSource(b.value)"
                        />
                        <span class="museum-dot" [class]="b.value" aria-hidden="true"></span>
                        <span class="menu-name">{{ b.label || fullSourceName(b.value) }}</span>
                        <span class="menu-count tabular">{{ formatCount(b.count) }}</span>
                      </label>
                    }
                  }
                </div>
              }
            </div>

            <button
              type="button"
              class="tool-btn"
              [class.active]="moreOpen() || secondaryFilterCount() > 0"
              (click)="moreOpen.set(!moreOpen())"
              [attr.aria-expanded]="moreOpen()"
            >
              <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                <path
                  d="M2.5 4.5h11M4.5 8h7M6.5 11.5h3"
                  stroke="currentColor"
                  stroke-width="1.5"
                  stroke-linecap="round"
                />
              </svg>
              <span>Filters{{ secondaryFilterCount() > 0 ? ' (' + secondaryFilterCount() + ')' : '' }}</span>
            </button>

            <label class="sort-wrap">
              <span class="sr-only">Sort objects</span>
              <select
                aria-label="Sort objects"
                class="tool-select"
                [ngModel]="sort()"
                (ngModelChange)="updateQuery({ sort: $event })"
              >
                <option value="discovery">Sort: Discovery</option>
                <option value="relevance">Sort: Relevance</option>
                <option value="date_asc">Sort: Oldest first</option>
                <option value="date_desc">Sort: Newest date</option>
                <option value="newest">Sort: Recently added</option>
              </select>
            </label>
          </div>
        </div>

        @if (moreOpen()) {
          <div class="drawer">
            <div class="drawer-field">
              <span class="field-label">Access &amp; Media</span>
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
                  <span>3D Models <span class="tabular">({{ facets()?.has_3d_count ?? 0 }})</span></span>
                </label>
              </div>
            </div>

            <div class="drawer-field drawer-era">
              <span class="field-label">Historical Era &amp; Year (negative = BCE)</span>
              <div class="era-presets">
                @for (era of eraPresets; track era.label) {
                  <button
                    type="button"
                    class="era-chip"
                    [class.active]="isEraActive(era)"
                    (click)="toggleEra(era)"
                  >
                    {{ era.label }}
                  </button>
                }
              </div>
              <div class="year-pair">
                <input
                  type="number"
                  name="yearMin"
                  aria-label="Start year"
                  [(ngModel)]="yearMinInput"
                  placeholder="From year"
                  (change)="applyYears()"
                />
                <input
                  type="number"
                  name="yearMax"
                  aria-label="End year"
                  [(ngModel)]="yearMaxInput"
                  placeholder="To year"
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

            <div class="drawer-field drawer-pigment">
              <span class="field-label">Dominant Pigment</span>
              <div class="pigment-row" role="group" aria-label="Filter by dominant pigment">
                @for (sw of pigmentSwatches; track sw.id) {
                  <button
                    type="button"
                    class="pigment-btn"
                    [class.active]="color() === sw.id"
                    [attr.aria-pressed]="color() === sw.id"
                    [title]="sw.label"
                    (click)="updateQuery({ color: color() === sw.id ? null : sw.id })"
                  >
                    <span class="swatch-dot" [style.background]="sw.hex" aria-hidden="true"></span>
                    <span>{{ sw.label }}</span>
                  </button>
                }
              </div>
            </div>
          </div>
        }

          @if (hasActiveFilters()) {
            <div class="active-bar">
              @for (src of selectedSources(); track src) {
                <button type="button" class="active-tag" (click)="toggleSource(src)">
                  <span class="museum-dot" [class]="src" aria-hidden="true"></span>
                  {{ fullSourceName(src) }}
                  <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                    <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>
                  </svg>
                </button>
              }
              @if (publicDomain() === true) {
                <button type="button" class="active-tag pd" (click)="updateQuery({ public_domain: null })">
                  Public Domain
                  <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                    <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>
                  </svg>
                </button>
              }
              @if (has3d() === true) {
                <button type="button" class="active-tag" (click)="updateQuery({ has_3d: null })">
                  3D Models
                  <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                    <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>
                  </svg>
                </button>
              }
              @if (yearRangeLabel(); as yr) {
                <button type="button" class="active-tag tabular" (click)="updateQuery({ year_min: null, year_max: null })">
                  {{ yr }}
                  <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                    <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>
                  </svg>
                </button>
              }
              @if (license(); as lic) {
                <button type="button" class="active-tag" (click)="updateQuery({ license: null })">
                  {{ labelForLicense(lic) }}
                  <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                    <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>
                  </svg>
                </button>
              }
              @if (objectType(); as ot) {
                <button type="button" class="active-tag" (click)="updateQuery({ object_type: null })">
                  {{ ot }}
                  <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                    <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>
                  </svg>
                </button>
              }
              @if (maker(); as mk) {
                <button type="button" class="active-tag" (click)="updateQuery({ maker: null })">
                  Maker: {{ mk }}
                  <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                    <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>
                  </svg>
                </button>
              }
              @if (tag(); as tg) {
                <button type="button" class="active-tag" (click)="updateQuery({ tag: null })">
                  Tag: {{ tg }}
                  <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                    <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>
                  </svg>
                </button>
              }
              @if (color(); as clr) {
                <button type="button" class="active-tag" (click)="updateQuery({ color: null })">
                  <span class="swatch-dot" [style.background]="pigmentHex(clr)" aria-hidden="true"></span>
                  {{ labelForPigment(clr) }}
                  <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                    <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>
                  </svg>
                </button>
              }
              <button type="button" class="reset-link" (click)="clearFilters()">Clear all</button>
            </div>
          }
        </div>
      </header>

      <section class="container results-section" aria-label="Collection results">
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
          <div class="gallery-grid" [class.is-updating]="loading()">
            @for (item of items(); track item.id; let idx = $index) {
              <app-object-card [item]="item" [eager]="idx < 4" />
            }
          </div>

          <div class="pager">
            @if (totalMatchCount(); as total) {
              <span class="pager-status tabular">
                Showing {{ formatCount(items().length) }} of {{ formatCount(total) }} works
              </span>
            }
            <div class="pager-actions">
              @if (nextCursor()) {
                <button
                  type="button"
                  class="btn"
                  [disabled]="loadingMore()"
                  (click)="loadMore()"
                >
                  {{ loadingMore() ? 'Loading...' : 'Load more' }}
                </button>
              }
              @if (items().length > 24) {
                <button type="button" class="top-link" (click)="scrollToTop()">
                  Back to top
                  <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                    <path
                      d="M8 12.5V3.5M8 3.5L4 7.5M8 3.5L12 7.5"
                      stroke="currentColor"
                      stroke-width="1.5"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                    />
                  </svg>
                </button>
              }
            </div>
          </div>
        }
      </section>
    </div>
  `,
  styles: `
    .page-head {
      display: flex; align-items: baseline; justify-content: space-between;
      flex-wrap: wrap; gap: 8px 20px; padding-bottom: 8px;
    }
    .page-title {
      margin: 0; font-family: var(--font-serif); font-size: clamp(1.875rem, 3.2vw, 2.375rem);
      font-weight: 400; line-height: 1.08; letter-spacing: -0.015em;
      display: inline-flex; align-items: center; gap: 10px;
    }
    .page-title .museum-dot { width: 9px; height: 9px; }
    .result-count { font-size: var(--text-label); color: var(--ink-faint); white-space: nowrap; }

    .toolbar-wrap {
      position: sticky; top: 58px; z-index: 20; background: var(--bg);
      border-bottom: 1px solid var(--border);
    }
    .toolbar { display: flex; flex-direction: column; gap: 12px; padding-top: 10px; padding-bottom: 14px; }
    .toolbar-primary { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 14px; }

    .search-form { position: relative; flex: 1 1 320px; max-width: 560px; display: flex; align-items: center; }
    .search-icon { position: absolute; left: 13px; color: var(--ink-faint); pointer-events: none; }
    .search-form input {
      width: 100%; height: 40px; padding: 8px 36px; font-size: var(--text-meta);
      border: 1px solid var(--border-strong); border-radius: var(--radius-sm);
      background: var(--surface); outline: none; transition: border-color 140ms ease;
    }
    .search-form input::placeholder { color: var(--ink-faint); }
    .search-form input:focus { border-color: var(--accent); }
    .search-clear {
      position: absolute; right: 8px; width: 26px; height: 26px; border: none;
      border-radius: var(--radius-sm); background: transparent; color: var(--ink-muted);
      display: inline-flex; align-items: center; justify-content: center; cursor: pointer;
    }
    .search-clear:hover { background: var(--surface-subtle); color: var(--ink); }

    .toolbar-controls { margin-left: auto; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }

    .tool-btn, .tool-select {
      height: 40px; padding: 0 13px; border: 1px solid var(--border-strong);
      border-radius: var(--radius-sm); background: var(--surface); color: var(--ink);
      font-size: var(--text-meta); display: inline-flex; align-items: center; gap: 7px;
      cursor: pointer; transition: background 140ms ease, border-color 140ms ease, color 140ms ease;
    }
    .tool-btn:hover, .tool-select:hover { background: var(--surface-subtle); border-color: var(--ink); }
    .tool-btn.active { border-color: var(--accent); background: var(--accent-soft); color: var(--accent-hover); font-weight: 500; }
    .btn-truncate { max-width: 220px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .chevron { color: var(--ink-faint); transition: transform 160ms ease; flex-shrink: 0; }
    .chevron.open { transform: rotate(180deg); }

    .museums-wrap { position: relative; }
    .museums-menu {
      position: absolute; top: calc(100% + 6px); right: 0; z-index: 25;
      min-width: 330px; padding: 8px; background: var(--surface);
      border: 1px solid var(--border-strong); border-radius: var(--radius-md);
      display: flex; flex-direction: column; gap: 2px;
    }
    .menu-head {
      display: flex; align-items: center; justify-content: space-between;
      padding: 4px 8px 8px; margin-bottom: 2px; border-bottom: 1px solid var(--border);
    }
    .menu-title { font-size: var(--text-label); font-weight: 500; color: var(--ink-faint); }
    .menu-reset {
      border: none; background: none; padding: 0; font-size: var(--text-label);
      color: var(--accent); cursor: pointer; text-decoration: underline;
    }
    .menu-item {
      display: flex; align-items: center; gap: 9px; padding: 8px;
      border-radius: 6px; font-size: var(--text-meta); cursor: pointer;
    }
    .menu-item:hover { background: var(--surface-subtle); }
    .menu-item input { margin: 0; accent-color: var(--accent); }
    .menu-name { flex: 1; line-height: 1.3; }
    .menu-count { font-size: var(--text-label); color: var(--ink-faint); }

    .drawer {
      display: grid;
      grid-template-columns: minmax(180px, 0.9fr) minmax(280px, 1.5fr) minmax(180px, 1fr) minmax(180px, 1fr);
      gap: 18px 24px; padding: 14px 16px;
      background: var(--surface-subtle); border-radius: var(--radius-sm);
    }
    .drawer-field { display: flex; flex-direction: column; gap: 8px; }
    .drawer-field select, .drawer-field input[type='number'] {
      height: 36px; padding: 6px 10px; border: 1px solid var(--border-strong);
      border-radius: var(--radius-sm); background: var(--surface); font-size: var(--text-meta);
    }
    .field-label { font-size: var(--text-label); color: var(--ink-faint); font-weight: 500; }
    .inline-checks { display: flex; flex-direction: column; gap: 8px; }
    .check { display: inline-flex; align-items: center; gap: 8px; font-size: var(--text-meta); cursor: pointer; }
    .check input { accent-color: var(--accent); }

    .era-presets { display: flex; flex-wrap: wrap; gap: 6px; }
    .era-chip {
      padding: 4px 10px; border: 1px solid var(--border-strong); border-radius: var(--radius-sm);
      background: transparent; font-size: var(--text-label); color: var(--ink-muted); cursor: pointer;
      transition: background 120ms ease, border-color 120ms ease, color 120ms ease;
    }
    .era-chip:hover { background: var(--surface-subtle); color: var(--ink); }
    .era-chip.active { background: var(--ink); border-color: var(--ink); color: var(--bg); }
    .year-pair { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; max-width: 280px; }

    .drawer-pigment { grid-column: 1 / -1; }
    .pigment-row { display: flex; flex-wrap: wrap; gap: 6px; }
    .pigment-btn {
      display: inline-flex; align-items: center; gap: 6px; padding: 4px 9px;
      border: 1px solid var(--border-strong); border-radius: var(--radius-sm);
      background: var(--surface); font-size: var(--text-label); color: var(--ink-muted); cursor: pointer;
    }
    .pigment-btn:hover { border-color: var(--ink); color: var(--ink); }
    .pigment-btn.active { border-color: var(--accent); background: var(--accent-soft); color: var(--accent-hover); font-weight: 500; }
    .swatch-dot { width: 10px; height: 10px; border-radius: 2px; flex-shrink: 0; border: 1px solid rgba(23, 22, 20, 0.16); }

    .active-bar { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 8px; padding-top: 2px; }
    .active-tag {
      display: inline-flex; align-items: center; gap: 6px; padding: 4px 9px;
      border-radius: var(--radius-sm); border: 1px solid var(--accent-border);
      background: var(--accent-soft); color: var(--accent-hover);
      font-size: var(--text-label); cursor: pointer;
    }
    .active-tag.pd { border-color: #b7dec4; background: var(--pd-soft); color: var(--pd-ink); }
    .reset-link {
      border: none; background: none; color: var(--ink-muted); font-size: var(--text-label);
      text-decoration: underline; cursor: pointer; padding: 4px 2px;
    }
    .reset-link:hover { color: var(--ink); }

    .results-section { padding-top: 28px; }
    .gallery-grid.is-updating { opacity: 0.55; transition: opacity 160ms ease; }

    .pager {
      display: flex; flex-direction: column; align-items: center; gap: 14px;
      margin-top: 48px; padding-top: 8px;
    }
    .pager-status { font-size: var(--text-label); color: var(--ink-faint); }
    .pager-actions { display: flex; align-items: center; gap: 16px; }
    .top-link {
      display: inline-flex; align-items: center; gap: 5px; border: none; background: none;
      font-size: var(--text-meta); color: var(--ink-muted); cursor: pointer; padding: 8px 4px;
    }
    .top-link:hover { color: var(--ink); }

    .empty-state { padding: 64px 20px; text-align: center; color: var(--ink-muted); }
    .empty-state p { margin: 0 auto 18px; }
    .empty-actions { display: flex; justify-content: center; gap: 10px; }

    @media (max-width: 1024px) {
      .drawer { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    }

    @media (max-width: 900px) {
      .toolbar-controls { margin-left: 0; width: 100%; }
      .search-form { max-width: none; }
    }

    @media (max-width: 640px) {
      .toolbar-wrap { position: static; }
      .toolbar-controls { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
      .museums-wrap { grid-column: 1 / -1; }
      .museums-wrap .tool-btn, .tool-btn, .tool-select { width: 100%; justify-content: space-between; min-height: 44px; }
      .museums-menu { left: 0; right: 0; min-width: 0; }
      .btn-truncate { max-width: none; }
      .drawer { grid-template-columns: 1fr; }
      .year-pair { max-width: none; }
      .results-section { padding-top: 22px; }
    }
  `,
})
export class CollectionsComponent implements OnInit, OnDestroy {
  private readonly api = inject(CurioApiService);
  private readonly collectionsState = inject(CollectionsStateService);
  private readonly route = inject(ActivatedRoute);
  private readonly router = inject(Router);
  private readonly title = inject(Title);
  private readonly searchInputRef = viewChild<ElementRef<HTMLInputElement>>('searchInput');
  private readonly museumsWrapRef = viewChild<ElementRef<HTMLElement>>('museumsWrap');

  qInput = '';
  yearMinInput: number | null = null;
  yearMaxInput: number | null = null;
  readonly skeletons = [1, 2, 3, 4, 5, 6, 7, 8];
  readonly eraPresets = ERA_PRESETS;
  readonly pigmentSwatches = PIGMENT_SWATCHES;

  private searchTimer: ReturnType<typeof setTimeout> | null = null;
  private currentParamKey = '';
  private readonly fetchTrigger$ = new Subject<{ append: boolean }>();
  private readonly subs = new Subscription();

  readonly moreOpen = signal(false);
  readonly museumsOpen = signal(false);
  readonly searchFocused = signal(false);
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
  readonly color = signal<string | undefined>(undefined);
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
    if (this.color()) n++;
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

  readonly headingMuseumId = computed<string | null>(() => {
    const sources = this.selectedSources();
    return sources.length === 1 && !this.q() ? sources[0] : null;
  });

  readonly pageHeading = computed<string>(() => {
    const q = this.q();
    if (q) return `“${q}”`;
    const sources = this.selectedSources();
    if (sources.length === 1) return museumName(sources[0]);
    const mk = this.maker();
    if (mk) return mk;
    const tg = this.tag();
    if (tg) return tg;
    return 'Collections';
  });

  readonly totalMatchCount = computed<number | null>(() => {
    const f = this.facets();
    if (!f) return null;
    const selected = this.selectedSources();
    const buckets =
      selected.length > 0
        ? f.sources.filter((b) => selected.includes(b.value))
        : f.sources;
    return buckets.reduce((sum, b) => sum + b.count, 0);
  });

  readonly yearRangeLabel = computed<string | null>(() => {
    const min = this.yearMin();
    const max = this.yearMax();
    if (min === null && max === null) return null;
    const preset = this.eraPresets.find((e) => e.min === min && e.max === max);
    if (preset) return preset.label;
    const fmt = (y: number) => (y < 0 ? `${Math.abs(y)} BCE` : y === 0 ? 'BCE' : `${y}`);
    if (min !== null && max !== null) return `${fmt(min)}–${fmt(max)}`;
    if (min !== null) return `From ${fmt(min)}`;
    return `Up to ${fmt(max!)}`;
  });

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

  onDocumentClick(event: MouseEvent): void {
    if (!this.museumsOpen()) return;
    const wrap = this.museumsWrapRef()?.nativeElement;
    if (wrap && !wrap.contains(event.target as Node)) {
      this.museumsOpen.set(false);
    }
  }

  onGlobalKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape' && this.museumsOpen()) {
      this.museumsOpen.set(false);
      return;
    }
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
    this.color.set(p['color'] || undefined);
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
      color: this.color(),
      sort: this.sort(),
      cursor,
      limit: 24,
    };
  }

  labelForPigment(id: string): string {
    return pigmentLabel(id);
  }

  pigmentHex(id: string): string {
    return PIGMENT_SWATCHES.find((p) => p.id === id)?.hex ?? '#78716c';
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

  clearSearch(): void {
    this.qInput = '';
    if (this.searchTimer) clearTimeout(this.searchTimer);
    this.updateQuery({ q: null });
    this.searchInputRef()?.nativeElement.focus();
  }

  applySearchText(): void {
    if (this.searchTimer) {
      clearTimeout(this.searchTimer);
      this.searchTimer = null;
    }
    const trimmed = this.qInput.trim();
    this.updateQuery({ q: trimmed || null });
  }

  isEraActive(era: EraPreset): boolean {
    return this.yearMin() === era.min && this.yearMax() === era.max;
  }

  toggleEra(era: EraPreset): void {
    if (this.isEraActive(era)) {
      this.updateQuery({ year_min: null, year_max: null });
    } else {
      this.updateQuery({ year_min: era.min, year_max: era.max });
    }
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
    this.museumsOpen.set(false);
    this.router.navigate(['/collections']);
  }

  scrollToTop(): void {
    window.scrollTo({ top: 0, behavior: 'smooth' });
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

  formatCount(n: number): string {
    return n.toLocaleString('en-US');
  }

  fullSourceName(id: string): string {
    return museumName(id);
  }

  labelForLicense(lic: string): string {
    return licenseLabel(lic);
  }
}
