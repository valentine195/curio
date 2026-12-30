import { Component, OnInit, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Title } from '@angular/platform-browser';
import { Router, RouterLink } from '@angular/router';
import { ObjectCardComponent } from '../../components/object-card.component';
import { ObjectSummary, SuggestItem } from '../../models/curio.models';
import { CurioApiService } from '../../services/curio-api.service';

@Component({
  selector: 'app-home',
  standalone: true,
  imports: [FormsModule, RouterLink, ObjectCardComponent],
  template: `
    <section class="container hero">
      <h1 class="hero-title">Seven museum collections, one quiet search.</h1>

      <form class="search-box" (ngSubmit)="submitSearch()" role="search">
        <input
          type="search"
          name="q"
          aria-label="Search museum collections"
          [(ngModel)]="query"
          (input)="onQueryInput()"
          (blur)="hideSuggestionsLater()"
          placeholder="Search spacecraft, ceramics, locomotives, makers..."
          autocomplete="off"
        />
        <button type="submit" class="btn btn-primary">Search</button>

        @if (suggestions().length > 0) {
          <ul class="suggest-list" role="listbox">
            @for (s of suggestions(); track s.kind + ':' + s.text) {
              <li>
                <button type="button" (mousedown)="pickSuggestion(s)">
                  <span class="suggest-kind">{{ s.kind }}</span>
                  <span class="suggest-text">{{ s.text }}</span>
                </button>
              </li>
            }
          </ul>
        }
      </form>

      <div class="quick-links" aria-label="Quick filters">
        <a [routerLink]="['/collections']" [queryParams]="{ public_domain: 'true' }">Public Domain</a>
        <a [routerLink]="['/collections']" [queryParams]="{ has_3d: 'true' }">3D Models</a>
        <a [routerLink]="['/collections']" [queryParams]="{ year_max: 0 }">Ancient (BCE)</a>
        <a [routerLink]="['/collections']" [queryParams]="{ source: 'nasm' }">Air &amp; Space</a>
        <button
          type="button"
          class="wander-link"
          [disabled]="wandering()"
          (click)="wanderRandom()"
        >
          {{ wandering() ? 'Opening a gallery...' : 'Surprise me' }}
        </button>
      </div>
    </section>

    <section class="container featured">
      <div class="section-header">
        <h2>Selected Works</h2>
        <a class="view-all" routerLink="/collections">
          Browse all
          <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <path d="M6 3.5L10.5 8L6 12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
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
      } @else {
        <div class="gallery-grid">
          @for (item of items(); track item.id; let idx = $index) {
            <app-object-card [item]="item" [eager]="idx < 4" />
          }
        </div>
      }
    </section>
  `,
  styles: `
    .hero {
      padding: 68px 28px 48px;
      max-width: 760px;
      text-align: center;
    }

    .hero-title {
      font-family: var(--font-serif);
      font-size: var(--text-display);
      font-weight: 400;
      line-height: 1.06;
      letter-spacing: -0.02em;
      margin: 0 0 28px;
    }

    .search-box {
      position: relative;
      display: flex;
      gap: 8px;
      max-width: 580px;
      margin: 0 auto 18px;

      input {
        flex: 1;
        padding: 11px 16px;
        font-size: var(--text-body);
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-sm);
        background: var(--surface);
        outline: none;

        &:focus {
          border-color: var(--accent);
        }
      }
    }

    .suggest-list {
      position: absolute;
      top: calc(100% + 6px);
      left: 0;
      right: 88px;
      background: var(--surface);
      border: 1px solid var(--border-strong);
      border-radius: var(--radius-md);
      list-style: none;
      margin: 0;
      padding: 6px;
      text-align: left;
      z-index: 20;

      button {
        width: 100%;
        border: none;
        background: transparent;
        padding: 8px 10px;
        border-radius: 6px;
        display: flex;
        align-items: center;
        gap: 10px;
        cursor: pointer;
        text-align: left;

        &:hover {
          background: var(--surface-subtle);
        }
      }

      .suggest-kind {
        font-size: 11px;
        text-transform: capitalize;
        color: var(--ink-faint);
        min-width: 48px;
      }

      .suggest-text {
        font-size: 14px;
      }
    }

    .quick-links {
      display: flex;
      flex-wrap: wrap;
      justify-content: center;
      gap: 6px 20px;
      font-size: 13.5px;
      color: var(--ink-muted);

      a,
      .wander-link {
        padding: 8px 2px;
        min-height: 40px;
        display: inline-flex;
        align-items: center;
        border: none;
        border-bottom: 1px solid transparent;
        background: none;
        font-size: inherit;
        color: inherit;
        cursor: pointer;
        transition: color 120ms ease, border-color 120ms ease;

        &:hover:not(:disabled) {
          color: var(--ink);
          border-bottom-color: var(--ink);
        }

        &:disabled {
          opacity: 0.5;
          cursor: wait;
        }
      }

      .wander-link {
        color: var(--accent);
        font-weight: 500;
        border-bottom-color: var(--accent-border);

        &:hover:not(:disabled) {
          color: var(--accent-hover);
          border-bottom-color: var(--accent-hover);
        }
      }
    }

    .featured {
      padding: 20px 28px 72px;
    }

    .section-header {
      display: flex;
      align-items: baseline;
      justify-content: space-between;
      margin-bottom: 24px;
      padding-bottom: 12px;
      border-bottom: 1px solid var(--border);

      h2 {
        font-family: var(--font-serif);
        font-size: 26px;
        font-weight: 400;
        margin: 0;
      }

      .view-all {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        font-size: 13.5px;
        color: var(--ink-muted);

        &:hover {
          color: var(--ink);
        }
      }
    }

    .muted {
      color: var(--ink-muted);
    }
  `,
})
export class HomeComponent implements OnInit {
  private readonly api = inject(CurioApiService);
  private readonly router = inject(Router);
  private readonly title = inject(Title);

  query = '';
  readonly skeletons = [1, 2, 3, 4, 5, 6, 7, 8];
  readonly items = signal<ObjectSummary[]>([]);
  readonly loading = signal(true);
  readonly wandering = signal(false);
  readonly suggestions = signal<SuggestItem[]>([]);
  private suggestTimer: ReturnType<typeof setTimeout> | null = null;

  ngOnInit(): void {
    this.title.setTitle('Curio — Museum Collections');
    this.api.searchObjects({ limit: 12, sort: 'discovery' }).subscribe({
      next: (res) => {
        this.items.set(res.items);
        this.loading.set(false);
      },
      error: () => this.loading.set(false),
    });
  }

  onQueryInput(): void {
    if (this.suggestTimer) clearTimeout(this.suggestTimer);
    const trimmed = this.query.trim();
    if (trimmed.length < 2) {
      this.suggestions.set([]);
      return;
    }
    this.suggestTimer = setTimeout(() => {
      this.api.suggest(trimmed, 6).subscribe({
        next: (list) => this.suggestions.set(list),
        error: () => this.suggestions.set([]),
      });
    }, 180);
  }

  pickSuggestion(s: SuggestItem): void {
    this.suggestions.set([]);
    if (s.kind === 'maker') {
      this.router.navigate(['/collections'], { queryParams: { maker: s.text } });
    } else if (s.kind === 'tag') {
      this.router.navigate(['/collections'], { queryParams: { tag: s.text } });
    } else {
      this.router.navigate(['/collections'], { queryParams: { q: s.text } });
    }
  }

  hideSuggestionsLater(): void {
    setTimeout(() => this.suggestions.set([]), 150);
  }

  submitSearch(): void {
    this.suggestions.set([]);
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
}
