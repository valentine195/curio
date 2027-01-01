import {
  AfterViewInit,
  Component,
  ElementRef,
  OnChanges,
  OnDestroy,
  SimpleChanges,
  ViewChild,
  input,
  output,
  signal,
} from '@angular/core';
import { TimelineEraBucket } from '../../models/curio.models';

const MUSEUM_PIGMENTS = [
  '#1e40af',
  '#0369a1',
  '#be185d',
  '#15803d',
  '#9f1239',
  '#4338ca',
  '#9a3412',
  '#6b21a8',
  '#a16207',
  '#0f766e',
];

@Component({
  selector: 'app-timeline-chronometer',
  standalone: true,
  template: `
    <div
      class="chrono-shell"
      [class.is-dragging]="dragging()"
      role="region"
      aria-label="Interactive historical chronometer"
    >
      <div class="chrono-readout" aria-live="polite">
        <span class="readout-year tabular">{{ readoutYear() }}</span>
        <span class="readout-sep" aria-hidden="true">·</span>
        <span class="readout-era">{{ readoutEra() }}</span>
        <span class="readout-meta tabular">{{ readoutMeta() }}</span>
        <span class="readout-hint">Drag or flick across centuries</span>
      </div>

      <div class="canvas-stage" #stageRef>
        <canvas
          #canvasRef
          class="chrono-canvas"
          tabindex="0"
          role="slider"
          aria-label="Scrub through historical eras from 4000 BCE to Present"
          [attr.aria-valuemin]="0"
          [attr.aria-valuemax]="Math.max(0, eras().length - 1)"
          [attr.aria-valuenow]="activeIndex() >= 0 ? activeIndex() : 0"
          [attr.aria-valuetext]="readoutEra() + ' (' + readoutYear() + ')'"
          (pointerdown)="onPointerDown($event)"
          (pointermove)="onPointerMove($event)"
          (pointerup)="onPointerUp($event)"
          (pointercancel)="onPointerUp($event)"
          (pointerleave)="onPointerLeave()"
          (wheel)="onWheel($event)"
          (keydown)="onKeyDown($event)"
        ></canvas>
      </div>

      <!-- Accessible & scannable era index rail synced with the chronometer -->
      <div class="era-rail" role="tablist" aria-label="Historical eras">
        @for (era of eras(); track era.slug; let i = $index) {
          <button
            type="button"
            role="tab"
            class="rail-btn"
            [class.active]="i === activeIndex()"
            [attr.aria-selected]="i === activeIndex()"
            (click)="selectByIndex(i)"
          >
            <span class="rail-short tabular">{{ era.short_label }}</span>
            <span class="rail-count tabular">{{ era.count.toLocaleString() }}</span>
          </button>
        }
      </div>
    </div>
  `,
  styles: `
    .chrono-shell {
      border-bottom: 1px solid var(--border);
      padding-bottom: 0.6rem;
      user-select: none;
    }

    .chrono-readout {
      display: flex;
      align-items: baseline;
      gap: 0.45rem;
      flex-wrap: wrap;
      margin-bottom: 0.5rem;
      min-height: 1.5rem;
    }

    .readout-year {
      font-family: var(--font-serif);
      font-size: 1.35rem;
      line-height: 1.1;
      color: var(--ink);
    }

    .readout-sep {
      color: var(--border-strong);
    }

    .readout-era {
      font-size: var(--text-meta);
      font-weight: 500;
      color: var(--ink);
    }

    .readout-meta {
      font-size: var(--text-label);
      color: var(--ink-faint);
    }

    .readout-hint {
      margin-left: auto;
      font-size: var(--text-label);
      color: var(--ink-faint);
    }

    .canvas-stage {
      position: relative;
      width: 100%;
      height: 112px;
      border-top: 1px solid var(--border);
      border-bottom: 1px solid var(--border);
      background: var(--bg);
      overflow: hidden;
    }

    .chrono-canvas {
      display: block;
      width: 100%;
      height: 100%;
      cursor: grab;
      touch-action: pan-y;

      &:focus-visible {
        outline: 2px solid var(--accent);
        outline-offset: -2px;
      }
    }

    .chrono-shell.is-dragging .chrono-canvas {
      cursor: grabbing;
    }

    .era-rail {
      display: grid;
      grid-template-columns: repeat(10, minmax(84px, 1fr));
      gap: 0.15rem;
      overflow-x: auto;
      padding-top: 0.4rem;
      scrollbar-width: thin;
    }

    .rail-btn {
      appearance: none;
      background: transparent;
      border: 0;
      border-bottom: 2px solid transparent;
      padding: 0.35rem 0.3rem 0.4rem;
      display: flex;
      flex-direction: column;
      align-items: flex-start;
      gap: 0.1rem;
      cursor: pointer;
      color: var(--ink-muted);
      text-align: left;
      transition: color 140ms ease, border-color 140ms ease;

      &:hover {
        color: var(--ink);
      }

      &.active {
        color: var(--ink);
        border-bottom-color: var(--accent);
      }
    }

    .rail-short {
      font-size: 0.72rem;
      font-weight: 600;
      white-space: nowrap;
    }

    .rail-count {
      font-size: 0.68rem;
      color: var(--ink-faint);
    }

    @media (max-width: 720px) {
      .readout-hint {
        display: none;
      }

      .canvas-stage {
        height: 96px;
      }

      .rail-btn {
        min-height: 44px;
        justify-content: center;
      }
    }
  `,
})
export class TimelineChronometerComponent implements AfterViewInit, OnChanges, OnDestroy {
  readonly eras = input<TimelineEraBucket[]>([]);
  readonly activeIndex = input<number>(7);
  readonly eraSelect = output<TimelineEraBucket>();

  @ViewChild('canvasRef', { static: true }) canvasRef!: ElementRef<HTMLCanvasElement>;
  @ViewChild('stageRef', { static: true }) stageRef!: ElementRef<HTMLDivElement>;

  protected readonly Math = Math;

  readonly dragging = signal<boolean>(false);
  readonly readoutYear = signal<string>('1850 – 1899');
  readonly readoutEra = signal<string>('Gilded & Victorian');
  readonly readoutMeta = signal<string>('');

  // Continuous normalized position in [0, N] where i + 0.5 is the center of era i
  private pos = 7.5;
  private targetPos = 7.5;
  private vel = 0;

  // Hover & drag state
  private hoverNorm: number | null = null;
  private isPointerDown = false;
  private dragMoved = false;
  private pointerStartX = 0;
  private lastPointerX = 0;
  private lastPointerTime = 0;
  private dragVelocity = 0;
  private coasting = false;

  // Rendering loop state (sleeps when settled for 0% idle CPU)
  private rafId: number | null = null;
  private lastFrameTime = 0;
  private resizeObserver: ResizeObserver | null = null;
  private width = 960;
  private height = 112;
  private dpr = 1;
  private reducedMotion = false;
  private initialized = false;

  ngAfterViewInit(): void {
    this.reducedMotion =
      typeof window !== 'undefined' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;

    this.resizeObserver = new ResizeObserver(() => this.measureAndDraw());
    this.resizeObserver.observe(this.stageRef.nativeElement);

    const idx = Math.max(0, this.activeIndex());
    this.pos = idx + 0.5;
    this.targetPos = idx + 0.5;
    this.initialized = true;
    this.updateReadout(this.pos);
    this.measureAndDraw();
  }

  ngOnChanges(changes: SimpleChanges): void {
    if (!this.initialized) return;
    if (changes['activeIndex'] || changes['eras']) {
      const n = this.eras().length;
      if (n > 0 && !this.isPointerDown && !this.coasting) {
        const idx = Math.max(0, Math.min(n - 1, this.activeIndex()));
        this.targetPos = idx + 0.5;
        if (this.reducedMotion) {
          this.pos = this.targetPos;
          this.vel = 0;
        }
        this.updateReadout(this.hoverNorm ?? this.targetPos);
        this.scheduleLoop();
      } else {
        this.draw();
      }
    }
  }

  ngOnDestroy(): void {
    if (this.rafId !== null) cancelAnimationFrame(this.rafId);
    this.resizeObserver?.disconnect();
  }

  selectByIndex(index: number): void {
    const list = this.eras();
    const era = list[index];
    if (!era) return;
    this.coasting = false;
    this.targetPos = index + 0.5;
    if (this.reducedMotion) {
      this.pos = this.targetPos;
      this.vel = 0;
    }
    this.updateReadout(this.targetPos);
    this.scheduleLoop();
    this.eraSelect.emit(era);
  }

  onPointerDown(ev: PointerEvent): void {
    if (ev.button !== 0 || this.eras().length === 0) return;
    const canvas = this.canvasRef.nativeElement;
    canvas.setPointerCapture(ev.pointerId);
    this.isPointerDown = true;
    this.dragging.set(true);
    this.dragMoved = false;
    this.coasting = false;
    this.vel = 0;
    this.dragVelocity = 0;
    this.pointerStartX = ev.clientX;
    this.lastPointerX = ev.clientX;
    this.lastPointerTime = performance.now();

    const norm = this.clientXToNorm(ev.clientX);
    this.hoverNorm = norm;
    this.pos = norm;
    this.targetPos = norm;
    this.updateReadout(norm);
    this.draw();
  }

  onPointerMove(ev: PointerEvent): void {
    const n = this.eras().length;
    if (n === 0) return;
    const norm = this.clientXToNorm(ev.clientX);
    this.hoverNorm = norm;

    if (this.isPointerDown) {
      const dx = ev.clientX - this.lastPointerX;
      if (Math.abs(ev.clientX - this.pointerStartX) > 4) {
        this.dragMoved = true;
      }
      const now = performance.now();
      const dt = Math.max(8, now - this.lastPointerTime);
      const normDelta = (dx / Math.max(1, this.width)) * n;
      // Exponential smoothing of flick velocity (eras per second)
      const instantVel = (normDelta / dt) * 1000;
      this.dragVelocity = this.dragVelocity * 0.55 + instantVel * 0.45;

      this.pos = norm;
      this.targetPos = norm;
      this.lastPointerX = ev.clientX;
      this.lastPointerTime = now;
      this.updateReadout(norm);
      this.draw();
    } else {
      this.updateReadout(norm);
      this.draw();
    }
  }

  onPointerUp(ev: PointerEvent): void {
    if (!this.isPointerDown) return;
    const canvas = this.canvasRef.nativeElement;
    if (canvas.hasPointerCapture(ev.pointerId)) {
      canvas.releasePointerCapture(ev.pointerId);
    }
    this.isPointerDown = false;
    this.dragging.set(false);

    const n = this.eras().length;
    if (n === 0) return;

    if (!this.dragMoved || this.reducedMotion) {
      const idx = this.normToIndex(this.pos);
      this.commitIndex(idx);
      return;
    }

    // Apply inertial flick if released with meaningful momentum
    if (Math.abs(this.dragVelocity) > 1.2) {
      this.vel = Math.max(-18, Math.min(18, this.dragVelocity));
      this.coasting = true;
      this.scheduleLoop();
    } else {
      const idx = this.normToIndex(this.pos);
      this.commitIndex(idx);
    }
  }

  onPointerLeave(): void {
    if (this.isPointerDown) return;
    this.hoverNorm = null;
    this.updateReadout(this.targetPos);
    this.draw();
  }

  onWheel(ev: WheelEvent): void {
    const n = this.eras().length;
    if (n === 0) return;
    // Respond to horizontal trackpad swipes or Shift+Wheel without hijacking vertical scroll
    const horiz = Math.abs(ev.deltaX) > Math.abs(ev.deltaY) ? ev.deltaX : ev.shiftKey ? ev.deltaY : 0;
    if (Math.abs(horiz) < 8) return;
    ev.preventDefault();

    const step = horiz > 0 ? 1 : -1;
    const current = this.activeIndex() >= 0 ? this.activeIndex() : this.normToIndex(this.pos);
    const next = Math.max(0, Math.min(n - 1, current + step));
    if (next !== current) {
      this.selectByIndex(next);
    }
  }

  onKeyDown(ev: KeyboardEvent): void {
    const n = this.eras().length;
    if (n === 0) return;
    const current = this.activeIndex() >= 0 ? this.activeIndex() : 0;
    if (ev.key === 'ArrowLeft') {
      ev.preventDefault();
      if (current > 0) this.selectByIndex(current - 1);
    } else if (ev.key === 'ArrowRight') {
      ev.preventDefault();
      if (current < n - 1) this.selectByIndex(current + 1);
    } else if (ev.key === 'Home') {
      ev.preventDefault();
      this.selectByIndex(0);
    } else if (ev.key === 'End') {
      ev.preventDefault();
      this.selectByIndex(n - 1);
    }
  }

  private commitIndex(idx: number): void {
    const list = this.eras();
    const clamped = Math.max(0, Math.min(list.length - 1, idx));
    this.coasting = false;
    this.targetPos = clamped + 0.5;
    if (this.reducedMotion) {
      this.pos = this.targetPos;
      this.vel = 0;
    }
    this.updateReadout(this.targetPos);
    this.scheduleLoop();
    const era = list[clamped];
    if (era && clamped !== this.activeIndex()) {
      this.eraSelect.emit(era);
    }
  }

  private scheduleLoop(): void {
    if (this.rafId !== null) return;
    this.lastFrameTime = performance.now();
    this.rafId = requestAnimationFrame((ts) => this.tick(ts));
  }

  private tick(now: number): void {
    this.rafId = null;
    const dt = Math.min(0.05, Math.max(0.001, (now - this.lastFrameTime) / 1000));
    this.lastFrameTime = now;
    const n = this.eras().length;

    if (this.coasting && n > 0) {
      this.pos += this.vel * dt;
      // Exponential friction decay
      this.vel *= Math.pow(0.06, dt);
      if (this.pos < 0.15) {
        this.pos = 0.15;
        this.vel = 0;
      } else if (this.pos > n - 0.15) {
        this.pos = n - 0.15;
        this.vel = 0;
      }
      this.updateReadout(this.pos);
      if (Math.abs(this.vel) < 0.65) {
        const idx = this.normToIndex(this.pos);
        this.commitIndex(idx);
      } else {
        this.draw();
        this.scheduleLoop();
        return;
      }
    }

    // Critically-damped spring toward targetPos
    const stiffness = 220;
    const damping = 26;
    const force = (this.targetPos - this.pos) * stiffness;
    const accel = force - this.vel * damping;
    this.vel += accel * dt;
    this.pos += this.vel * dt;

    this.draw();

    const settled =
      Math.abs(this.targetPos - this.pos) < 0.0015 && Math.abs(this.vel) < 0.005;
    if (settled) {
      this.pos = this.targetPos;
      this.vel = 0;
      this.draw();
    } else {
      this.scheduleLoop();
    }
  }

  private measureAndDraw(): void {
    const stage = this.stageRef.nativeElement;
    const canvas = this.canvasRef.nativeElement;
    const rect = stage.getBoundingClientRect();
    this.width = Math.max(280, Math.round(rect.width));
    this.height = Math.max(88, Math.round(rect.height));
    this.dpr = Math.min(2, window.devicePixelRatio || 1);

    canvas.width = Math.round(this.width * this.dpr);
    canvas.height = Math.round(this.height * this.dpr);
    this.draw();
  }

  private draw(): void {
    const canvas = this.canvasRef?.nativeElement;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const list = this.eras();
    const n = list.length;
    const w = this.width;
    const h = this.height;

    ctx.save();
    ctx.scale(this.dpr, this.dpr);
    ctx.clearRect(0, 0, w, h);

    if (n === 0) {
      ctx.restore();
      return;
    }

    const colW = w / n;
    const allBinCounts = list.flatMap((e) => (e.bins && e.bins.length > 0 ? e.bins : [e.count]));
    const maxBinCount = Math.max(1, ...allBinCounts);
    const activeIdx = this.normToIndex(this.pos);
    const hoverIdx = this.hoverNorm !== null ? this.normToIndex(this.hoverNorm) : -1;
    const hoverBinIdx =
      this.hoverNorm !== null
        ? Math.min(9, Math.max(0, Math.floor((this.hoverNorm - hoverIdx) * 10)))
        : -1;

    const topPad = 14;
    const baseY = h - 18;
    const maxBarH = baseY - topPad - 12;

    // 1. Active era archival paper wash (Linen Wash #f2f0ea)
    const activeX = activeIdx * colW;
    ctx.fillStyle = '#f2f0ea';
    ctx.fillRect(activeX, 0, colW, h);

    // Subtle hover wash on hovered inactive era
    if (hoverIdx >= 0 && hoverIdx !== activeIdx) {
      ctx.fillStyle = 'rgba(242, 240, 234, 0.52)';
      ctx.fillRect(hoverIdx * colW, 0, colW, h);
    }

    // 2. Era dividers, ruler ticks, density strata, and museum pigment pips
    for (let i = 0; i < n; i++) {
      const era = list[i];
      const x0 = i * colW;
      const isAct = i === activeIdx;
      const isHov = i === hoverIdx;

      // Vertical hairline era boundary
      if (i > 0) {
        ctx.strokeStyle = '#e6e2da';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(Math.round(x0) + 0.5, 0);
        ctx.lineTo(Math.round(x0) + 0.5, h);
        ctx.stroke();
      }

      // Fine ruler sub-ticks along the bottom baseline (5 per era)
      for (let t = 1; t < 5; t++) {
        const tx = Math.round(x0 + (colW * t) / 5) + 0.5;
        ctx.strokeStyle = isAct ? '#8f887d' : '#e6e2da';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(tx, baseY);
        ctx.lineTo(tx, baseY + (t === 2 ? 7 : 4));
        ctx.stroke();
      }

      // Museum pigment constellation pips along the top margin (one per museum in era)
      const mCount = Math.min(MUSEUM_PIGMENTS.length, Math.max(0, era.museum_count));
      if (mCount > 0) {
        const compact = colW < 56;
        const pipRadius = compact ? (isAct ? 1.45 : 1.15) : isAct ? 2.1 : 1.6;
        const pipGap = Math.min(compact ? 3.4 : 7, (colW - (compact ? 6 : 16)) / Math.max(1, mCount - 1));
        const pipStartX = x0 + (colW - (mCount - 1) * pipGap) / 2;
        for (let m = 0; m < mCount; m++) {
          ctx.fillStyle = isAct || isHov ? MUSEUM_PIGMENTS[m] : 'rgba(143, 136, 125, 0.55)';
          ctx.beginPath();
          ctx.arc(pipStartX + m * pipGap, 8, pipRadius, 0, Math.PI * 2);
          ctx.fill();
        }
      }

      // Real 10-bin chronological histogram inside each era column (100 real buckets total)
      const bins = era.bins && era.bins.length > 0 ? era.bins : [era.count];
      const binCount = bins.length;
      const padX = colW < 56 ? 3 : 6;
      const innerW = Math.max(10, colW - padX * 2);
      const slotW = innerW / binCount;
      const barW = Math.max(1.5, Math.min(6, slotW * 0.62));

      for (let b = 0; b < binCount; b++) {
        const count = bins[b] ?? 0;
        const isHoveredBin = isHov && b === hoverBinIdx;
        const ratio =
          count > 0 ? Math.log10(count + 1) / Math.log10(maxBinCount + 1) : 0;
        const bh = count > 0 ? Math.max(3, Math.round(ratio * maxBarH)) : 1.5;
        const bx = x0 + padX + b * slotW + (slotW - barW) / 2;

        if (count === 0) {
          ctx.fillStyle = isAct ? 'rgba(154, 52, 18, 0.22)' : '#e6e2da';
        } else if (isAct) {
          ctx.fillStyle = isHoveredBin ? '#7c2d12' : '#9a3412';
        } else if (isHoveredBin) {
          ctx.fillStyle = '#171614';
        } else if (isHov) {
          ctx.fillStyle = '#6b655f';
        } else {
          ctx.fillStyle = '#c4beb3';
        }

        ctx.fillRect(bx, baseY - 2 - bh, barW, bh);
      }
    }

    // 3. Baseline hairline rule
    ctx.strokeStyle = '#8f887d';
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(0, baseY + 0.5);
    ctx.lineTo(w, baseY + 0.5);
    ctx.stroke();

    // 4. Hover vernier hairline (Warm Slate)
    if (this.hoverNorm !== null && !this.isPointerDown) {
      const hx = Math.round((this.hoverNorm / n) * w) + 0.5;
      ctx.strokeStyle = 'rgba(87, 83, 78, 0.55)';
      ctx.lineWidth = 1;
      ctx.setLineDash([3, 3]);
      ctx.beginPath();
      ctx.moveTo(hx, 0);
      ctx.lineTo(hx, baseY);
      ctx.stroke();
      ctx.setLineDash([]);
    }

    // 5. Spring-driven Venetian Terracotta chronometer needle + precision diamond reticle
    const needleX = Math.max(2, Math.min(w - 2, (this.pos / n) * w));
    ctx.strokeStyle = '#9a3412';
    ctx.lineWidth = 1.75;
    ctx.beginPath();
    ctx.moveTo(needleX, 0);
    ctx.lineTo(needleX, baseY);
    ctx.stroke();

    // Precision diamond reticle on the baseline
    ctx.fillStyle = '#9a3412';
    ctx.beginPath();
    ctx.moveTo(needleX, baseY - 5);
    ctx.lineTo(needleX + 5, baseY);
    ctx.lineTo(needleX, baseY + 5);
    ctx.lineTo(needleX - 5, baseY);
    ctx.closePath();
    ctx.fill();

    // Center pinhole on diamond (Gallery Alabaster)
    ctx.fillStyle = '#faf9f6';
    ctx.beginPath();
    ctx.arc(needleX, baseY, 1.4, 0, Math.PI * 2);
    ctx.fill();

    ctx.restore();
  }

  private clientXToNorm(clientX: number): number {
    const rect = this.canvasRef.nativeElement.getBoundingClientRect();
    const n = this.eras().length;
    const rel = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
    return rel * n;
  }

  private normToIndex(norm: number): number {
    const n = this.eras().length;
    if (n === 0) return 0;
    return Math.max(0, Math.min(n - 1, Math.floor(norm)));
  }

  private updateReadout(norm: number): void {
    const list = this.eras();
    if (list.length === 0) return;
    const idx = this.normToIndex(norm);
    const era = list[idx];
    const frac = Math.max(0, Math.min(1, norm - idx));
    const approxYear = Math.round(era.year_min + frac * (era.year_max - era.year_min));

    if ((this.isPointerDown || this.hoverNorm !== null) && era.bins && era.bins.length === 10) {
      const binIdx = Math.min(9, Math.max(0, Math.floor(frac * 10)));
      const span = era.year_max - era.year_min + 1;
      const binStart = Math.round(era.year_min + (binIdx / 10) * span);
      const binEnd = Math.min(era.year_max, Math.round(era.year_min + ((binIdx + 1) / 10) * span) - 1);
      const binCount = era.bins[binIdx] ?? 0;
      this.readoutYear.set(
        binEnd > binStart
          ? `${this.formatYear(binStart)}–${this.formatYear(binEnd)}`
          : this.formatYear(binStart)
      );
      this.readoutEra.set(era.label);
      this.readoutMeta.set(
        `${binCount.toLocaleString()} ${binCount === 1 ? 'work' : 'works'} in slice · ${era.count.toLocaleString()} in era`
      );
      return;
    }

    if (this.isPointerDown || this.hoverNorm !== null) {
      this.readoutYear.set(`c. ${this.formatYear(approxYear)}`);
    } else {
      this.readoutYear.set(era.short_label);
    }
    this.readoutEra.set(era.label);
    this.readoutMeta.set(
      `${era.count.toLocaleString()} works · ${era.museum_count} ${era.museum_count === 1 ? 'museum' : 'museums'}`
    );
  }

  private formatYear(year: number): string {
    if (year < 0) return `${Math.abs(year)} BCE`;
    if (year === 0) return '1 BCE';
    return year >= 1000 ? `${year}` : `${year} CE`;
  }
}
