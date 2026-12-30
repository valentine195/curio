import { DatePipe } from '@angular/common';
import { Component, OnInit, inject, signal } from '@angular/core';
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
        <p class="muted">Loading your archive...</p>
      } @else if (!auth.user()) {
        <div class="empty-box">
          <h1>Sign in to view your collections</h1>
          <p>Save objects across all seven museums, keep a viewing history, and get tailored recommendations.</p>
          <a class="btn btn-primary" routerLink="/signin" [queryParams]="{ return_to: '/saved' }">
            Sign in
          </a>
        </div>
      } @else {
        <header class="saved-header">
          <div>
            <h1 class="page-title">{{ auth.user()!.display_name }}</h1>
            @if (auth.user()!.email) {
              <p class="sub">{{ auth.user()!.email }}</p>
            }
          </div>
          <nav class="tab-bar" aria-label="Account sections">
            <button
              type="button"
              class="tab"
              [class.active]="tab() === 'collections'"
              (click)="selectTab('collections')"
            >
              Collections
            </button>
            <button
              type="button"
              class="tab"
              [class.active]="tab() === 'history'"
              (click)="selectTab('history')"
            >
              History
            </button>
            <button
              type="button"
              class="tab"
              [class.active]="tab() === 'account'"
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
                      <span class="col-name">{{ col.name }}</span>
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
                />
                <button type="submit" class="btn" [disabled]="!newCollectionName.trim()">Add</button>
              </form>
            </aside>

            <section class="col-main">
              @if (activeCollection(); as col) {
                <div class="col-header">
                  <div>
                    <h2>{{ col.name }}</h2>
                    <p class="muted tabular">{{ col.item_count }} saved works</p>
                  </div>
                  <div class="col-actions">
                    <label class="share-toggle">
                      <input
                        type="checkbox"
                        [checked]="col.is_public"
                        (change)="togglePublic(col, $any($event.target).checked)"
                      />
                      <span>Public link</span>
                    </label>
                    @if (col.is_public) {
                      <button type="button" class="btn" (click)="copyShareLink(col.slug)">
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
                    <p>No works in this collection yet.</p>
                    <a class="btn" routerLink="/collections">Browse collections</a>
                  </div>
                } @else {
                  <div class="gallery-grid">
                    @for (item of collectionItems(); track item.id) {
                      <div class="saved-card-wrap">
                        <app-object-card [item]="item" />
                        <button
                          type="button"
                          class="remove-item"
                          (click)="removeItem(col.id, item.id)"
                        >
                          Remove
                        </button>
                      </div>
                    }
                  </div>
                }
              }
            </section>
          </div>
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
                <app-object-card [item]="item" />
              }
            </div>
          }
        }

        @if (tab() === 'account') {
          <div class="account-panel">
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
              <p class="status-msg">{{ accountMsg() }}</p>
            }

            @if (passkeys().length === 0) {
              <p class="muted">No passkeys registered yet. Add one for one-tap Face ID / Touch ID sign-in.</p>
            } @else {
              <ul class="passkey-list">
                @for (pk of passkeys(); track pk.id) {
                  <li>
                    <div>
                      <strong>{{ pk.label }}</strong>
                      <span class="pk-meta">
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
      gap: 16px;
      padding-bottom: 18px;
      margin-bottom: 28px;
      border-bottom: 1px solid var(--border);
    }

    .page-title {
      font-family: var(--font-serif);
      font-size: var(--text-headline);
      font-weight: 400;
      margin: 0;
      line-height: 1.1;
    }

    .sub {
      margin: 4px 0 0;
      font-size: var(--text-meta);
      color: var(--ink-muted);
    }

    .tab-bar {
      display: flex;
      gap: 20px;
    }

    .tab {
      padding: 8px 0;
      border: none;
      border-bottom: 2px solid transparent;
      background: transparent;
      font-size: var(--text-meta);
      color: var(--ink-muted);
      cursor: pointer;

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

    .col-actions {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 10px;
    }

    .share-toggle {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      font-size: var(--text-meta);
      color: var(--ink-muted);
      cursor: pointer;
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
      text-decoration: underline;
      cursor: pointer;

      &:hover {
        color: var(--error-ink);
      }
    }

    .account-panel {
      max-width: 600px;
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

  readonly tab = signal<'collections' | 'history' | 'account'>('collections');
  readonly activeCollectionId = signal<string | null>(null);
  readonly activeCollection = signal<UserCollection | null>(null);
  readonly collectionItems = signal<ObjectSummary[]>([]);
  readonly historyItems = signal<HistoryItem[]>([]);
  readonly passkeys = signal<PasskeySummary[]>([]);
  readonly copiedSlug = signal<string | null>(null);
  readonly addingPasskey = signal(false);
  readonly accountMsg = signal<string | null>(null);

  newCollectionName = '';

  ngOnInit(): void {
    this.title.setTitle('Saved — Curio');
    this.auth.refreshMe();
    setTimeout(() => this.ensureInitialCollection(), 250);
  }

  private ensureInitialCollection(): void {
    const cols = this.auth.collections();
    if (cols.length > 0 && !this.activeCollectionId()) {
      this.openCollection(cols[0].id);
    }
  }

  selectTab(t: 'collections' | 'history' | 'account'): void {
    this.tab.set(t);
    if (t === 'collections') {
      this.ensureInitialCollection();
    } else if (t === 'history') {
      this.auth.getHistory(48).subscribe((items) => this.historyItems.set(items));
    } else if (t === 'account') {
      this.auth.listPasskeys().subscribe((list) => this.passkeys.set(list));
    }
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
        setTimeout(() => this.ensureInitialCollection(), 200);
      },
    });
  }

  removeItem(collectionId: string, objectId: string): void {
    this.auth.removeFromCollection(collectionId, objectId).subscribe({
      next: () => {
        this.collectionItems.update((list) => list.filter((i) => i.id !== objectId));
        this.activeCollection.update((c) => (c ? { ...c, item_count: Math.max(0, c.item_count - 1) } : c));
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
