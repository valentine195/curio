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

interface SimultaneityPair {
  left: ObjectSummary;
  right: ObjectSummary;
  yearGap: number | null;
}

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
          <div class="tl-head-actions">
            <button
              type="button"
              class="btn-secondary tl-copy-btn"
              [class.copied]="linkCopied()"
              (click)="copyShareLink()"
              aria-live="polite"
            >
              @if (linkCopied()) {
                <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                  <path d="M3.5 8.5 6.5 11.5 12.5 4.5" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
                Link copied
              } @else {
                <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                  <path d="M6.5 9.5 9.5 6.5M7 4.5l1.5-1.5a2.5 2.5 0 0 1 3.5 3.5L10.5 8M9 11.5 7.5 13a2.5 2.5 0 0 1-3.5-3.5L5.5 8" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
                Share era
              }
            </button>
            <a
              class="btn-secondary tl-browse-link"
              [routerLink]="['/collections']"
              [queryParams]="{ year_min: d.from, year_max: d.to, sort: 'oldest' }"
            >
              Browse all {{ d.total_in_window.toLocaleString() }}
              <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                <path d="M3 8h10M9 4l4 4-4 4" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
            </a>
          </div>
        }
      </header>

      <!-- Archival Chronology Scrubber -->
      <section class="ruler-section" aria-label="Historical eras">
        <div class="ruler-wrap">
          <div class="ruler-bar" role="tablist" aria-label="Select historical era">
            @for (era of eras(); track era.slug; let i = $index) {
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
                <span class="era-count tabular">
                  {{ era.count.toLocaleString() }}
                  <span class="era-museums">· {{ era.museum_count }}m</span>
                </span>
              </button>
            }
          </div>
          @if (activeEraIndex() >= 0 && eras().length > 0) {
            <div
              class="ruler-needle"
              aria-hidden="true"
              [style.width.%]="100 / eras().length"
              [style.transform]="'translateX(' + activeEraIndex() * 100 + '%)'"
            ></div>
          }
        </div>

        <!-- Ledger Controls: View Mode + Custom Year Window + Era Step + Serendipity -->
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

            <button
              type="button"
              class="btn-secondary surprise-btn"
              (click)="jumpToRandomEra()"
              title="Jump to a different era"
            >
              <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                <circle cx="8" cy="8" r="6" />
                <path d="M10.5 5.5 9 9l-3.5 1.5L7 7l3.5-1.5Z" stroke-linejoin="round" />
              </svg>
              Surprise era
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
              <span class="kbd-hint" aria-hidden="true"><kbd>←</kbd><kbd>→</kbd></span>
            </div>
          </form>
        </div>
      </section>

      <!-- Meanwhile, Across Museums: Curatorial Simultaneity Plaque -->
      @if (simultaneityPair(); as pair) {
        <aside class="meanwhile-bar" aria-label="Simultaneous works across museums" aria-live="polite">
          <div class="meanwhile-body">
            <span class="meanwhile-lead">
              @if (pair.yearGap !== null && pair.yearGap <= 2) {
                Made within {{ pair.yearGap === 0 ? 'the same year' : pair.yearGap + ' years' }}:
              } @else {
                Meanwhile in {{ formatSpan(data()!.from, data()!.to) }}:
              }
            </span>
            <a class="meanwhile-item" [routerLink]="['/collections', pair.left.id]">
              <span class="museum-dot" [class]="pair.left.source_id" aria-hidden="true"></span>
              <span class="meanwhile-title">{{ pair.left.title }}</span>
              <span class="meanwhile-meta tabular">
                ({{ shortMuseum(pair.left.source_id) }}{{ pair.left.year_start !== null ? ', ' + formatYear(pair.left.year_start) : '' }})
              </span>
            </a>
            <span class="meanwhile-join" aria-hidden="true">alongside</span>
            <a class="meanwhile-item" [routerLink]="['/collections', pair.right.id]">
              <span class="museum-dot" [class]="pair.right.source_id" aria-hidden="true"></span>
              <span class="meanwhile-title">{{ pair.right.title }}</span>
              <span class="meanwhile-meta tabular">
                ({{ shortMuseum(pair.right.source_id) }}{{ pair.right.year_start !== null ? ', ' + formatYear(pair.right.year_start) : '' }})
              </span>
            </a>
          </div>
          @if (allPairings().length > 1) {
            <button
              type="button"
              class="meanwhile-shuffle"
              (click)="nextPairing()"
              aria-label="Show another cross-museum pairing in this era"
            >
              <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                <path d="M2.5 5h2.3l6.4 6h2.3M11.5 9l2 2-2 2M2.5 11h2.3l1.8-1.7M9.4 6.7 11.2 5h2.3M11.5 3l2 2-2 2" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
              Another pairing
            </button>
          }
        </aside>
      }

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
          <div
            class="tl-lanes"
            [class.is-refreshing]="loading()"
            [class.enter-forward]="transitionDir() === 'forward'"
            [class.enter-backward]="transitionDir() === 'backward'"
            [attr.data-era-key]="eraRenderKey()"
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

    .tl-head-actions {
      display: inline-flex;
      align-items: center;
      gap: 0.5rem;
      flex-wrap: wrap;
    }

    .tl-browse-link,
    .tl-copy-btn,
    .surprise-btn {
      display: inline-flex;
      align-items: center;
      gap: 0.4rem;
      white-space: nowrap;
      text-decoration: none;
    }

    .tl-copy-btn.copied {
      color: var(--pd-ink);
      border-color: var(--pd-ink);
      background: var(--pd-soft);
    }

    /* Archival chronology ruler with gliding index needle */
    .ruler-section {
      margin-bottom: 1.5rem;
    }

    .ruler-wrap {
      position: relative;
      border-bottom: 1px solid var(--border);
    }

    .ruler-bar {
      display: grid;
      grid-template-columns: repeat(10, minmax(92px, 1fr));
      gap: 0.25rem;
      overflow-x: auto;
      padding-bottom: 0.35rem;
      scrollbar-width: thin;
    }

    .ruler-needle {
      position: absolute;
      left: 0;
      bottom: -1px;
      height: 2px;
      background: var(--accent);
      pointer-events: none;
      transition: transform 280ms cubic-bezier(0.16, 1, 0.3, 1);
    }

    .era-cell {
      appearance: none;
      background: transparent;
      border: 0;
      padding: 0.5rem 0.45rem 0.65rem;
      display: flex;
      flex-direction: column;
      align-items: flex-start;
      gap: 0.2rem;
      cursor: pointer;
      text-align: left;
      color: var(--ink-muted);
      border-radius: var(--radius-sm) var(--radius-sm) 0 0;
      transition: color 150ms ease, background-color 150ms ease;

      &:hover {
        color: var(--ink);
        background: var(--surface-subtle);
      }

      &.active {
        color: var(--ink);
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
      transition: background-color 180ms ease, height 280ms cubic-bezier(0.16, 1, 0.3, 1);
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

    .era-museums {
      opacity: 0.75;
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
        width: 5.15rem;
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

    .range-apply,
    .surprise-btn {
      padding: 0.38rem 0.7rem;
      font-size: var(--text-meta);
    }

    .step-group {
      display: inline-flex;
      align-items: center;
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

    .kbd-hint {
      display: inline-flex;
      gap: 0.15rem;
      margin-left: 0.3rem;

      kbd {
        font-family: var(--font-sans);
        font-size: 0.68rem;
        line-height: 1;
        padding: 0.2rem 0.32rem;
        color: var(--ink-faint);
        border: 1px solid var(--border);
        border-radius: 3px;
        background: var(--surface);
      }
    }

    /* Curatorial simultaneity plaque */
    .meanwhile-bar {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 1rem;
      padding: 0.75rem 1rem;
      margin-bottom: 2rem;
      background: var(--surface-subtle);
      border: 1px solid var(--border);
      border-radius: var(--radius-sm);
      flex-wrap: wrap;
    }

    .meanwhile-body {
      display: flex;
      align-items: baseline;
      gap: 0.45rem;
      flex-wrap: wrap;
      font-size: var(--text-meta);
      line-height: 1.45;
    }

    .meanwhile-lead {
      color: var(--ink-faint);
      font-weight: 500;
    }

    .meanwhile-item {
      display: inline-flex;
      align-items: center;
      gap: 0.35rem;
      color: var(--ink);
      text-decoration: none;

      &:hover .meanwhile-title {
        text-decoration: underline;
        text-decoration-color: var(--accent);
        text-underline-offset: 3px;
      }
    }

    .meanwhile-title {
      font-family: var(--font-serif);
      font-size: 1.08rem;
    }

    .meanwhile-meta {
      font-size: var(--text-label);
      color: var(--ink-faint);
    }

    .meanwhile-join {
      color: var(--ink-faint);
      font-style: italic;
    }

    .meanwhile-shuffle {
      appearance: none;
      display: inline-flex;
      align-items: center;
      gap: 0.35rem;
      background: transparent;
      border: 0;
      padding: 0.25rem 0.35rem;
      font-size: var(--text-label);
      font-weight: 500;
      color: var(--ink-muted);
      cursor: pointer;
      white-space: nowrap;

      &:hover {
        color: var(--accent);
      }
    }

    /* Parallel museum lanes + directional arrival */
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

    .enter-forward {
      animation: tl-arrive-fwd 240ms cubic-bezier(0.16, 1, 0.3, 1) both;
    }

    .enter-backward {
      animation: tl-arrive-bwd 240ms cubic-bezier(0.16, 1, 0.3, 1) both;
    }

    @keyframes tl-arrive-fwd {
      from {
        opacity: 0.35;
        transform: translateX(14px);
      }
      to {
        opacity: 1;
        transform: translateX(0);
      }
    }

    @keyframes tl-arrive-bwd {
      from {
        opacity: 0.35;
        transform: translateX(-14px);
      }
      to {
        opacity: 1;
        transform: translateX(0);
      }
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

    .lane-grid,
    .stream-grid {
      display: grid;
      grid-template-columns: repeat(3, minmax(0, 1fr));
      gap: 1.5rem;
    }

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

    @media (max-width: 960px) {
      .ruler-needle {
        display: none;
      }

      .era-cell.active {
        border-bottom: 2px solid var(--accent);
      }

      .kbd-hint {
        display: none;
      }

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
      .range-apply,
      .surprise-btn,
      .meanwhile-shuffle {
        min-height: 44px;
      }
    }

    @media (prefers-reduced-motion: reduce) {
      .ruler-needle,
      .era-fill {
        transition: none;
      }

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
  readonly pairingIndex = signal<number>(0);
  readonly linkCopied = signal<boolean>(false);
  readonly transitionDir = signal<'none' | 'forward' | 'backward'>('none');
  readonly eraRenderKey = signal<number>(0);

  private lastFromYear: number | null = null;
  private copyTimer: ReturnType<typeof setTimeout> | null = null;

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

  readonly canStepPrev = computed(() => this.activeEraIndex() > 0);

  readonly canStepNext = computed(() => {
    const idx = this.activeEraIndex();
    return idx >= 0 && idx < this.eras().length - 1;
  });

  readonly allPairings = computed<SimultaneityPair[]>(() => {
    const lanes = this.data()?.museums ?? [];
    if (lanes.length < 2) return [];
    const reps = lanes
      .map((l) => l.items[0])
      .filter((item): item is ObjectSummary => Boolean(item));
    const pairs: SimultaneityPair[] = [];
    for (let i = 0; i < reps.length; i++) {
      for (let j = i + 1; j < reps.length; j++) {
        const a = reps[i];
        const b = reps[j];
        const gap =
          a.year_start !== null && b.year_start !== null
            ? Math.abs(a.year_start - b.year_start)
            : null;
        pairs.push({ left: a, right: b, yearGap: gap });
      }
    }
    pairs.sort((p1, p2) => (p1.yearGap ?? 9999) - (p2.yearGap ?? 9999));
    return pairs.slice(0, 12);
  });

  readonly simultaneityPair = computed<SimultaneityPair | null>(() => {
    const list = this.allPairings();
    if (list.length === 0) return null;
    return list[this.pairingIndex() % list.length];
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
    this.router.navigate(['/timeline'], { queryParams: { era: era.slug } });
  }

  stepEra(delta: -1 | 1): void {
    const list = this.eras();
    const idx = this.activeEraIndex();
    const next = list[idx + delta];
    if (next) this.selectEra(next);
  }

  jumpToRandomEra(): void {
    const list = this.eras().filter((e) => e.count > 0);
    if (list.length <= 1) return;
    const currentSlug = this.data()?.active_era;
    const candidates = list.filter((e) => e.slug !== currentSlug);
    const pick = candidates[Math.floor(Math.random() * candidates.length)];
    if (pick) this.selectEra(pick);
  }

  nextPairing(): void {
    this.pairingIndex.update((n) => n + 1);
  }

  copyShareLink(): void {
    if (typeof window === 'undefined' || !navigator.clipboard) return;
    navigator.clipboard.writeText(window.location.href).then(() => {
      this.linkCopied.set(true);
      if (this.copyTimer) clearTimeout(this.copyTimer);
      this.copyTimer = setTimeout(() => this.linkCopied.set(false), 2200);
    });
  }

  applyCustomRange(): void {
    if (this.customFrom === null || this.customTo === null) return;
    const lo = Math.min(this.customFrom, this.customTo);
    const hi = Math.max(this.customFrom, this.customTo);
    this.router.navigate(['/timeline'], { queryParams: { from: lo, to: hi } });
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

  shortMuseum(sourceId: string): string {
    switch (sourceId) {
      case 'nasm': return 'Air & Space';
      case 'nmah': return 'American History';
      case 'chndm': return 'Cooper Hewitt';
      case 'nmnh': return 'Natural History';
      case 'met': return 'The Met';
      case 'mia': return 'Mia';
      case 'aic': return 'Art Institute';
      case 'cma': return 'Cleveland';
      case 'va': return 'V&A';
      case 'smg': return 'Science Museum';
      default: return sourceId.toUpperCase();
    }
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
          if (this.lastFromYear !== null && res.from !== this.lastFromYear) {
            this.transitionDir.set(res.from > this.lastFromYear ? 'forward' : 'backward');
          } else {
            this.transitionDir.set('none');
          }
          this.lastFromYear = res.from;
          this.data.set(res);
          this.customFrom = res.from;
          this.customTo = res.to;
          this.pairingIndex.set(0);
          this.eraRenderKey.update((k) => k + 1);
          this.loading.set(false);
        },
        error: () => {
          this.error.set('Could not load the timeline right now.');
          this.loading.set(false);
        },
      });
  }
}
