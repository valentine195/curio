import { Component, DestroyRef, OnInit, computed, inject, signal } from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { Title } from '@angular/platform-browser';
import { ActivatedRoute, RouterLink } from '@angular/router';
import { ObjectCardComponent } from '../../components/object-card.component';
import { ExhibitionDetail, ObjectSummary, museumName } from '../../models/curio.models';
import { CurioApiService } from '../../services/curio-api.service';

@Component({
  selector: 'app-exhibition-detail',
  standalone: true,
  imports: [RouterLink, ObjectCardComponent],
  template: `
    <div class="container exd-page">
      <nav class="breadcrumb">
        <a routerLink="/exhibitions">
          <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
            <path d="M10 3.5L5.5 8L10 12.5" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
          Exhibitions
        </a>
      </nav>

      @if (loading()) {
        <div class="exd-grid" aria-busy="true" aria-label="Loading exhibition">
          @for (n of [1, 2, 3, 4, 5, 6]; track n) {
            <div class="skel-card"></div>
          }
        </div>
      } @else if (error() || !exhibition()) {
        <div class="exd-state">
          <h1>Exhibition not found</h1>
          <p>{{ error() || 'This exhibition is unavailable.' }}</p>
          <a class="btn-outline" routerLink="/exhibitions">All exhibitions</a>
        </div>
      } @else if (exhibition(); as ex) {
        <header class="exd-head">
          <h1>{{ ex.title }}</h1>
          <p class="exd-note">{{ ex.curatorial_note }}</p>

          @if (ex.museums.length > 1) {
            <div class="museum-bar" role="tablist" aria-label="Filter exhibition by museum">
              <button
                type="button"
                role="tab"
                class="m-tab"
                [class.active]="selectedSource() === null"
                [attr.aria-selected]="selectedSource() === null"
                (click)="selectedSource.set(null)"
              >
                All museums
                <span class="m-count tabular">{{ ex.items.length }}</span>
              </button>
              @for (m of ex.museums; track m.source_id) {
                <button
                  type="button"
                  role="tab"
                  class="m-tab"
                  [class.active]="selectedSource() === m.source_id"
                  [attr.aria-selected]="selectedSource() === m.source_id"
                  (click)="selectedSource.set(m.source_id)"
                >
                  <span class="museum-dot" [class]="m.source_id" aria-hidden="true"></span>
                  {{ shortMuseum(m.source_id, m.source_name) }}
                  <span class="m-count tabular">{{ m.count }}</span>
                </button>
              }
            </div>
          }
        </header>

        <section class="exd-grid" [attr.aria-label]="ex.title + ' works'">
          @for (item of visibleItems(); track item.id; let i = $index) {
            <app-object-card
              [item]="item"
              [eager]="i < 3"
              [returnTo]="'/exhibitions/' + ex.slug"
              [returnLabel]="'Exhibition · ' + ex.title"
            />
          }
        </section>
      }
    </div>
  `,
  styles: `
    .exd-page { padding: 1.5rem 0 4.5rem; }

    .breadcrumb {
      margin-bottom: 1.25rem;
      a {
        display: inline-flex;
        align-items: center;
        gap: 0.35rem;
        font-size: var(--text-meta);
        color: var(--ink-muted);
        text-decoration: none;
        &:hover { color: var(--ink); }
      }
    }

    .exd-head {
      margin-bottom: 2rem;

      h1 {
        font-family: var(--font-serif);
        font-size: var(--text-headline);
        font-weight: 400;
        line-height: 1.1;
        letter-spacing: -0.015em;
        margin: 0 0 0.65rem;
      }
    }

    .exd-note {
      margin: 0 0 1.5rem;
      font-size: var(--text-body);
      color: var(--ink-muted);
      line-height: 1.6;
      max-width: 66ch;
    }

    .museum-bar {
      display: flex;
      align-items: center;
      gap: 1.1rem;
      overflow-x: auto;
      border-bottom: 1px solid var(--border);
      padding-bottom: 0.1rem;
      scrollbar-width: thin;
    }

    .m-tab {
      appearance: none;
      background: transparent;
      border: 0;
      border-bottom: 2px solid transparent;
      padding: 0.5rem 0.1rem;
      display: inline-flex;
      align-items: center;
      gap: 0.4rem;
      font-size: var(--text-meta);
      color: var(--ink-muted);
      white-space: nowrap;
      cursor: pointer;

      &:hover { color: var(--ink); }
      &.active { color: var(--ink); border-bottom-color: var(--accent); }
    }

    .m-count { font-size: var(--text-label); color: var(--ink-faint); }

    .exd-grid {
      display: grid;
      grid-template-columns: repeat(3, minmax(0, 1fr));
      gap: 2rem 1.5rem;
    }

    .exd-state {
      padding: 3.5rem 1rem;
      text-align: center;
      color: var(--ink-muted);
      h1 { font-family: var(--font-serif); font-size: 1.8rem; font-weight: 400; color: var(--ink); margin: 0 0 0.5rem; }
      p { margin: 0 auto 1.25rem; }
    }

    .btn-outline {
      display: inline-flex;
      padding: 0.48rem 0.9rem;
      font-size: var(--text-meta);
      color: var(--ink);
      border: 1px solid var(--border-strong);
      border-radius: var(--radius-sm);
      text-decoration: none;
      &:hover { background: var(--surface-subtle); border-color: var(--ink); }
    }

    .skel-card { aspect-ratio: 4 / 3; background: var(--surface-subtle); border-radius: var(--radius-sm); }

    @media (max-width: 900px) {
      .exd-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 1.5rem 1.1rem; }
    }

    @media (max-width: 640px) {
      .exd-grid { grid-template-columns: 1fr; }
      .m-tab { min-height: 44px; }
    }
  `,
})
export class ExhibitionDetailComponent implements OnInit {
  private readonly api = inject(CurioApiService);
  private readonly route = inject(ActivatedRoute);
  private readonly title = inject(Title);
  private readonly destroyRef = inject(DestroyRef);

  readonly exhibition = signal<ExhibitionDetail | null>(null);
  readonly loading = signal<boolean>(true);
  readonly error = signal<string | null>(null);
  readonly selectedSource = signal<string | null>(null);

  readonly visibleItems = computed<ObjectSummary[]>(() => {
    const ex = this.exhibition();
    if (!ex) return [];
    const src = this.selectedSource();
    return src ? ex.items.filter((i) => i.source_id === src) : ex.items;
  });

  ngOnInit(): void {
    this.route.paramMap
      .pipe(takeUntilDestroyed(this.destroyRef))
      .subscribe((params) => {
        const slug = params.get('slug');
        if (!slug) return;
        this.selectedSource.set(null);
        this.loading.set(true);
        this.error.set(null);
        this.api
          .getExhibition(slug)
          .pipe(takeUntilDestroyed(this.destroyRef))
          .subscribe({
            next: (res) => {
              this.exhibition.set(res);
              this.title.setTitle(`${res.title} · Curio`);
              this.loading.set(false);
            },
            error: () => {
              this.error.set('Could not load this exhibition.');
              this.loading.set(false);
            },
          });
      });
  }

  shortMuseum(id: string, fallback: string): string {
    switch (id) {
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
      default: return museumName(id) || fallback;
    }
  }
}
