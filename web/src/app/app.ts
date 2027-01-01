import { Component, DestroyRef, ElementRef, HostListener, ViewChild, computed, inject, signal } from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { NavigationEnd, Router, RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';
import { filter } from 'rxjs';
import { AuthService } from './services/auth.service';

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [RouterOutlet, RouterLink, RouterLinkActive],
  templateUrl: './app.html',
  styleUrl: './app.scss',
})
export class App {
  readonly auth = inject(AuthService);
  private readonly router = inject(Router);
  private readonly destroyRef = inject(DestroyRef);

  @ViewChild('menuBtn') menuBtn?: ElementRef<HTMLButtonElement>;

  readonly menuOpen = signal(false);
  readonly avatarFailed = signal(false);

  readonly userFirstName = computed(() => {
    const name = this.auth.user()?.display_name?.trim() || '';
    return name.split(/\s+/)[0] || 'Archive';
  });

  readonly userInitials = computed(() => {
    const name = this.auth.user()?.display_name?.trim() || '';
    const parts = name.split(/\s+/).filter(Boolean);
    if (parts.length === 0) return 'C';
    if (parts.length === 1) return parts[0].slice(0, 1).toUpperCase();
    return (parts[0][0] + parts[parts.length - 1][0]).toUpperCase();
  });

  readonly savedTotal = computed(() =>
    this.auth.collections().reduce((sum, c) => sum + (c.item_count || 0), 0)
  );

  constructor() {
    this.router.events
      .pipe(
        filter((e): e is NavigationEnd => e instanceof NavigationEnd),
        takeUntilDestroyed(this.destroyRef)
      )
      .subscribe(() => this.menuOpen.set(false));
  }

  toggleMenu(): void {
    this.menuOpen.update((v) => !v);
  }

  closeMenu(restoreFocus = false): void {
    if (!this.menuOpen()) return;
    this.menuOpen.set(false);
    if (restoreFocus) {
      setTimeout(() => this.menuBtn?.nativeElement.focus(), 0);
    }
  }

  @HostListener('window:keydown.escape')
  onEscape(): void {
    this.closeMenu(true);
  }
}
