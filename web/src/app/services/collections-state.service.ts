import { Injectable } from '@angular/core';
import { ObjectSummary, SearchFacets } from '../models/curio.models';

export interface CollectionsSnapshot {
  key: string;
  items: ObjectSummary[];
  facets: SearchFacets | null;
  nextCursor: string | null;
  scrollY: number;
}

@Injectable({ providedIn: 'root' })
export class CollectionsStateService {
  private snapshot: CollectionsSnapshot | null = null;

  save(snapshot: CollectionsSnapshot): void {
    this.snapshot = snapshot;
  }

  peek(key: string): CollectionsSnapshot | null {
    if (this.snapshot && this.snapshot.key === key) {
      return this.snapshot;
    }
    return null;
  }

  clear(): void {
    this.snapshot = null;
  }
}
