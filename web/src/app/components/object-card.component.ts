import { Component, input, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { ObjectSummary, licenseLabel, museumName } from '../models/curio.models';

@Component({
  selector: 'app-object-card',
  standalone: true,
  imports: [RouterLink],
  template: `
    <a
      class="artifact"
      [class.featured]="featured()"
      [routerLink]="['/collections', item().id]"
      [state]="navState()"
    >
      <div class="frame">
        @if (item().primary_image_url && !imgError()) {
          <img
            [src]="item().primary_image_url"
            [alt]="item().primary_alt_text || item().title"
            [attr.loading]="eager() ? 'eager' : 'lazy'"
            [attr.fetchpriority]="eager() ? 'high' : null"
            decoding="async"
            [class.loaded]="imgLoaded()"
            (load)="imgLoaded.set(true)"
            (error)="imgError.set(true)"
          />
        } @else {
          <div class="typo-plate">
            <span class="plate-source">
              <span class="museum-dot" [class]="item().source_id" aria-hidden="true"></span>
              {{ sourceLabel() }}
            </span>
            <p class="plate-title">{{ item().title }}</p>
          </div>
        }
        @if (item().has_3d_model) {
          <span class="badge-3d" aria-label="Interactive 3D model available">3D</span>
        }
      </div>

      <div class="caption">
        <h3 class="title">{{ item().title }}</h3>
        <p class="meta">
          @if (item().primary_maker) {
            <span>{{ item().primary_maker }}</span>
            <span class="sep" aria-hidden="true">/</span>
          }
          @if (item().display_date) {
            <span class="tabular">{{ item().display_date }}</span>
            <span class="sep" aria-hidden="true">/</span>
          }
          <span>{{ sourceLabel() }}</span>
          @if (item().is_public_domain) {
            <span class="sep" aria-hidden="true">/</span>
            <span class="pd-mark">{{ labelForLicense(item().license) }}</span>
          }
        </p>
      </div>
    </a>
  `,
  styles: `
    .artifact {
      display: flex;
      flex-direction: column;
      gap: 10px;

      &:hover .frame img {
        transform: scale(1.02);
      }

      &:hover .title {
        text-decoration: underline;
        text-decoration-color: var(--border-strong);
      }
    }

    .frame {
      position: relative;
      aspect-ratio: 4 / 3;
      background: var(--surface-subtle);
      border-radius: var(--radius-sm);
      overflow: hidden;

      img {
        width: 100%;
        height: 100%;
        object-fit: cover;
        display: block;
        opacity: 0;
        transition: opacity 220ms ease-out, transform 280ms cubic-bezier(0.22, 1, 0.36, 1);

        &.loaded {
          opacity: 1;
        }
      }

      @media (prefers-reduced-motion: reduce) {
        img {
          opacity: 1;
          transition: none;
        }
      }
    }

    .typo-plate {
      width: 100%;
      height: 100%;
      padding: 20px;
      display: flex;
      flex-direction: column;
      justify-content: space-between;
      background: var(--surface-subtle);
      border: 1px solid var(--border);
      border-radius: var(--radius-sm);

      .plate-source {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        font-size: var(--text-label);
        color: var(--ink-muted);
      }

      .plate-title {
        font-family: var(--font-serif);
        font-size: 1.375rem;
        line-height: 1.18;
        margin: 0;
        color: var(--ink);
        display: -webkit-box;
        -webkit-line-clamp: 3;
        -webkit-box-orient: vertical;
        overflow: hidden;
      }
    }

    .badge-3d {
      position: absolute;
      top: 10px;
      right: 10px;
      padding: 3px 8px;
      border-radius: 999px;
      background: var(--ink);
      color: var(--bg);
      font-size: var(--text-label);
      line-height: 1.2;
      font-weight: 600;
      letter-spacing: 0.05em;
    }

    .caption {
      display: flex;
      flex-direction: column;
      gap: 3px;
    }

    .title {
      margin: 0;
      font-size: var(--text-meta);
      font-weight: 500;
      line-height: 1.38;
      color: var(--ink);
      display: -webkit-box;
      -webkit-line-clamp: 2;
      -webkit-box-orient: vertical;
      overflow: hidden;
    }

    .artifact.featured .title {
      font-family: var(--font-serif);
      font-size: 1.375rem;
      font-weight: 400;
      line-height: 1.2;
    }

    .meta {
      margin: 0;
      font-size: var(--text-label);
      line-height: 1.45;
      color: var(--ink-muted);
      display: flex;
      flex-wrap: wrap;
      gap: 0 6px;
    }

    .sep {
      color: var(--border-strong);
    }

    .pd-mark {
      color: var(--pd-ink);
      font-weight: 500;
    }
  `,
})
export class ObjectCardComponent {
  readonly item = input.required<ObjectSummary>();
  readonly eager = input(false);
  readonly featured = input(false);
  readonly returnTo = input<string | null>(null);
  readonly returnLabel = input<string | null>(null);
  readonly imgError = signal(false);
  readonly imgLoaded = signal(false);

  navState(): Record<string, string> | undefined {
    const to = this.returnTo();
    if (!to) return undefined;
    return {
      returnTo: to,
      returnLabel: this.returnLabel() || 'Back',
    };
  }

  labelForLicense(lic: string): string {
    return licenseLabel(lic);
  }

  sourceLabel(): string {
    return this.item().source_name || museumName(this.item().source_id);
  }
}
