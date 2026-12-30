import { Component, OnInit, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Title } from '@angular/platform-browser';
import { ActivatedRoute, Router } from '@angular/router';
import { AuthService } from '../../services/auth.service';

@Component({
  selector: 'app-signin',
  standalone: true,
  imports: [FormsModule],
  template: `
    <div class="container signin-page">
      <div class="signin-card">
        <p class="eyebrow">Curio Account</p>
        <h1 class="heading">Save works, build collections, and get tailored recommendations.</h1>

        @if (errorMsg()) {
          <p class="error-banner" role="alert">{{ errorMsg() }}</p>
        }

        <div class="auth-stack">
          @if (auth.webauthnSupported()) {
            <button
              type="button"
              class="btn btn-primary auth-btn"
              [disabled]="busy()"
              (click)="signInPasskey()"
            >
              {{ busy() ? 'Waiting for passkey...' : 'Sign in with a Passkey' }}
            </button>
          }

          @if (auth.providers().apple) {
            <button
              type="button"
              class="btn auth-btn apple-btn"
              [disabled]="busy()"
              (click)="auth.signInWithApple(returnTo)"
            >
              Continue with Apple
            </button>
          }

          @if (auth.providers().google) {
            <button
              type="button"
              class="btn auth-btn"
              [disabled]="busy()"
              (click)="auth.signInWithGoogle(returnTo)"
            >
              Continue with Google
            </button>
          }
        </div>

        @if (auth.webauthnSupported()) {
          <div class="divider"><span>Or create a new passkey account</span></div>

          <form class="create-form" (ngSubmit)="createWithPasskey()">
            <label class="field-label" for="display-name">Display name</label>
            <div class="create-row">
              <input
                id="display-name"
                type="text"
                name="displayName"
                [(ngModel)]="displayName"
                placeholder="e.g. Jeremy"
                maxlength="60"
                required
              />
              <button type="submit" class="btn" [disabled]="busy() || !displayName.trim()">
                Create with Passkey
              </button>
            </div>
            <p class="hint">
              Uses Face ID, Touch ID, or your device passkey — no password required.
            </p>
          </form>
        }
      </div>
    </div>
  `,
  styles: `
    .signin-page {
      padding: 64px 28px 96px;
      display: flex;
      justify-content: center;
    }

    .signin-card {
      width: 100%;
      max-width: 440px;
      padding: 36px 32px;
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: var(--radius-md);
    }

    .eyebrow {
      margin: 0 0 8px;
      font-size: var(--text-label);
      letter-spacing: 0.06em;
      text-transform: uppercase;
      color: var(--ink-faint);
    }

    .heading {
      font-family: var(--font-serif);
      font-size: 1.875rem;
      font-weight: 400;
      line-height: 1.15;
      margin: 0 0 24px;
    }

    .error-banner {
      margin: 0 0 18px;
      padding: 10px 12px;
      border-radius: var(--radius-sm);
      border: 1px solid #fecaca;
      background: #fef2f2;
      color: var(--error-ink);
      font-size: var(--text-meta);
    }

    .auth-stack {
      display: flex;
      flex-direction: column;
      gap: 10px;
    }

    .auth-btn {
      width: 100%;
      min-height: 44px;
    }

    .apple-btn {
      background: var(--ink);
      color: var(--bg);
      border-color: var(--ink);

      &:hover:not(:disabled) {
        background: #2c2a27;
        border-color: #2c2a27;
      }
    }

    .divider {
      display: flex;
      align-items: center;
      gap: 12px;
      margin: 24px 0 18px;
      font-size: var(--text-label);
      color: var(--ink-faint);

      &::before,
      &::after {
        content: '';
        flex: 1;
        height: 1px;
        background: var(--border);
      }
    }

    .create-form {
      display: flex;
      flex-direction: column;
      gap: 8px;
    }

    .field-label {
      font-size: var(--text-label);
      color: var(--ink-muted);
      font-weight: 500;
    }

    .create-row {
      display: flex;
      gap: 8px;

      input {
        flex: 1;
        min-width: 0;
        padding: 9px 12px;
        border: 1px solid var(--border-strong);
        border-radius: var(--radius-sm);
        background: var(--bg);
        font-size: var(--text-meta);
      }
    }

    .hint {
      margin: 4px 0 0;
      font-size: var(--text-label);
      color: var(--ink-faint);
    }

    @media (max-width: 640px) {
      .signin-page {
        padding: 32px 16px 64px;
      }
      .signin-card {
        padding: 24px 20px;
      }
      .create-row {
        flex-direction: column;
      }
    }
  `,
})
export class SigninComponent implements OnInit {
  readonly auth = inject(AuthService);
  private readonly route = inject(ActivatedRoute);
  private readonly router = inject(Router);
  private readonly title = inject(Title);

  displayName = '';
  returnTo = '/';
  readonly busy = signal(false);
  readonly errorMsg = signal<string | null>(null);

  ngOnInit(): void {
    this.title.setTitle('Sign in — Curio');
    const q = this.route.snapshot.queryParamMap;
    this.returnTo = q.get('return_to') || '/';
    const err = q.get('error');
    if (err) {
      this.errorMsg.set(`Sign-in could not be completed (${err.replace(/_/g, ' ')}).`);
    }
  }

  async signInPasskey(): Promise<void> {
    this.busy.set(true);
    this.errorMsg.set(null);
    try {
      await this.auth.loginWithPasskey();
      this.router.navigateByUrl(this.returnTo);
    } catch (e: any) {
      this.errorMsg.set(e?.error?.error || e?.message || 'Passkey sign-in failed.');
    } finally {
      this.busy.set(false);
    }
  }

  async createWithPasskey(): Promise<void> {
    const name = this.displayName.trim();
    if (!name) return;
    this.busy.set(true);
    this.errorMsg.set(null);
    try {
      await this.auth.registerPasskey(name);
      this.router.navigateByUrl(this.returnTo);
    } catch (e: any) {
      this.errorMsg.set(e?.error?.error || e?.message || 'Could not create passkey account.');
    } finally {
      this.busy.set(false);
    }
  }
}
