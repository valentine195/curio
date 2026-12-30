import { HttpClient, HttpParams } from '@angular/common/http';
import { Injectable, computed, inject, signal } from '@angular/core';
import { Observable, firstValueFrom, map, tap } from 'rxjs';
import {
  AuthMeResponse,
  AuthProviders,
  AuthUser,
  HistoryItem,
  ObjectSummary,
  PasskeySummary,
  PublicCollection,
  UserCollection,
} from '../models/curio.models';

function b64urlToBuffer(b64url: string): ArrayBuffer {
  const pad = '='.repeat((4 - (b64url.length % 4)) % 4);
  const b64 = (b64url + pad).replace(/-/g, '+').replace(/_/g, '/');
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) {
    bytes[i] = bin.charCodeAt(i);
  }
  return bytes.buffer;
}

function bufferToB64url(buf: ArrayBuffer | ArrayBufferView): string {
  const bytes =
    buf instanceof ArrayBuffer
      ? new Uint8Array(buf)
      : new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength);
  let bin = '';
  for (let i = 0; i < bytes.length; i++) {
    bin += String.fromCharCode(bytes[i]);
  }
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

@Injectable({ providedIn: 'root' })
export class AuthService {
  private readonly http = inject(HttpClient);

  readonly user = signal<AuthUser | null>(null);
  readonly providers = signal<AuthProviders>({ google: false, apple: false, passkeys: true });
  readonly passkeyCount = signal(0);
  readonly savedIds = signal<Set<string>>(new Set());
  readonly collections = signal<UserCollection[]>([]);
  readonly ready = signal(false);

  readonly isSignedIn = computed(() => this.user() !== null);
  readonly webauthnSupported = computed(
    () => typeof window !== 'undefined' && Boolean(window.PublicKeyCredential)
  );

  constructor() {
    this.loadProviders();
    this.refreshMe();
  }

  loadProviders(): void {
    this.http.get<AuthProviders>('/api/v1/auth/providers').subscribe({
      next: (p) => this.providers.set(p),
      error: () => {},
    });
  }

  refreshMe(): void {
    this.http.get<AuthMeResponse>('/api/v1/auth/me').subscribe({
      next: (res) => {
        this.user.set(res.user);
        this.passkeyCount.set(res.passkey_count);
        this.savedIds.set(new Set(res.saved_object_ids || []));
        this.ready.set(true);
        if (res.user) {
          this.refreshCollections();
        } else {
          this.collections.set([]);
        }
      },
      error: () => {
        this.user.set(null);
        this.savedIds.set(new Set());
        this.collections.set([]);
        this.ready.set(true);
      },
    });
  }

  refreshCollections(): void {
    this.http.get<{ items: UserCollection[] }>('/api/v1/me/collections').subscribe({
      next: (res) => this.collections.set(res.items),
      error: () => {},
    });
  }

  isSaved(objectId: string): boolean {
    return this.savedIds().has(objectId);
  }

  signInWithGoogle(returnTo = '/'): void {
    const dest = `/api/v1/auth/google/start?return_to=${encodeURIComponent(returnTo)}`;
    window.location.href = dest;
  }

  signInWithApple(returnTo = '/'): void {
    const dest = `/api/v1/auth/apple/start?return_to=${encodeURIComponent(returnTo)}`;
    window.location.href = dest;
  }

  async registerPasskey(displayName?: string, label?: string): Promise<AuthUser> {
    if (!this.webauthnSupported()) {
      throw new Error('Passkeys are not supported in this browser.');
    }
    const startRes = await firstValueFrom(
      this.http.post<{ challenge_id: string; options: { publicKey: any } }>(
        '/api/v1/auth/passkey/register/start',
        { display_name: displayName, label }
      )
    );

    const pk = startRes.options.publicKey;
    const publicKey: PublicKeyCredentialCreationOptions = {
      ...pk,
      challenge: b64urlToBuffer(pk.challenge),
      user: {
        ...pk.user,
        id: b64urlToBuffer(pk.user.id),
      },
      excludeCredentials: (pk.excludeCredentials || []).map((c: any) => ({
        ...c,
        id: b64urlToBuffer(c.id),
      })),
    };

    const cred = (await navigator.credentials.create({ publicKey })) as PublicKeyCredential | null;
    if (!cred) {
      throw new Error('Passkey creation was cancelled.');
    }
    const attResp = cred.response as AuthenticatorAttestationResponse;
    const payload = {
      challenge_id: startRes.challenge_id,
      label: label || this.defaultPasskeyLabel(),
      credential: {
        id: cred.id,
        rawId: bufferToB64url(cred.rawId),
        type: cred.type,
        response: {
          attestationObject: bufferToB64url(attResp.attestationObject),
          clientDataJSON: bufferToB64url(attResp.clientDataJSON),
          transports: attResp.getTransports ? attResp.getTransports() : undefined,
        },
        extensions: cred.getClientExtensionResults ? cred.getClientExtensionResults() : {},
      },
    };

    const finishRes = await firstValueFrom(
      this.http.post<{ user: AuthUser }>('/api/v1/auth/passkey/register/finish', payload)
    );
    this.refreshMe();
    return finishRes.user;
  }

  async loginWithPasskey(): Promise<AuthUser> {
    if (!this.webauthnSupported()) {
      throw new Error('Passkeys are not supported in this browser.');
    }
    const startRes = await firstValueFrom(
      this.http.post<{ challenge_id: string; options: { publicKey: any } }>(
        '/api/v1/auth/passkey/login/start',
        {}
      )
    );

    const pk = startRes.options.publicKey;
    const publicKey: PublicKeyCredentialRequestOptions = {
      ...pk,
      challenge: b64urlToBuffer(pk.challenge),
      allowCredentials: (pk.allowCredentials || []).map((c: any) => ({
        ...c,
        id: b64urlToBuffer(c.id),
      })),
    };

    const cred = (await navigator.credentials.get({ publicKey })) as PublicKeyCredential | null;
    if (!cred) {
      throw new Error('Passkey sign-in was cancelled.');
    }
    const assertResp = cred.response as AuthenticatorAssertionResponse;
    const payload = {
      challenge_id: startRes.challenge_id,
      credential: {
        id: cred.id,
        rawId: bufferToB64url(cred.rawId),
        type: cred.type,
        response: {
          authenticatorData: bufferToB64url(assertResp.authenticatorData),
          clientDataJSON: bufferToB64url(assertResp.clientDataJSON),
          signature: bufferToB64url(assertResp.signature),
          userHandle: assertResp.userHandle ? bufferToB64url(assertResp.userHandle) : null,
        },
        extensions: cred.getClientExtensionResults ? cred.getClientExtensionResults() : {},
      },
    };

    const finishRes = await firstValueFrom(
      this.http.post<{ user: AuthUser }>('/api/v1/auth/passkey/login/finish', payload)
    );
    this.refreshMe();
    return finishRes.user;
  }

  logout(): Observable<{ ok: boolean }> {
    return this.http.post<{ ok: boolean }>('/api/v1/auth/logout', {}).pipe(
      tap(() => {
        this.user.set(null);
        this.passkeyCount.set(0);
        this.savedIds.set(new Set());
        this.collections.set([]);
      })
    );
  }

  toggleQuickSave(objectId: string): Observable<{ saved: boolean }> {
    const currentlySaved = this.isSaved(objectId);
    const req$ = currentlySaved
      ? this.http.delete<{ saved: boolean }>(`/api/v1/me/saved/${encodeURIComponent(objectId)}`)
      : this.http.post<{ saved: boolean }>(`/api/v1/me/saved/${encodeURIComponent(objectId)}`, {});

    return req$.pipe(
      tap((res) => {
        const next = new Set(this.savedIds());
        if (res.saved) {
          next.add(objectId);
        } else {
          next.delete(objectId);
        }
        this.savedIds.set(next);
        this.refreshCollections();
      })
    );
  }

  createCollection(name: string, isPublic = false): Observable<UserCollection> {
    return this.http
      .post<UserCollection>('/api/v1/me/collections', { name, is_public: isPublic })
      .pipe(tap(() => this.refreshCollections()));
  }

  updateCollection(
    id: string,
    patch: { name?: string; is_public?: boolean }
  ): Observable<UserCollection> {
    return this.http
      .patch<UserCollection>(`/api/v1/me/collections/${encodeURIComponent(id)}`, patch)
      .pipe(tap(() => this.refreshCollections()));
  }

  deleteCollection(id: string): Observable<{ deleted: boolean }> {
    return this.http
      .delete<{ deleted: boolean }>(`/api/v1/me/collections/${encodeURIComponent(id)}`)
      .pipe(tap(() => this.refreshCollections()));
  }

  getCollectionItems(
    id: string
  ): Observable<{ collection: UserCollection; items: ObjectSummary[] }> {
    return this.http.get<{ collection: UserCollection; items: ObjectSummary[] }>(
      `/api/v1/me/collections/${encodeURIComponent(id)}/items`
    );
  }

  addToCollection(collectionId: string, objectId: string): Observable<{ saved: boolean }> {
    return this.http
      .put<{ saved: boolean }>(
        `/api/v1/me/collections/${encodeURIComponent(collectionId)}/items/${encodeURIComponent(objectId)}`,
        {}
      )
      .pipe(
        tap(() => {
          const next = new Set(this.savedIds());
          next.add(objectId);
          this.savedIds.set(next);
          this.refreshCollections();
        })
      );
  }

  removeFromCollection(collectionId: string, objectId: string): Observable<{ removed: boolean }> {
    return this.http
      .delete<{ removed: boolean }>(
        `/api/v1/me/collections/${encodeURIComponent(collectionId)}/items/${encodeURIComponent(objectId)}`
      )
      .pipe(tap(() => this.refreshCollections()));
  }

  getObjectCollectionIds(objectId: string): Observable<string[]> {
    return this.http
      .get<{ collection_ids: string[] }>(
        `/api/v1/me/objects/${encodeURIComponent(objectId)}/collections`
      )
      .pipe(map((r) => r.collection_ids));
  }

  getSharedCollection(slug: string): Observable<PublicCollection> {
    return this.http.get<PublicCollection>(
      `/api/v1/collections/shared/${encodeURIComponent(slug)}`
    );
  }

  recordView(objectId: string): void {
    if (!this.isSignedIn()) return;
    this.http.post(`/api/v1/me/history/${encodeURIComponent(objectId)}`, {}).subscribe({
      error: () => {},
    });
  }

  getHistory(limit = 40): Observable<HistoryItem[]> {
    const params = new HttpParams().set('limit', String(limit));
    return this.http
      .get<{ items: HistoryItem[] }>('/api/v1/me/history', { params })
      .pipe(map((r) => r.items));
  }

  clearHistory(): Observable<{ cleared: number }> {
    return this.http.delete<{ cleared: number }>('/api/v1/me/history');
  }

  getRecommendations(limit = 8): Observable<ObjectSummary[]> {
    const params = new HttpParams().set('limit', String(limit));
    return this.http
      .get<{ items: ObjectSummary[] }>('/api/v1/me/recommendations', { params })
      .pipe(map((r) => r.items));
  }

  listPasskeys(): Observable<PasskeySummary[]> {
    return this.http
      .get<{ items: PasskeySummary[] }>('/api/v1/me/passkeys')
      .pipe(map((r) => r.items));
  }

  deletePasskey(id: string): Observable<{ deleted: boolean }> {
    return this.http
      .delete<{ deleted: boolean }>(`/api/v1/me/passkeys/${encodeURIComponent(id)}`)
      .pipe(tap(() => this.refreshMe()));
  }

  private defaultPasskeyLabel(): string {
    const ua = navigator.userAgent || '';
    if (/iPhone/i.test(ua)) return 'iPhone Passkey';
    if (/iPad/i.test(ua)) return 'iPad Passkey';
    if (/Macintosh/i.test(ua)) return 'Mac Passkey';
    if (/Android/i.test(ua)) return 'Android Passkey';
    if (/Windows/i.test(ua)) return 'Windows Passkey';
    return 'Passkey';
  }
}
