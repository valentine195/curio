import { Component, OnInit, computed, inject, signal } from '@angular/core';
import { ActivatedRoute, RouterLink } from '@angular/router';
import {
  CommunityGallery,
  ExhibitionSummary,
  ExhibitionsIndexResponse,
} from '../../models/curio.models';
import { AuthService } from '../../services/auth.service';
import { CurioApiService } from '../../services/curio-api.service';

@Component({
  selector: 'app-exhibitions',
  standalone: true,
  imports: [RouterLink],
  template: `
    <div class="container ex-page">
      <header class="ex-head">
        <h1>Exhibitions</h1>
        <div class="ex-tabs" role="tablist" aria-label="Exhibitions and community galleries">
          <button
            type="button"
            role="tab"
            class="ex-tab"
            [class.active]="tab() === 'curated'"
            [attr.aria-selected]="tab() === 'curated'"
            (click)="tab.set('curated')"
          >
            Curated
          </button>
          <button
            type="button"
            role="tab"
            class="ex-tab"
            [class.active]="tab() === 'galleries'"
            [attr.aria-selected]="tab() === 'galleries'"
            (click)="tab.set('galleries')"
          >
            Community Galleries
            @if (galleries().length > 0) {
              <span class="tab-count tabular">{{ galleries().length }}</span>
            }
          </button>
        </div>
      </header>

      @if (error()) {
        <div class="ex-state" role="alert">
          <p>{{ error() }}</p>
          <button type="button" class="btn-outline" (click)="load()">Try again</button>
        </div>
      } @else if (loading()) {
        <div class="ex-skeleton" aria-busy="true" aria-label="Loading exhibitions">
          <div class="skel-hero"></div>
          <div class="ex-grid">
            <div class="skel-item"></div>
            <div class="skel-item"></div>
            <div class="skel-item"></div>
            <div class="skel-item"></div>
          </div>
        </div>
      } @else if (tab() === 'curated') {
        @if (featured(); as feat) {
          <section class="featured-ex" [attr.aria-label]="feat.title">
            <a class="triptych" [routerLink]="['/exhibitions', feat.slug]">
              @for (item of feat.cover_items; track item.id) {
                <div class="tri-frame">
                  @if (item.primary_image_url && !failedImages().has(item.id)) {
                    <img
                      [src]="item.primary_image_url"
                      [alt]="item.primary_alt_text || item.title"
                      loading="eager"
                      decoding="async"
                      (error)="onImgError(item.id)"
                    />
                  } @else {
                    <div class="frame-fallback">
                      <span class="museum-dot" [class]="item.source_id" aria-hidden="true"></span>
                      <span class="fallback-title">{{ item.title }}</span>
                    </div>
                  }
                </div>
              }
            </a>

            <div class="featured-body">
              <div class="featured-copy">
                <h2>
                  <a [routerLink]="['/exhibitions', feat.slug]">{{ feat.title }}</a>
                </h2>
                <p class="curatorial-note">{{ feat.curatorial_note }}</p>
              </div>
              <div class="featured-meta">
                <span class="meta-line tabular">
                  Today’s selection · {{ feat.museum_count }} museums
                </span>
                <a class="enter-link" [routerLink]="['/exhibitions', feat.slug]">
                  Enter exhibition
                  <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                    <path d="M3 8h10M9 4l4 4-4 4" stroke-linecap="round" stroke-linejoin="round" />
                  </svg>
                </a>
              </div>
            </div>
          </section>
        }

        <section class="ex-grid" aria-label="All curated exhibitions">
          @for (ex of otherExhibitions(); track ex.slug) {
            <article class="ex-item">
              <a class="ex-link" [routerLink]="['/exhibitions', ex.slug]">
                <div class="ex-strip">
                  @for (item of ex.cover_items; track item.id) {
                    <div class="strip-frame">
                      @if (item.primary_image_url && !failedImages().has(item.id)) {
                        <img
                          [src]="item.primary_image_url"
                          [alt]="item.primary_alt_text || item.title"
                          loading="lazy"
                          decoding="async"
                          (error)="onImgError(item.id)"
                        />
                      } @else {
                        <div class="frame-fallback">
                          <span class="museum-dot" [class]="item.source_id" aria-hidden="true"></span>
                          <span class="fallback-title">{{ item.title }}</span>
                        </div>
                      }
                    </div>
                  }
                </div>
                <div class="ex-caption">
                  <h3>{{ ex.title }}</h3>
                  <p class="ex-sub">{{ ex.subtitle }}</p>
                  <p class="ex-meta tabular">
                    @for (sid of ex.source_ids.slice(0, 6); track sid) {
                      <span class="museum-dot" [class]="sid" aria-hidden="true"></span>
                    }
                    <span>{{ ex.museum_count }} {{ ex.museum_count === 1 ? 'museum' : 'museums' }}</span>
                  </p>
                </div>
              </a>
            </article>
          }
        </section>
      } @else {
        @if (galleries().length === 0) {
          <div class="ex-state">
            <h2>No public community galleries yet</h2>
            <p>
              Curate a collection of museum works and toggle it to Public to share it here.
            </p>
            @if (auth.user()) {
              <a class="btn-outline" routerLink="/saved">Manage your collections</a>
            } @else {
              <a class="btn-outline" routerLink="/signin">Sign in to curate a gallery</a>
            }
          </div>
        } @else {
          <div class="gal-intro">
            <p>Public collections curated by Curio visitors.</p>
            <a class="enter-link" [routerLink]="auth.user() ? '/saved' : '/signin'">
              {{ auth.user() ? 'Publish a collection' : 'Sign in to curate' }}
              <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                <path d="M3 8h10M9 4l4 4-4 4" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
            </a>
          </div>

          <section class="ex-grid" aria-label="Community galleries">
            @for (gal of galleries(); track gal.id) {
              <article class="ex-item">
                <a class="ex-link" [routerLink]="['/c', gal.slug]">
                  <div class="ex-strip">
                    @for (item of gal.preview_items; track item.id) {
                      <div class="strip-frame">
                        @if (item.primary_image_url) {
                          <img
                            [src]="item.primary_image_url"
                            [alt]="item.primary_alt_text || item.title"
                            loading="lazy"
                            decoding="async"
                          />
                        }
                      </div>
                    }
                  </div>
                  <div class="ex-caption">
                    <h3>{{ gal.name }}</h3>
                    <p class="ex-meta tabular">
                      Curated by {{ gal.owner_name }} · {{ gal.item_count }}
                      {{ gal.item_count === 1 ? 'work' : 'works' }}
                    </p>
                  </div>
                </a>
              </article>
            }
          </section>
        }
      }
    </div>
  `,
  styles: `
    .ex-page { padding: 1.75rem 0 4.5rem; }

    .ex-head {
      display: flex;
      align-items: baseline;
      justify-content: space-between;
      gap: 1.25rem;
      padding-bottom: 0.9rem;
      border-bottom: 1px solid var(--border);
      margin-bottom: 2rem;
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

    .ex-tabs { display: flex; gap: 1.5rem; }

    .ex-tab {
      appearance: none;
      background: transparent;
      border: 0;
      border-bottom: 2px solid transparent;
      padding: 0.4rem 0.1rem;
      font-size: var(--text-meta);
      font-weight: 500;
      color: var(--ink-muted);
      cursor: pointer;
      display: inline-flex;
      align-items: center;
      gap: 0.4rem;
      &:hover { color: var(--ink); }
      &.active { color: var(--ink); border-bottom-color: var(--accent); }
    }

    .tab-count { font-size: var(--text-label); color: var(--ink-faint); }

    /* Featured daily exhibition */
    .featured-ex {
      padding-bottom: 2.5rem;
      margin-bottom: 2.5rem;
      border-bottom: 1px solid var(--border);
    }

    .triptych {
      display: grid;
      grid-template-columns: repeat(3, minmax(0, 1fr));
      gap: 1rem;
      margin-bottom: 1.25rem;
      text-decoration: none;
    }

    .tri-frame, .strip-frame {
      aspect-ratio: 4 / 3;
      background: var(--surface-subtle);
      border-radius: var(--radius-sm);
      overflow: hidden;

      img {
        width: 100%;
        height: 100%;
        object-fit: cover;
        display: block;
        transition: transform 280ms cubic-bezier(0.22, 1, 0.36, 1);
      }
    }

    .triptych:hover img, .ex-link:hover img { transform: scale(1.02); }

    .frame-fallback {
      width: 100%;
      height: 100%;
      padding: 0.75rem;
      display: flex;
      flex-direction: column;
      justify-content: space-between;
      border: 1px solid var(--border);
      border-radius: var(--radius-sm);
      background: var(--surface-subtle);
    }

    .fallback-title {
      font-family: var(--font-serif);
      font-size: 0.95rem;
      line-height: 1.25;
      color: var(--ink);
      display: -webkit-box;
      -webkit-line-clamp: 2;
      -webkit-box-orient: vertical;
      overflow: hidden;
    }

    .featured-body {
      display: flex;
      align-items: flex-end;
      justify-content: space-between;
      gap: 2rem;
      flex-wrap: wrap;
    }

    .featured-copy {
      max-width: 64ch;

      h2 {
        margin: 0 0 0.45rem;
        font-family: var(--font-serif);
        font-size: clamp(1.65rem, 2.8vw, 2.25rem);
        font-weight: 400;
        line-height: 1.15;

        a {
          color: var(--ink);
          text-decoration: none;
          &:hover { text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 4px; }
        }
      }
    }

    .curatorial-note {
      margin: 0;
      font-size: var(--text-body);
      color: var(--ink-muted);
      line-height: 1.55;
    }

    .featured-meta {
      display: flex;
      flex-direction: column;
      align-items: flex-end;
      gap: 0.45rem;
    }

    .meta-line { font-size: var(--text-label); color: var(--ink-faint); }

    .enter-link {
      display: inline-flex;
      align-items: center;
      gap: 0.35rem;
      font-size: var(--text-meta);
      font-weight: 500;
      color: var(--accent);
      text-decoration: none;
      white-space: nowrap;
      &:hover { color: var(--accent-hover); }
    }

    /* Exhibition & gallery grid */
    .ex-grid {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 2.5rem 2rem;
    }

    .ex-link {
      display: block;
      text-decoration: none;
      color: inherit;
    }

    .ex-strip {
      display: grid;
      grid-template-columns: repeat(3, minmax(0, 1fr));
      gap: 0.45rem;
      margin-bottom: 0.75rem;
    }

    .ex-caption {
      h3 {
        margin: 0 0 0.2rem;
        font-family: var(--font-serif);
        font-size: 1.45rem;
        font-weight: 400;
        line-height: 1.2;
        color: var(--ink);
      }
    }

    .ex-link:hover h3 {
      text-decoration: underline;
      text-decoration-color: var(--border-strong);
      text-underline-offset: 3px;
    }

    .ex-sub {
      margin: 0 0 0.35rem;
      font-size: var(--text-meta);
      color: var(--ink-muted);
    }

    .ex-meta {
      margin: 0;
      display: flex;
      align-items: center;
      gap: 0.35rem;
      font-size: var(--text-label);
      color: var(--ink-faint);
    }

    .gal-intro {
      display: flex;
      align-items: baseline;
      justify-content: space-between;
      gap: 1rem;
      margin-bottom: 1.5rem;
      flex-wrap: wrap;
      p { margin: 0; font-size: var(--text-meta); color: var(--ink-muted); }
    }

    .ex-state {
      padding: 3.5rem 1rem;
      text-align: center;
      color: var(--ink-muted);
      h2 { font-family: var(--font-serif); font-size: 1.65rem; font-weight: 400; color: var(--ink); margin: 0 0 0.5rem; }
      p { margin: 0 auto 1.25rem; }
    }

    .btn-outline {
      display: inline-flex;
      align-items: center;
      padding: 0.48rem 0.9rem;
      font-size: var(--text-meta);
      color: var(--ink);
      background: transparent;
      border: 1px solid var(--border-strong);
      border-radius: var(--radius-sm);
      text-decoration: none;
      cursor: pointer;
      &:hover { background: var(--surface-subtle); border-color: var(--ink); }
    }

    .skel-hero { height: 220px; background: var(--surface-subtle); border-radius: var(--radius-sm); margin-bottom: 2rem; }
    .skel-item { height: 180px; background: var(--surface-subtle); border-radius: var(--radius-sm); }

    @media (max-width: 820px) {
      .ex-grid { grid-template-columns: 1fr; gap: 2rem; }
      .triptych { gap: 0.45rem; }
      .featured-meta { align-items: flex-start; }
    }
  `,
})
export class ExhibitionsComponent implements OnInit {
  private readonly api = inject(CurioApiService);
  private readonly route = inject(ActivatedRoute);
  readonly auth = inject(AuthService);

  readonly data = signal<ExhibitionsIndexResponse | null>(null);
  readonly loading = signal<boolean>(true);
  readonly error = signal<string | null>(null);
  readonly tab = signal<'curated' | 'galleries'>('curated');
  readonly failedImages = signal<Set<string>>(new Set());

  onImgError(id: string): void {
    this.failedImages.update((prev) => {
      const next = new Set(prev);
      next.add(id);
      return next;
    });
  }

  readonly featured = computed<ExhibitionSummary | null>(() => {
    const d = this.data();
    if (!d || d.exhibitions.length === 0) return null;
    return d.exhibitions.find((e) => e.is_featured) ?? d.exhibitions[0];
  });

  readonly otherExhibitions = computed<ExhibitionSummary[]>(() => {
    const d = this.data();
    const feat = this.featured();
    if (!d) return [];
    return d.exhibitions.filter((e) => e.slug !== feat?.slug);
  });

  readonly galleries = computed<CommunityGallery[]>(() => this.data()?.galleries ?? []);

  ngOnInit(): void {
    if (this.route.snapshot.data['initialTab'] === 'galleries') {
      this.tab.set('galleries');
    }
    this.load();
  }

  load(): void {
    this.loading.set(true);
    this.error.set(null);
    this.api.getExhibitions().subscribe({
      next: (res) => {
        this.data.set(res);
        this.loading.set(false);
      },
      error: () => {
        this.error.set('Could not load exhibitions right now.');
        this.loading.set(false);
      },
    });
  }
}
