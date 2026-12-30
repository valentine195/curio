import { Component, OnInit, inject, signal } from '@angular/core';
import { Title } from '@angular/platform-browser';
import { ActivatedRoute, RouterLink } from '@angular/router';
import { ObjectCardComponent } from '../../components/object-card.component';
import { PublicCollection } from '../../models/curio.models';
import { AuthService } from '../../services/auth.service';

@Component({
  selector: 'app-shared-collection',
  standalone: true,
  imports: [RouterLink, ObjectCardComponent],
  template: `
    <div class="container shared-page">
      @if (loading()) {
        <p class="muted">Loading collection...</p>
      } @else if (!collection()) {
        <div class="not-found">
          <h1>Collection not found</h1>
          <p>This collection may be private or removed.</p>
          <a class="btn" routerLink="/collections">Browse collections</a>
        </div>
      } @else if (collection(); as col) {
        <header class="shared-header">
          <p class="eyebrow">Curated by {{ col.owner_name }}</p>
          <h1>{{ col.name }}</h1>
          <p class="muted tabular">{{ col.item_count }} works</p>
        </header>

        <div class="gallery-grid">
          @for (item of col.items; track item.id) {
            <app-object-card [item]="item" />
          }
        </div>
      }
    </div>
  `,
  styles: `
    .shared-page {
      padding-top: 32px;
      padding-bottom: 80px;
    }

    .shared-header {
      padding-bottom: 20px;
      margin-bottom: 28px;
      border-bottom: 1px solid var(--border);

      .eyebrow {
        margin: 0 0 6px;
        font-size: var(--text-label);
        text-transform: uppercase;
        letter-spacing: 0.06em;
        color: var(--ink-faint);
      }

      h1 {
        font-family: var(--font-serif);
        font-size: var(--text-headline);
        font-weight: 400;
        margin: 0 0 6px;
      }
    }

    .muted {
      color: var(--ink-muted);
      margin: 0;
    }

    .not-found {
      text-align: center;
      padding: 64px 20px;
    }
  `,
})
export class SharedCollectionComponent implements OnInit {
  private readonly auth = inject(AuthService);
  private readonly route = inject(ActivatedRoute);
  private readonly title = inject(Title);

  readonly loading = signal(true);
  readonly collection = signal<PublicCollection | null>(null);

  ngOnInit(): void {
    this.route.paramMap.subscribe((p) => {
      const slug = p.get('slug');
      if (!slug) return;
      this.loading.set(true);
      this.auth.getSharedCollection(slug).subscribe({
        next: (col) => {
          this.collection.set(col);
          this.title.setTitle(`${col.name} — Curio`);
          this.loading.set(false);
        },
        error: () => {
          this.collection.set(null);
          this.loading.set(false);
        },
      });
    });
  }
}
