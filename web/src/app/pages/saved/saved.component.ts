import { DatePipe } from '@angular/common';
import { Component, OnInit, computed, effect, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Title } from '@angular/platform-browser';
import { Router, RouterLink } from '@angular/router';
import { ObjectCardComponent } from '../../components/object-card.component';
import {
  HistoryItem,
  ObjectSummary,
  PasskeySummary,
  UserCollection,
} from '../../models/curio.models';
import { AuthService } from '../../services/auth.service';

@Component({
  selector: 'app-saved',
  standalone: true,
  imports: [FormsModule, RouterLink, DatePipe, ObjectCardComponent],
  template: `
    <div class="container saved-page">
      @if (!auth.ready()) {
        <div class="saved-skeleton" aria-busy="true" aria-label="Loading your archive">
          <div class="skel-head"></div>
          <div class="gallery-grid">
            <div class="skel-card"></div>
            <div class="skel-card"></div>
            <div class="skel-card"></div>
          </div>
        </div>
      } @else if (!auth.user()) {
        <div class="empty-box">
          <h1>Your Personal Archive</h1>
          <p>
            Curate cross-museum collections, revisit objects you’ve inspected, and uncover
            semantically related works across all ten institutions.
          </p>
          <a class="btn btn-primary" routerLink="/signin" [queryParams]="{ return_to: '/saved' }">
            Sign in
          </a>
        </div>
      } @else {
        <!-- Archival Reader's Card Header -->
        <header class="saved-header">
          <div class="reader-identity">
            <div class="reader-seal" aria-hidden="true">
              @if (auth.user()!.avatar_url && !avatarFailed()) {
                <img
                  [src]="auth.user()!.avatar_url"
                  alt=""
                  (error)="avatarFailed.set(true)"
                />
              } @else {
                <span>{{ initials() }}</span>
              }
            </div>
            <div class="reader-meta">
              <h1 class="page-title">{{ auth.user()!.display_name }}</h1>
              <p class="sub tabular">
                Member since {{ auth.user()!.created_at | date: 'MMM y' }}
                <span class="sep" aria-hidden="true">·</span>
                {{ totalSaved() }} saved {{ totalSaved() === 1 ? 'work' : 'works' }}
                <span class="sep" aria-hidden="true">·</span>
                {{ auth.collections().length }}
                {{ auth.collections().length === 1 ? 'collection' : 'collections' }}
              </p>
            </div>
          </div>

          <nav class="tab-bar" role="tablist" aria-label="Personal archive sections">
            <button
              type="button"
              role="tab"
              class="tab"
              [class.active]="tab() === 'collections'"
              [attr.aria-selected]="tab() === 'collections'"
              (click)="selectTab('collections')"
            >
              Collections
            </button>
            <button
              type="button"
              role="tab"
              class="tab"
              [class.active]="tab() === 'recommended'"
              [attr.aria-selected]="tab() === 'recommended'"
              (click)="selectTab('recommended')"
            >
              For You
            </button>
            <button
              type="button"
              role="tab"
              class="tab"
              [class.active]="tab() === 'history'"
              [attr.aria-selected]="tab() === 'history'"
              (click)="selectTab('history')"
            >
              History
            </button>
            <button
              type="button"
              role="tab"
              class="tab"
              [class.active]="tab() === 'account'"
              [attr.aria-selected]="tab() === 'account'"
              (click)="selectTab('account')"
            >
              Account &amp; Passkeys
            </button>
          </nav>
        </header>

        @if (tab() === 'collections') {
          <div class="collections-layout">
            <aside class="col-sidebar">
              <ul class="col-list">
                @for (col of auth.collections(); track col.id) {
                  <li>
                    <button
                      type="button"
                      class="col-btn"
                      [class.active]="activeCollectionId() === col.id"
                      (click)="openCollection(col.id)"
                    >
                      <span class="col-name-wrap">
                        <span class="col-name">{{ col.name }}</span>
                        @if (col.is_public) {
                          <span class="public-dot" title="Public gallery" aria-label="Public gallery"></span>
                        }
                      </span>
                      <span class="col-count tabular">{{ col.item_count }}</span>
                    </button>
                  </li>
                }
              </ul>

              <form class="new-col-form" (ngSubmit)="createNewCollection()">
                <input
                  type="text"
                  name="newColName"
                  [(ngModel)]="newCollectionName"
                  placeholder="New collection..."
                  maxlength="80"
                  aria-label="New collection name"
                />
                <button type="submit" class="btn" [disabled]="!newCollectionName.trim()">Add</button>
              </form>
            </aside>

            <section class="col-main">
              @if (activeCollection(); as col) {
                <div class="col-header">
                  <div>
                    <h2>{{ col.name }}</h2>
                    <div class="col-subline tabular">
                      <span>{{ col.item_count }} {{ col.item_count === 1 ? 'work' : 'works' }}</span>
                      @if (collectionMuseums().length > 0) {
                        <span class="sep" aria-hidden="true">·</span>
                        <span class="col-museums">
                          @for (sid of collectionMuseums(); track sid) {
                            <span class="museum-dot" [class]="sid" aria-hidden="true"></span>
                          }
                          {{ collectionMuseums().length }}
                          {{ collectionMuseums().length === 1 ? 'museum' : 'museums' }}
                        </span>
                      }
                    </div>
                  </div>
                  <div class="col-actions">
                    <button
                      type="button"
                      class="visibility-btn"
                      [class.is-public]="col.is_public"
                      [attr.aria-pressed]="col.is_public"
                      (click)="togglePublic(col, !col.is_public)"
                    >
                      @if (col.is_public) {
                        <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                          <circle cx="8" cy="8" r="6" />
                          <path d="M2.5 8h11M8 2a9 9 0 0 1 0 12M8 2a9 9 0 0 0 0 12" />
                        </svg>
                        Public gallery
                      } @else {
                        <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                          <rect x="3.5" y="7" width="9" height="6.5" rx="1" />
                          <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />
                        </svg>
                        Private
                      }
                    </button>

                    @if (col.is_public) {
                      <a class="btn" [routerLink]="['/c', col.slug]">View gallery</a>
                      <button
                        type="button"
                        class="btn"
                        [class.btn-copied]="copiedSlug() === col.slug"
                        (click)="copyShareLink(col.slug)"
                      >
                        {{ copiedSlug() === col.slug ? 'Link copied' : 'Copy link' }}
                      </button>
                    }
                    @if (!col.is_default) {
                      <button type="button" class="btn" (click)="removeCollection(col)">
                        Delete
                      </button>
                    }
                  </div>
                </div>

                @if (collectionItems().length === 0) {
                  <div class="empty-inline">
                    <p>No works in {{ col.name }} yet.</p>
                    <a class="btn" routerLink="/collections">Browse collections</a>
                  </div>
                } @else {
                  <div class="gallery-grid">
                    @for (item of collectionItems(); track item.id) {
                      <div class="saved-card-wrap">
                        <app-object-card
                          [item]="item"
                          [returnTo]="'/saved'"
                          [returnLabel]="'Saved · ' + col.name"
                        />
                        <button
                          type="button"
                          class="remove-item"
                          (click)="removeItem(col.id, item.id)"
                        >
                          Remove from {{ col.name }}
                        </button>
                      </div>
                    }
                  </div>
                }
              }
            </section>
          </div>
        }

        @if (tab() === 'recommended') {
          <div class="section-bar">
            <div>
              <h2>Recommended for You</h2>
              <p class="muted">
                Cross-museum works semantically close to objects you’ve saved and inspected.
              </p>
            </div>
            <button
              type="button"
              class="btn"
              [disabled]="recsLoading()"
              (click)="loadRecommendations()"
            >
              {{ recsLoading() ? 'Refreshing...' : 'Refresh' }}
            </button>
          </div>
          @if (recsLoading() && recommendations().length === 0) {
            <div class="gallery-grid" aria-busy="true">
              <div class="skel-card"></div>
              <div class="skel-card"></div>
              <div class="skel-card"></div>
            </div>
          } @else if (recommendations().length === 0) {
            <div class="empty-inline">
              <p>Save or inspect a few artifacts to seed personalized cross-museum recommendations.</p>
              <a class="btn" routerLink="/exhibitions">Explore exhibitions</a>
            </div>
          } @else {
            <div class="gallery-grid">
              @for (item of recommendations(); track item.id) {
                <app-object-card
                  [item]="item"
                  [returnTo]="'/saved'"
                  [returnLabel]="'For You'"
                />
              }
            </div>
          }
        }

        @if (tab() === 'history') {
          <div class="section-bar">
            <h2>Recently Viewed</h2>
            @if (historyItems().length > 0) {
              <button type="button" class="btn" (click)="clearHistory()">Clear history</button>
            }
          </div>
          @if (historyItems().length === 0) {
            <div class="empty-inline">
              <p>Objects you inspect while signed in will appear here.</p>
              <a class="btn" routerLink="/collections">Explore collections</a>
            </div>
          } @else {
            <div class="gallery-grid">
              @for (item of historyItems(); track item.id) {
                <app-object-card
                  [item]="item"
                  [returnTo]="'/saved'"
                  [returnLabel]="'Viewing History'"
                />
              }
            </div>
          }
        }

        @if (tab() === 'account') {
          <div class="account-panel">
            @if (auth.user()!.email) {
              <div class="account-row">
                <span class="account-label">Email</span>
                <span>{{ auth.user()!.email }}</span>
              </div>
            }

            <div class="section-bar">
              <h2>Passkeys</h2>
              @if (auth.webauthnSupported()) {
                <button
                  type="button"
                  class="btn btn-primary"
                  [disabled]="addingPasskey()"
                  (click)="addPasskey()"
                >
                  {{ addingPasskey() ? 'Waiting for device...' : 'Add Passkey' }}
                </button>
              }
            </div>

            @if (accountMsg()) {
              <p class="status-msg" role="status">{{ accountMsg() }}</p>
            }

            @if (passkeys().length === 0) {
              <p class="muted">No passkeys registered yet. Add one for one-tap Face ID / Touch ID sign-in.</p>
            } @else {
              <ul class="passkey-list">
                @for (pk of passkeys(); track pk.id) {
                  <li>
                    <div>
                      <strong>{{ pk.label }}</strong>
                      <span class="pk-meta tabular">
                        Added {{ pk.created_at | date: 'mediumDate' }}
                        @if (pk.last_used_at) {
                          · Last used {{ pk.last_used_at | date: 'mediumDate' }}
                        }
                      </span>
                    </div>
                    <button type="button" class="btn" (click)="removePasskey(pk.id)">Remove</button>
                  </li>
                }
              </ul>
            }

            <div class="signout-row">
              <button type="button" class="btn" (click)="signOut()">Sign out</button>
            </div>
          </div>
        }
      }
    </div>
  `,
  styles: `
    .saved-page {
      padding-top: 28px;
      padding-bottom: 80px;
    }

    .saved-header {
      display: flex;
      flex-wrap: wrap;
      align-items: flex-end;
      justify-content: space-between;
      gap: 20px;
      padding-bottom: 18px;
      margin-bottom: 28px;
      border-bottom: 1px solid var(--border);
    }

    .reader-identity {
      display: flex;
      align-items: center;
      gap: 16px;
    }

    .reader-seal {
      width: 54px;
      height: 54px;
      border-radius: 50%;
      background: var(--surface-subtle);
      border: 1px solid var(--border-strong);
      display: inline-flex;
      align-items: center;
      justify-content: center;
      overflow: hidden;
      flex-shrink: 0;
      font-family: var(--font-serif);
      font-size: 1.55rem;
      line-height: 1;
      color: var(--ink);

      img {
        width: 100%;
        height: 100%;
        object-fit: cover;
        display: block;
      }
    }

    .page-title {
      font-family: var(--font-serif);
      font-size: var(--text-headline);
      font-weight: 400;
      margin: 0;
      line-height: 1.08;
    }

    .sub {
      margin: 4px 0 0;
      font-size: var(--text-meta);
      color: var(--ink-muted);
    }

    .sep {
      margin: 0 5px;
      color: var(--border-strong);
    }

    .tab-bar {
      display: flex;
      gap: 20px;
      flex-wrap: wrap;
    }

    .tab {
      padding: 8px 0;
      border: none;
      border-bottom: 2px solid transparent;
      background: transparent;
      font-size: var(--text-meta);
      color: var(--ink-muted);
      cursor: pointer;

      &:hover {
        color: var(--ink);
      }

      &.active {
        color: var(--ink);
        font-weight: 500;
        border-bottom-color: var(--accent);
      }
    }

    .collections-layout {
      display: grid;
      grid-template-columns: 240px minmax(0, 1fr);
      gap: 36px;
      align-items: start;
    }

    .col-list {
      list-style: none;
      margin: 0 0 16px;
      padding: 0;
      display: flex;
      flex-direction: column;
      gap: 4px;
    }

    .col-btn {
      width: 100%;
      display: flex;
      justify-content: space-between;
      align-items: center;
      padding: 9px 12px;
      border: 1px solid transparent;
      border-radius: var(--radius-sm);
      background: transparent;
      font-size: var(--text-meta);
      cursor: pointer;
      text-align: left;

      &:hover {
        background: var(--surface-subtle);
      }

      &.active {
        background: var(--surface);
        border-color: var(--border-strong);
        font-weight: 500;
      }

      .col-count {
        font-size: var(--text-label);
        color: var(--ink-faint);
      }
    }

    .col-name-wrap {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      min-width: 0;
    }

    .public-dot {
      width: 6px;
      height: 6px;
      border-radius: 50%;
      background: var(--pd-ink);
      flex-shrink: 0;
    }

    .new-col-form {
      display: flex;
      gap: 6px;

      input {
        flex: 1;
        min-width: 0;
        padding: 8px 10px;
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-sm);
        background: var(--surface);
        font-size: var(--text-meta);
      }
    }

    .col-header,
    .section-bar {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      margin-bottom: 20px;

      h2 {
        font-family: var(--font-serif);
        font-size: var(--text-title);
        font-weight: 400;
        margin: 0;
      }
    }

    .col-subline {
      margin-top: 3px;
      font-size: var(--text-label);
      color: var(--ink-faint);
      display: flex;
      align-items: center;
      flex-wrap: wrap;
    }

    .col-museums {
      display: inline-flex;
      align-items: center;
      gap: 4px;
    }

    .col-actions {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 8px;
    }

    .visibility-btn {
      appearance: none;
      display: inline-flex;
      align-items: center;
      gap: 6px;
      padding: 6px 11px;
      font-size: var(--text-label);
      font-weight: 500;
      color: var(--ink-muted);
      background: var(--surface);
      border: 1px solid var(--border-strong);
      border-radius: var(--radius-sm);
      cursor: pointer;
      transition: border-color 140ms ease, color 140ms ease, background-color 140ms ease;

      &:hover {
        border-color: var(--ink);
        color: var(--ink);
      }

      &.is-public {
        color: var(--pd-ink);
        border-color: var(--pd-ink);
        background: var(--pd-soft);
      }
    }

    .btn-copied {
      color: var(--pd-ink);
      border-color: var(--pd-ink);
      background: var(--pd-soft);
    }

    .saved-card-wrap {
      display: flex;
      flex-direction: column;
      gap: 6px;
    }

    .remove-item {
      align-self: flex-start;
      border: none;
      background: none;
      padding: 0;
      font-size: var(--text-label);
      color: var(--ink-faint);
      cursor: pointer;

      &:hover {
        color: var(--error-ink);
        text-decoration: underline;
      }
    }

    .account-panel {
      max-width: 600px;
    }

    .account-row {
      display: flex;
      align-items: baseline;
      gap: 16px;
      padding: 12px 0 18px;
      margin-bottom: 20px;
      border-bottom: 1px solid var(--border);
      font-size: var(--text-meta);
    }

    .account-label {
      width: 90px;
      font-size: var(--text-label);
      color: var(--ink-faint);
      flex-shrink: 0;
    }

    .passkey-list {
      list-style: none;
      margin: 0 0 28px;
      padding: 0;
      border-top: 1px solid var(--border);

      li {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 16px;
        padding: 14px 0;
        border-bottom: 1px solid var(--border);

        strong {
          display: block;
          font-size: var(--text-meta);
        }

        .pk-meta {
          font-size: var(--text-label);
          color: var(--ink-faint);
        }
      }
    }

    .status-msg {
      margin: 0 0 16px;
      font-size: var(--text-meta);
      color: var(--pd-ink);
    }

    .signout-row {
      margin-top: 32px;
      padding-top: 20px;
      border-top: 1px solid var(--border);
    }

    .empty-box,
    .empty-inline {
      padding: 48px 20px;
      text-align: center;
      color: var(--ink-muted);

      h1 {
        font-family: var(--font-serif);
        font-weight: 400;
        color: var(--ink);
        margin: 0 0 10px;
      }

      p {
        margin: 0 auto 20px;
      }
    }

    .muted {
      color: var(--ink-muted);
      margin: 2px 0 0;
      font-size: var(--text-meta);
    }

    .skel-head {
      height: 54px;
      width: 280px;
      background: var(--surface-subtle);
      border-radius: var(--radius-sm);
      margin-bottom: 28px;
    }

    .skel-card {
      aspect-ratio: 4 / 3;
      background: var(--surface-subtle);
      border-radius: var(--radius-sm);
    }

    @media (max-width: 820px) {
      .collections-layout {
        grid-template-columns: 1fr;
      }
    }
  `,
})
export class SavedComponent implements OnInit {
  readonly auth = inject(AuthService);
  private readonly router = inject(Router);
  private readonly title = inject(Title);

  readonly tab = signal<'collections' | 'recommended' | 'history' | 'account'>('collections');
  readonly activeCollectionId = signal<string | null>(null);
  readonly activeCollection = signal<UserCollection | null>(null);
  readonly collectionItems = signal<ObjectSummary[]>([]);
  readonly recommendations = signal<ObjectSummary[]>([]);
  readonly recsLoading = signal(false);
  readonly historyItems = signal<HistoryItem[]>([]);
  readonly passkeys = signal<PasskeySummary[]>([]);
  readonly copiedSlug = signal<string | null>(null);
  readonly addingPasskey = signal(false);
  readonly accountMsg = signal<string | null>(null);
  readonly avatarFailed = signal(false);

  newCollectionName = '';

  readonly totalSaved = computed(() =>
    this.auth.collections().reduce((sum, c) => sum + (c.item_count || 0), 0)
  );

  readonly initials = computed(() => {
    const name = this.auth.user()?.display_name?.trim() || '';
    const parts = name.split(/\s+/).filter(Boolean);
    if (parts.length === 0) return 'C';
    if (parts.length === 1) return parts[0].slice(0, 1).toUpperCase();
    return (parts[0][0] + parts[parts.length - 1][0]).toUpperCase();
  });

  readonly collectionMuseums = computed(() => {
    const seen = new Set<string>();
    const list: string[] = [];
    for (const item of this.collectionItems()) {
      if (!seen.has(item.source_id)) {
        seen.add(item.source_id);
        list.push(item.source_id);
      }
    }
    return list;
  });

  constructor() {
    effect(() => {
      const cols = this.auth.collections();
      if (cols.length > 0 && !this.activeCollectionId()) {
        this.openCollection(cols[0].id);
      }
    });
  }

  ngOnInit(): void {
    this.title.setTitle('Personal Archive — Curio');
    this.auth.refreshMe();
  }

  selectTab(t: 'collections' | 'recommended' | 'history' | 'account'): void {
    this.tab.set(t);
    if (t === 'recommended' && this.recommendations().length === 0) {
      this.loadRecommendations();
    } else if (t === 'history') {
      this.auth.getHistory(48).subscribe((items) => this.historyItems.set(items));
    } else if (t === 'account') {
      this.auth.listPasskeys().subscribe((list) => this.passkeys.set(list));
    }
  }

  loadRecommendations(): void {
    this.recsLoading.set(true);
    this.auth.getRecommendations(12).subscribe({
      next: (items) => {
        this.recommendations.set(items);
        this.recsLoading.set(false);
      },
      error: () => this.recsLoading.set(false),
    });
  }

  openCollection(id: string): void {
    this.activeCollectionId.set(id);
    this.auth.getCollectionItems(id).subscribe({
      next: (res) => {
        this.activeCollection.set(res.collection);
        this.collectionItems.set(res.items);
      },
    });
  }

  createNewCollection(): void {
    const name = this.newCollectionName.trim();
    if (!name) return;
    this.auth.createCollection(name, false).subscribe({
      next: (col) => {
        this.newCollectionName = '';
        this.openCollection(col.id);
      },
    });
  }

  togglePublic(col: UserCollection, isPublic: boolean): void {
    this.auth.updateCollection(col.id, { is_public: isPublic }).subscribe({
      next: (updated) => this.activeCollection.set(updated),
    });
  }

  copyShareLink(slug: string): void {
    const url = `${window.location.origin}/c/${slug}`;
    navigator.clipboard?.writeText(url).then(() => {
      this.copiedSlug.set(slug);
      setTimeout(() => this.copiedSlug.set(null), 2000);
    });
  }

  removeCollection(col: UserCollection): void {
    this.auth.deleteCollection(col.id).subscribe({
      next: () => {
        this.activeCollectionId.set(null);
        this.activeCollection.set(null);
        this.collectionItems.set([]);
      },
    });
  }

  removeItem(collectionId: string, objectId: string): void {
    this.auth.removeFromCollection(collectionId, objectId).subscribe({
      next: () => {
        this.collectionItems.update((list) => list.filter((i) => i.id !== objectId));
        this.activeCollection.update((c) =>
          c ? { ...c, item_count: Math.max(0, c.item_count - 1) } : c
        );
      },
    });
  }

  clearHistory(): void {
    this.auth.clearHistory().subscribe({
      next: () => this.historyItems.set([]),
    });
  }

  async addPasskey(): Promise<void> {
    this.addingPasskey.set(true);
    this.accountMsg.set(null);
    try {
      await this.auth.registerPasskey();
      this.accountMsg.set('Passkey added to your account.');
      this.auth.listPasskeys().subscribe((list) => this.passkeys.set(list));
    } catch (e: any) {
      this.accountMsg.set(e?.error?.error || e?.message || 'Could not register passkey.');
    } finally {
      this.addingPasskey.set(false);
    }
  }

  removePasskey(id: string): void {
    this.auth.deletePasskey(id).subscribe({
      next: () => this.passkeys.update((list) => list.filter((p) => p.id !== id)),
    });
  }

  signOut(): void {
    this.auth.logout().subscribe({
      next: () => this.router.navigateByUrl('/'),
    });
  }
}
