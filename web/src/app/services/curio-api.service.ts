import { HttpClient, HttpParams } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { Observable, map } from 'rxjs';
import {
  ExhibitionDetail,
  ExhibitionsIndexResponse,
  ObjectDetail,
  RelatedObjectsResponse,
  SearchParams,
  SearchResponse,
  SourceIngestionStatus,
  SuggestItem,
  TimelineParams,
  TimelineResponse,
} from '../models/curio.models';

@Injectable({ providedIn: 'root' })
export class CurioApiService {
  private readonly http = inject(HttpClient);

  searchObjects(params: SearchParams): Observable<SearchResponse> {
    let httpParams = new HttpParams();
    if (params.q) httpParams = httpParams.set('q', params.q);
    if (params.source) httpParams = httpParams.set('source', params.source);
    if (params.object_type) httpParams = httpParams.set('object_type', params.object_type);
    if (params.license) httpParams = httpParams.set('license', params.license);
    if (params.public_domain !== undefined) {
      httpParams = httpParams.set('public_domain', String(params.public_domain));
    }
    if (params.has_3d !== undefined) {
      httpParams = httpParams.set('has_3d', String(params.has_3d));
    }
    if (params.year_min !== undefined && params.year_min !== null) {
      httpParams = httpParams.set('year_min', String(params.year_min));
    }
    if (params.year_max !== undefined && params.year_max !== null) {
      httpParams = httpParams.set('year_max', String(params.year_max));
    }
    if (params.maker) httpParams = httpParams.set('maker', params.maker);
    if (params.tag) httpParams = httpParams.set('tag', params.tag);
    if (params.color) httpParams = httpParams.set('color', params.color);
    if (params.sort) httpParams = httpParams.set('sort', params.sort);
    if (params.cursor) httpParams = httpParams.set('cursor', params.cursor);
    if (params.limit) httpParams = httpParams.set('limit', String(params.limit));

    return this.http.get<SearchResponse>('/api/v1/objects', { params: httpParams });
  }

  getObject(id: string): Observable<ObjectDetail | { canonical_id: string }> {
    return this.http.get<ObjectDetail | { canonical_id: string }>(
      `/api/v1/objects/${encodeURIComponent(id)}`
    );
  }

  getRelatedObjects(
    id: string,
    sameLimit = 4,
    otherLimit = 4
  ): Observable<RelatedObjectsResponse> {
    const params = new HttpParams()
      .set('same_limit', String(sameLimit))
      .set('other_limit', String(otherLimit));
    return this.http.get<RelatedObjectsResponse>(
      `/api/v1/objects/${encodeURIComponent(id)}/related`,
      { params }
    );
  }

  suggest(q: string, limit = 8): Observable<SuggestItem[]> {
    const params = new HttpParams().set('q', q).set('limit', String(limit));
    return this.http
      .get<{ items: SuggestItem[] }>('/api/v1/suggest', { params })
      .pipe(map((r) => r.items));
  }

  getIngestionStatus(): Observable<SourceIngestionStatus[]> {
    return this.http
      .get<{ sources: SourceIngestionStatus[] }>('/api/v1/status/ingestion')
      .pipe(map((r) => r.sources));
  }

  getTimeline(params: TimelineParams = {}): Observable<TimelineResponse> {
    let httpParams = new HttpParams();
    if (params.era) httpParams = httpParams.set('era', params.era);
    if (params.from !== undefined) httpParams = httpParams.set('from', String(params.from));
    if (params.to !== undefined) httpParams = httpParams.set('to', String(params.to));
    if (params.source) httpParams = httpParams.set('source', params.source);
    if (params.q) httpParams = httpParams.set('q', params.q);
    if (params.public_domain) httpParams = httpParams.set('public_domain', 'true');
    if (params.has_3d) httpParams = httpParams.set('has_3d', 'true');
    if (params.per_museum !== undefined) {
      httpParams = httpParams.set('per_museum', String(params.per_museum));
    }
    return this.http.get<TimelineResponse>('/api/v1/timeline', { params: httpParams });
  }

  getExhibitions(): Observable<ExhibitionsIndexResponse> {
    return this.http.get<ExhibitionsIndexResponse>('/api/v1/exhibitions');
  }

  getExhibition(slug: string): Observable<ExhibitionDetail> {
    return this.http.get<ExhibitionDetail>(
      `/api/v1/exhibitions/${encodeURIComponent(slug)}`
    );
  }
}
