import { Component, ElementRef, HostListener, OnDestroy, OnInit, ViewChild, computed, inject, signal } from '@angular/core';
import { DomSanitizer, SafeResourceUrl, Title } from '@angular/platform-browser';
import { ActivatedRoute, Router, RouterLink } from '@angular/router';
import { ObjectCardComponent } from '../../components/object-card.component';
import { MediaDto, ObjectDetail, ObjectSummary, licenseLabel, pigmentLabel } from '../../models/curio.models';
import { AuthService } from '../../services/auth.service';
import { CurioApiService } from '../../services/curio-api.service';

@Component({
  selector: 'app-object-detail',
  standalone: true,
  imports: [RouterLink, ObjectCardComponent],
  template: `
    <div class="container page-shell">
      <nav class="breadcrumb">
        @if (returnTo(); as backUrl) {
          <a [href]="backUrl" (click)="goBack($event, backUrl)">
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path d="M10 3.5L5.5 8L10 12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
            </svg>
            {{ returnLabel() }}
          </a>
        } @else {
          <a routerLink="/collections">
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path d="M10 3.5L5.5 8L10 12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
            </svg>
            Collections
          </a>
        }
      </nav>

      @if (loading()) {
        <p class="muted">Loading object...</p>
      } @else if (notFound()) {
        <div class="state-panel">
          <h1>Object not found</h1>
          <p>This record may have been archived or removed.</p>
          <a class="btn" routerLink="/collections">Browse collections</a>
        </div>
      } @else if (object(); as obj) {
        <div class="detail-grid">
          <div class="media-column">
            @if (model3dUrl(); as safe3d) {
              <div class="viewer-toggle">
                @if (imageMedia().length > 0) {
                  <button
                    type="button"
                    class="btn"
                    [class.btn-primary]="viewMode() === 'images'"
                    (click)="viewMode.set('images')"
                  >
                    Photographs ({{ imageMedia().length }})
                  </button>
                }
                <button
                  type="button"
                  class="btn"
                  [class.btn-primary]="viewMode() === '3d'"
                  (click)="viewMode.set('3d')"
                >
                  3D Model
                </button>
              </div>

              @if (viewMode() === '3d') {
                <div class="voyager-frame">
                  <iframe
                    [src]="safe3d"
                    title="Interactive 3D model viewer"
                    allowfullscreen
                  ></iframe>
                </div>
              }
            }

            @if (viewMode() === 'images' || !model3dUrl()) {
              @if (activeImage(); as img) {
                <button
                  #stageBtn
                  type="button"
                  class="stage"
                  (click)="onStageClick()"
                  (touchstart)="onTouchStart($event)"
                  (touchend)="onTouchEnd($event)"
                  aria-label="Inspect high-resolution image"
                >
                  <img
                    [src]="img.proxy_url_800 || img.url"
                    [alt]="img.alt_text || obj.title"
                  />
                  @if (imageMedia().length > 1) {
                    <span class="stage-counter tabular" aria-hidden="true">
                      {{ selectedImageIndex() + 1 }} / {{ imageMedia().length }}
                    </span>
                  }
                </button>

                @if (imageMedia().length > 1) {
                  <div class="thumb-strip">
                    @for (m of imageMedia(); track m.id; let idx = $index) {
                      <button
                        type="button"
                        class="thumb"
                        [class.active]="idx === selectedImageIndex()"
                        (click)="selectedImageIndex.set(idx)"
                        [attr.aria-label]="'View photograph ' + (idx + 1)"
                      >
                        <img
                          [src]="m.proxy_url_400 || m.url"
                          [alt]="m.alt_text || obj.title"
                          loading="lazy"
                          decoding="async"
                        />
                      </button>
                    }
                  </div>
                }
              } @else {
                <div class="no-image-panel">
                  <span>No digitized image available.</span>
                </div>
              }
            }
          </div>

          <div class="meta-column">
            <p class="provenance">
              <span class="prov-museum">
                <span class="museum-dot" [class]="obj.source_id" aria-hidden="true"></span>
                {{ obj.source_name }}
              </span>
              <span class="sep" aria-hidden="true">/</span>
              <span [class.pd]="obj.is_public_domain">{{ labelForLicense(obj.license) }}</span>
            </p>

            <h1 class="detail-title">{{ obj.title }}</h1>

            @if (obj.summary) {
              <div class="summary" [innerHTML]="obj.summary"></div>
            }

            <div class="actions">
              <button
                type="button"
                class="btn"
                [class.btn-primary]="!auth.isSaved(obj.id)"
                [class.btn-success]="auth.isSaved(obj.id)"
                (click)="toggleSave(obj.id)"
              >
                @if (auth.isSaved(obj.id)) {
                  <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                    <path d="M3.5 8.5L6.5 11.5L12.5 4.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>
                  </svg>
                  Saved
                } @else {
                  Save
                }
              </button>

              @if (auth.isSignedIn() && auth.collections().length > 1) {
                <div class="col-picker-wrap">
                  <button
                    type="button"
                    class="btn"
                    (click)="toggleCollectionPicker(obj.id)"
                    [attr.aria-expanded]="pickerOpen()"
                  >
                    Collections
                  </button>
                  @if (pickerOpen()) {
                    <div class="col-picker-menu">
                      @for (col of auth.collections(); track col.id) {
                        <label class="col-picker-item">
                          <input
                            type="checkbox"
                            [checked]="objectCollectionIds().has(col.id)"
                            (change)="toggleInCollection(col.id, obj.id, $any($event.target).checked)"
                          />
                          <span>{{ col.name }}</span>
                        </label>
                      }
                    </div>
                  }
                </div>
              }

              <div class="col-picker-wrap">
                <button
                  type="button"
                  class="btn"
                  [class.btn-success]="copied()"
                  [attr.aria-expanded]="citeOpen()"
                  (click)="citeOpen.set(!citeOpen())"
                >
                  @if (copied()) {
                    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                      <path d="M3.5 8.5L6.5 11.5L12.5 4.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>
                    </svg>
                    {{ copiedFormat() }} copied
                  } @else {
                    Cite
                    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                      <path d="M4 6l4 4 4-4" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
                    </svg>
                  }
                </button>
                @if (citeOpen()) {
                  <div class="col-picker-menu cite-menu" role="menu" aria-label="Citation formats">
                    <button type="button" class="cite-opt" role="menuitem" (click)="copyCitation('Plain text', obj.attribution_text)">
                      <strong>Plain text</strong>
                      <span>Standard museum attribution</span>
                    </button>
                    <button type="button" class="cite-opt" role="menuitem" (click)="copyCitation('Chicago', formatChicago(obj))">
                      <strong>Chicago</strong>
                      <span>Notes &amp; Bibliography</span>
                    </button>
                    <button type="button" class="cite-opt" role="menuitem" (click)="copyCitation('MLA', formatMla(obj))">
                      <strong>MLA</strong>
                      <span>9th edition</span>
                    </button>
                    <button type="button" class="cite-opt" role="menuitem" (click)="copyCitation('BibTeX', formatBibtex(obj))">
                      <strong>BibTeX</strong>
                      <span>LaTeX / reference managers</span>
                    </button>
                  </div>
                }
              </div>
              <a class="btn" [href]="obj.source_url" target="_blank" rel="noopener noreferrer">
                View original
                <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path d="M5 11L11 5M11 5H6.5M11 5V9.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
                </svg>
              </a>
            </div>
            <span class="sr-only" aria-live="polite">{{ copied() ? 'Attribution copied to clipboard.' : '' }}</span>

            <dl class="meta-table">
              @if (obj.makers.length > 0) {
                <div class="meta-row">
                  <dt>Makers</dt>
                  <dd>
                    @for (m of obj.makers; track m.id) {
                      <div class="maker-line">
                        @if (m.qualifier) {
                          <span class="qualifier">{{ m.qualifier }}</span>
                        }
                        <a [routerLink]="['/collections']" [queryParams]="{ maker: m.name }">
                          {{ m.name }}
                        </a>
                        @if (m.role && m.role !== 'unknown') {
                          <span class="role">({{ m.role }})</span>
                        }
                      </div>
                    }
                  </dd>
                </div>
              }

              @if (obj.display_date) {
                <div class="meta-row">
                  <dt>Date</dt>
                  <dd class="tabular">{{ obj.display_date }}</dd>
                </div>
              }

              @if (obj.object_type) {
                <div class="meta-row">
                  <dt>Type</dt>
                  <dd class="cap">{{ obj.object_type }}</dd>
                </div>
              }

              @if (obj.medium) {
                <div class="meta-row">
                  <dt>Medium</dt>
                  <dd>{{ obj.medium }}</dd>
                </div>
              }

              @if (obj.dominant_hex && obj.color_family) {
                <div class="meta-row">
                  <dt>Pigment</dt>
                  <dd>
                    <a
                      class="pigment-link"
                      [routerLink]="['/collections']"
                      [queryParams]="{ color: obj.color_family }"
                    >
                      <span class="pigment-swatch" [style.background]="obj.dominant_hex" aria-hidden="true"></span>
                      <span>{{ labelForPigment(obj.color_family) }}</span>
                      <span class="pigment-hex tabular">{{ obj.dominant_hex }}</span>
                    </a>
                  </dd>
                </div>
              }

              @if (obj.dimensions_display) {
                <div class="meta-row">
                  <dt>Dimensions</dt>
                  <dd class="tabular">{{ obj.dimensions_display }}</dd>
                </div>
              }

              @for (entry of attributeEntries(); track entry.key) {
                <div class="meta-row">
                  <dt>{{ entry.label }}</dt>
                  <dd>
                    @for (v of entry.values; track v) {
                      <div>{{ v }}</div>
                    }
                  </dd>
                </div>
              }
            </dl>

            @if (obj.tags.length > 0) {
              <div class="tags-section">
                @for (t of obj.tags; track t.vocabulary + ':' + t.tag) {
                  <a
                    class="tag-link"
                    [routerLink]="['/collections']"
                    [queryParams]="{ tag: t.tag }"
                  >
                    {{ t.tag }}
                  </a>
                }
              </div>
            }
          </div>
        </div>

        @if (sameMuseumRelated().length > 0) {
          <section class="related-section" [attr.aria-label]="'More from ' + obj.source_name">
            <h2 class="related-heading">More from {{ obj.source_name }}</h2>
            <div class="gallery-grid">
              @for (item of sameMuseumRelated(); track item.id) {
                <app-object-card [item]="item" />
              }
            </div>
          </section>
        }

        @if (otherMuseumRelated().length > 0) {
          <section class="related-section" aria-label="Related across other collections">
            <h2 class="related-heading">Related Across Other Collections</h2>
            <div class="gallery-grid">
              @for (item of otherMuseumRelated(); track item.id) {
                <app-object-card [item]="item" />
              }
            </div>
          </section>
        }

        @if (zoomOpen() && activeImage(); as img) {
          <div
            #zoomModalEl
            class="zoom-modal"
            (click)="onZoomBackdropClick()"
            (touchstart)="onTouchStart($event)"
            (touchend)="onTouchEnd($event)"
            (keydown)="onModalKeydown($event)"
            role="dialog"
            aria-modal="true"
            aria-label="High resolution image"
          >
            <button #closeZoomBtn type="button" class="close-zoom" (click)="closeZoom()" aria-label="Close">
              Close (Esc)
            </button>
            @if (imageMedia().length > 1) {
              <button
                type="button"
                class="zoom-nav prev"
                (click)="$event.stopPropagation(); stepImage(-1)"
                aria-label="Previous photograph"
              >
                <svg width="18" height="18" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path d="M10 3.5L5.5 8L10 12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
                </svg>
              </button>
              <button
                type="button"
                class="zoom-nav next"
                (click)="$event.stopPropagation(); stepImage(1)"
                aria-label="Next photograph"
              >
                <svg width="18" height="18" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path d="M6 3.5L10.5 8L6 12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
                </svg>
              </button>
            }
            <img
              [src]="img.proxy_url_1600 || img.url"
              [alt]="img.alt_text || obj.title"
              (click)="$event.stopPropagation()"
            />
            <div class="zoom-caption" (click)="$event.stopPropagation()">
              <span>{{ obj.title }}</span>
              @if (obj.display_date) {
                <span class="tabular">{{ obj.display_date }}</span>
              }
              @if (imageMedia().length > 1) {
                <span class="tabular">{{ selectedImageIndex() + 1 }} / {{ imageMedia().length }}</span>
              }
            </div>
          </div>
        }
      }
    </div>
  `,
  styles: `
    .detail-grid {
      display: grid;
      grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr);
      gap: 48px;
      align-items: start;
    }

    .media-column,
    .meta-column {
      min-width: 0;
      max-width: 100%;
    }

    .viewer-toggle {
      display: flex;
      flex-wrap: wrap;
      gap: 8px;
      margin-bottom: 12px;
    }

    .voyager-frame {
      aspect-ratio: 4 / 3;
      border-radius: var(--radius-sm);
      overflow: hidden;
      background: var(--darkroom-bg);

      iframe {
        width: 100%;
        height: 100%;
        border: none;
      }
    }

    .stage {
      position: relative;
      width: 100%;
      max-width: 100%;
      padding: 0;
      border: none;
      background: var(--surface-subtle);
      border-radius: var(--radius-sm);
      overflow: hidden;
      cursor: zoom-in;
      display: flex;
      align-items: center;
      justify-content: center;
      min-height: 260px;
      touch-action: pan-y;

      img {
        max-width: 100%;
        max-height: 660px;
        width: auto;
        height: auto;
        min-width: 0;
        object-fit: contain;
        display: block;
      }
    }

    .stage-counter {
      position: absolute;
      bottom: 10px;
      right: 10px;
      padding: 3px 9px;
      border-radius: 999px;
      background: var(--darkroom-scrim);
      color: var(--darkroom-ink);
      font-size: var(--text-label);
      line-height: 1.3;
      pointer-events: none;
    }

    .thumb-strip {
      display: flex;
      gap: 8px;
      margin-top: 12px;
      max-width: 100%;
      overflow-x: auto;
      -webkit-overflow-scrolling: touch;
      overscroll-behavior-x: contain;
      padding-bottom: 4px;
    }

    .thumb {
      width: 64px;
      height: 64px;
      padding: 0;
      border: 2px solid transparent;
      border-radius: var(--radius-sm);
      overflow: hidden;
      cursor: pointer;
      flex-shrink: 0;
      background: transparent;

      &.active {
        border-color: var(--ink);
      }

      img {
        width: 100%;
        height: 100%;
        object-fit: contain;
        object-position: center;
        display: block;
      }
    }

    .no-image-panel {
      aspect-ratio: 4 / 3;
      border: 1px solid var(--border);
      border-radius: var(--radius-sm);
      display: flex;
      align-items: center;
      justify-content: center;
      color: var(--ink-muted);
      background: var(--surface-subtle);
    }

    .provenance {
      margin: 0 0 10px;
      font-size: 13px;
      color: var(--ink-muted);
      display: flex;
      align-items: center;
      gap: 8px;

      .prov-museum {
        display: inline-flex;
        align-items: center;
        gap: 6px;
      }

      .sep {
        color: var(--border-strong);
      }

      .pd {
        color: var(--pd-ink);
        font-weight: 500;
      }
    }

    .detail-title {
      font-family: var(--font-serif);
      font-size: var(--text-headline);
      font-weight: 400;
      line-height: 1.1;
      letter-spacing: -0.015em;
      margin: 0 0 18px;
    }

    .summary {
      color: var(--ink-muted);
      font-size: var(--text-body);
      line-height: 1.65;
      max-width: 62ch;
      margin: 0 0 24px;
      white-space: pre-line;
      text-wrap: pretty;

      :is(p, ul, ol, blockquote) {
        margin: 0 0 0.85em;
      }

      :is(p, ul, ol, blockquote):last-child {
        margin-bottom: 0;
      }
    }

    .actions {
      display: flex;
      flex-wrap: wrap;
      gap: 10px;
      margin-bottom: 32px;
      align-items: center;
    }

    .col-picker-wrap {
      position: relative;
    }

    .col-picker-menu {
      position: absolute;
      top: calc(100% + 6px);
      left: 0;
      min-width: 210px;
      max-width: calc(100vw - 32px);
      padding: 8px;
      border-radius: var(--radius-sm);
      border: 1px solid var(--border-strong);
      background: var(--surface);
      z-index: 25;
      display: flex;
      flex-direction: column;
      gap: 4px;
    }

    .col-picker-item {
      display: flex;
      align-items: center;
      gap: 8px;
      padding: 6px 8px;
      border-radius: 4px;
      font-size: var(--text-meta);
      cursor: pointer;

      &:hover {
        background: var(--surface-subtle);
      }
    }

    .meta-table {
      margin: 0;
      border-top: 1px solid var(--border);
    }

    .meta-row {
      display: grid;
      grid-template-columns: 130px 1fr;
      gap: 16px;
      padding: 11px 0;
      border-bottom: 1px solid var(--border);

      dt {
        font-size: 12.5px;
        color: var(--ink-faint);
        text-transform: capitalize;
      }

      dd {
        margin: 0;
        font-size: 14.5px;
      }
    }

    .maker-line {
      a {
        text-decoration: underline;
        text-decoration-color: var(--border-strong);
      }
      .qualifier {
        color: var(--ink-muted);
        margin-right: 4px;
      }
      .role {
        color: var(--ink-faint);
        margin-left: 6px;
        font-size: 13px;
      }
    }

    .cap {
      text-transform: capitalize;
    }

    .tags-section {
      margin-top: 24px;
      display: flex;
      flex-wrap: wrap;
      gap: 6px 14px;
      font-size: 13px;
      color: var(--ink-muted);
    }

    .tag-link {
      border-bottom: 1px solid var(--border);
      padding: 6px 0;
      display: inline-flex;
      align-items: center;

      &:hover {
        color: var(--ink);
        border-bottom-color: var(--ink);
      }
    }

    .related-section {
      margin-top: 64px;
      padding-top: 32px;
      border-top: 1px solid var(--border);
    }

    .related-heading {
      font-family: var(--font-serif);
      font-size: var(--text-title);
      font-weight: 400;
      margin: 0 0 24px;
    }

    @media (max-width: 900px) {
      .detail-grid {
        grid-template-columns: minmax(0, 1fr);
        gap: 32px;
      }
      .meta-row {
        grid-template-columns: 1fr;
        gap: 3px;
      }
    }

    .cite-menu {
      min-width: 230px;
      padding: 6px;
    }

    .cite-opt {
      width: 100%;
      appearance: none;
      border: 0;
      background: transparent;
      padding: 7px 9px;
      border-radius: var(--radius-sm);
      text-align: left;
      cursor: pointer;
      display: flex;
      flex-direction: column;
      gap: 1px;
      color: var(--ink);

      strong { font-size: var(--text-meta); font-weight: 500; }
      span { font-size: var(--text-label); color: var(--ink-faint); }
      &:hover { background: var(--surface-subtle); }
    }

    .pigment-link {
      display: inline-flex;
      align-items: center;
      gap: 8px;
      text-decoration: none;
      color: var(--ink);

      &:hover { color: var(--accent); }
    }

    .pigment-swatch {
      width: 14px;
      height: 14px;
      border-radius: 3px;
      border: 1px solid rgba(23, 22, 20, 0.18);
      flex-shrink: 0;
    }

    .pigment-hex {
      font-size: var(--text-label);
      color: var(--ink-faint);
    }

    @media (max-width: 640px) {
      .tag-link {
        min-height: 40px;
      }
      .related-section {
        margin-top: 48px;
        padding-top: 24px;
      }
    }
  `,
})
export class ObjectDetailComponent implements OnInit, OnDestroy {
  private readonly api = inject(CurioApiService);
  readonly auth = inject(AuthService);
  private readonly route = inject(ActivatedRoute);
  private readonly router = inject(Router);
  private readonly title = inject(Title);
  private readonly sanitizer = inject(DomSanitizer);

  @ViewChild('stageBtn') stageBtn?: ElementRef<HTMLButtonElement>;
  @ViewChild('closeZoomBtn') closeZoomBtn?: ElementRef<HTMLButtonElement>;
  @ViewChild('zoomModalEl') zoomModalEl?: ElementRef<HTMLElement>;

  readonly object = signal<ObjectDetail | null>(null);
  readonly sameMuseumRelated = signal<ObjectSummary[]>([]);
  readonly otherMuseumRelated = signal<ObjectSummary[]>([]);
  readonly loading = signal(true);
  readonly notFound = signal(false);
  readonly selectedImageIndex = signal(0);
  readonly viewMode = signal<'images' | '3d'>('images');
  readonly zoomOpen = signal(false);
  readonly copied = signal(false);
  readonly copiedFormat = signal('Citation');
  readonly citeOpen = signal(false);
  readonly pickerOpen = signal(false);
  readonly objectCollectionIds = signal<Set<string>>(new Set());
  readonly returnTo = signal<string | null>(null);
  readonly returnLabel = signal<string>('Collections');

  goBack(ev: Event, url: string): void {
    ev.preventDefault();
    this.router.navigateByUrl(url);
  }

  private touchStartX = 0;
  private touchStartY = 0;
  private lastSwipeAt = 0;

  readonly imageMedia = computed<MediaDto[]>(() => {
    const obj = this.object();
    if (!obj) return [];
    return obj.media.filter((m) => m.kind !== 'model_3d' && m.status !== 'broken');
  });

  readonly activeImage = computed<MediaDto | null>(() => {
    const imgs = this.imageMedia();
    return imgs[this.selectedImageIndex()] ?? imgs[0] ?? null;
  });

  readonly model3dUrl = computed<SafeResourceUrl | null>(() => {
    const obj = this.object();
    if (!obj) return null;
    const m3d = obj.media.find((m) => m.kind === 'model_3d');
    if (!m3d) return null;
    return this.sanitizer.bypassSecurityTrustResourceUrl(m3d.url);
  });

  readonly attributeEntries = computed(() => {
    const obj = this.object();
    if (!obj || !obj.attributes) return [];
    return Object.entries(obj.attributes)
      .filter(([, vals]) => Array.isArray(vals) && vals.length > 0)
      .map(([key, values]) => ({
        key,
        label: key.replace(/_/g, ' '),
        values,
      }));
  });

  ngOnInit(): void {
    this.route.paramMap.subscribe((params) => {
      const state = typeof window !== 'undefined' ? (window.history.state as Record<string, unknown> | null) : null;
      const back = typeof state?.['returnTo'] === 'string' && state['returnTo'].startsWith('/')
        ? state['returnTo']
        : null;
      const label = typeof state?.['returnLabel'] === 'string' && state['returnLabel'].trim()
        ? state['returnLabel']
        : 'Collections';
      this.returnTo.set(back);
      this.returnLabel.set(label);

      const id = params.get('id');
      if (!id) return;
      this.loadObject(id);
    });
  }

  private loadObject(id: string): void {
    this.loading.set(true);
    this.notFound.set(false);
    this.selectedImageIndex.set(0);
    this.sameMuseumRelated.set([]);
    this.otherMuseumRelated.set([]);

    this.api.getObject(id).subscribe({
      next: (res) => {
        if ('canonical_id' in res) {
          this.router.navigate(['/collections', res.canonical_id], { replaceUrl: true });
          return;
        }
        this.object.set(res);
        this.title.setTitle(`${res.title} — Curio`);
        const hasImages = res.media.some((m) => m.kind !== 'model_3d' && m.status !== 'broken');
        this.viewMode.set(hasImages ? 'images' : res.has_3d_model ? '3d' : 'images');
        this.pickerOpen.set(false);
        this.citeOpen.set(false);
        this.objectCollectionIds.set(new Set());
        this.setJsonLd(res);
        this.loading.set(false);
        this.auth.recordView(res.id);
        this.api.getRelatedObjects(res.id, 4, 4).subscribe({
          next: (rel) => {
            this.sameMuseumRelated.set(rel.same_museum ?? []);
            this.otherMuseumRelated.set(rel.other_museums ?? rel.items ?? []);
          },
          error: () => {
            this.sameMuseumRelated.set([]);
            this.otherMuseumRelated.set([]);
          },
        });
      },
      error: () => {
        this.notFound.set(true);
        this.loading.set(false);
      },
    });
  }

  openZoom(): void {
    this.zoomOpen.set(true);
    setTimeout(() => this.closeZoomBtn?.nativeElement.focus(), 0);
  }

  onStageClick(): void {
    if (Date.now() - this.lastSwipeAt < 350) return;
    this.openZoom();
  }

  onZoomBackdropClick(): void {
    if (Date.now() - this.lastSwipeAt < 350) return;
    this.closeZoom();
  }

  onTouchStart(event: TouchEvent): void {
    if (event.touches.length !== 1) return;
    this.touchStartX = event.touches[0].clientX;
    this.touchStartY = event.touches[0].clientY;
  }

  onTouchEnd(event: TouchEvent): void {
    if (event.changedTouches.length !== 1 || this.imageMedia().length <= 1) return;
    const dx = event.changedTouches[0].clientX - this.touchStartX;
    const dy = event.changedTouches[0].clientY - this.touchStartY;
    if (Math.abs(dx) >= 42 && Math.abs(dx) > Math.abs(dy) * 1.4) {
      this.lastSwipeAt = Date.now();
      this.stepImage(dx < 0 ? 1 : -1);
    }
  }

  closeZoom(): void {
    this.zoomOpen.set(false);
    setTimeout(() => this.stageBtn?.nativeElement.focus(), 0);
  }

  onModalKeydown(event: KeyboardEvent): void {
    if (event.key !== 'Tab') return;
    const container = this.zoomModalEl?.nativeElement;
    if (!container) return;
    const focusables = Array.from(
      container.querySelectorAll<HTMLElement>('button:not([disabled]), [tabindex]:not([tabindex="-1"])')
    );
    if (focusables.length === 0) return;
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  }

  ngOnDestroy(): void {
    this.removeJsonLd();
  }

  private setJsonLd(obj: ObjectDetail): void {
    if (typeof document === 'undefined') return;
    this.removeJsonLd();
    const img = obj.media.find((m) => m.kind !== 'model_3d' && m.status !== 'broken');
    const url = `https://curio.javalent.com/collections/${obj.id}`;
    const ld: Record<string, unknown> = {
      '@context': 'https://schema.org',
      '@type': 'VisualArtwork',
      name: obj.title,
      url,
      sameAs: obj.source_url,
      isPartOf: {
        '@type': 'Museum',
        name: obj.source_name,
      },
    };
    if (obj.makers.length > 0) {
      ld['creator'] = obj.makers.map((m) => ({ '@type': 'Person', name: m.name }));
    }
    if (obj.display_date) ld['dateCreated'] = obj.display_date;
    if (obj.medium) ld['artMedium'] = obj.medium;
    if (obj.object_type) ld['artform'] = obj.object_type;
    if (img) {
      ld['image'] = img.proxy_url_800
        ? `https://curio.javalent.com${img.proxy_url_800}`
        : img.url;
    }
    const script = document.createElement('script');
    script.id = 'curio-jsonld';
    script.type = 'application/ld+json';
    script.textContent = JSON.stringify(ld);
    document.head.appendChild(script);
  }

  private removeJsonLd(): void {
    if (typeof document === 'undefined') return;
    document.getElementById('curio-jsonld')?.remove();
  }

  @HostListener('window:keydown', ['$event'])
  onKeydown(event: KeyboardEvent): void {
    const tag = (event.target as HTMLElement | null)?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;

    if (event.key === 'Escape' && this.citeOpen()) {
      this.citeOpen.set(false);
    } else if (event.key === 'Escape' && this.zoomOpen()) {
      this.closeZoom();
    } else if (event.key === 'ArrowRight' && this.imageMedia().length > 1) {
      this.stepImage(1);
    } else if (event.key === 'ArrowLeft' && this.imageMedia().length > 1) {
      this.stepImage(-1);
    } else if ((event.key === 'z' || event.key === 'Z') && this.activeImage()) {
      if (this.zoomOpen()) {
        this.closeZoom();
      } else {
        this.openZoom();
      }
    }
  }

  stepImage(delta: number): void {
    const len = this.imageMedia().length;
    if (len <= 1) return;
    this.selectedImageIndex.update((i) => (i + delta + len) % len);
  }

  toggleSave(objectId: string): void {
    if (!this.auth.isSignedIn()) {
      this.router.navigate(['/signin'], {
        queryParams: { return_to: `/collections/${objectId}` },
      });
      return;
    }
    this.auth.toggleQuickSave(objectId).subscribe();
  }

  toggleCollectionPicker(objectId: string): void {
    const next = !this.pickerOpen();
    this.pickerOpen.set(next);
    if (next) {
      this.auth.getObjectCollectionIds(objectId).subscribe((ids) => {
        this.objectCollectionIds.set(new Set(ids));
      });
    }
  }

  toggleInCollection(collectionId: string, objectId: string, checked: boolean): void {
    const updateLocal = () => {
      const next = new Set(this.objectCollectionIds());
      if (checked) {
        next.add(collectionId);
      } else {
        next.delete(collectionId);
      }
      this.objectCollectionIds.set(next);
    };
    if (checked) {
      this.auth.addToCollection(collectionId, objectId).subscribe(updateLocal);
    } else {
      this.auth.removeFromCollection(collectionId, objectId).subscribe(updateLocal);
    }
  }

  copyCitation(label: string, text: string): void {
    this.citeOpen.set(false);
    navigator.clipboard?.writeText(text).then(() => {
      this.copiedFormat.set(label);
      this.copied.set(true);
      setTimeout(() => this.copied.set(false), 2200);
    });
  }

  formatChicago(obj: ObjectDetail): string {
    const maker = obj.makers.map((m) => m.name).join(', ');
    const date = obj.display_date ? `, ${obj.display_date}` : '';
    const medium = obj.medium ? ` ${obj.medium}.` : '';
    const url = `https://curio.javalent.com/collections/${obj.id}`;
    return `${maker ? maker + '. ' : ''}${obj.title}${date}.${medium} ${obj.source_name}. ${url}.`;
  }

  formatMla(obj: ObjectDetail): string {
    const maker = obj.makers.map((m) => m.name).join(', ');
    const date = obj.display_date ? `${obj.display_date}, ` : '';
    const url = `https://curio.javalent.com/collections/${obj.id}`;
    return `${maker ? maker + '. ' : ''}${obj.title}. ${date}${obj.source_name}. Curio, ${url}.`;
  }

  formatBibtex(obj: ObjectDetail): string {
    const key = `curio_${obj.id.slice(0, 8)}`;
    const author = obj.makers.map((m) => m.name).join(' and ') || obj.source_name;
    const year = obj.year_start !== null ? String(obj.year_start) : obj.display_date || 'n.d.';
    const url = `https://curio.javalent.com/collections/${obj.id}`;
    return `@misc{${key},\n  author = {${author}},\n  title = {{${obj.title}}},\n  year = {${year}},\n  howpublished = {${obj.source_name}},\n  url = {${url}}\n}`;
  }

  labelForLicense(lic: string): string {
    return licenseLabel(lic);
  }

  labelForPigment(id: string): string {
    return pigmentLabel(id);
  }
}
