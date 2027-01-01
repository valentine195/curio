export interface ObjectSummary {
  id: string;
  source_id: string;
  source_name: string;
  external_id: string;
  title: string;
  object_type: string | null;
  display_date: string | null;
  year_start: number | null;
  year_end: number | null;
  license: string;
  is_public_domain: boolean;
  has_primary_image: boolean;
  has_3d_model: boolean;
  quality_score: number;
  primary_maker: string | null;
  primary_media_id: string | null;
  primary_image_url: string | null;
  primary_alt_text: string | null;
}

export interface MakerDto {
  id: string;
  name: string;
  sort_name: string | null;
  role: string;
  qualifier: string | null;
  position: number;
}

export interface MediaDto {
  id: string;
  kind: 'iiif' | 'direct_image' | 'model_3d' | string;
  url: string;
  proxy_url: string | null;
  proxy_url_400: string | null;
  proxy_url_800: string | null;
  proxy_url_1600: string | null;
  iiif_base_url: string | null;
  alt_text: string | null;
  width: number | null;
  height: number | null;
  license: string;
  is_primary: boolean;
  position: number;
  status: string;
}

export interface TagDto {
  tag: string;
  vocabulary: string;
}

export interface ObjectDetail {
  id: string;
  source_id: string;
  source_name: string;
  external_id: string;
  source_url: string;
  title: string;
  object_type: string | null;
  display_date: string | null;
  year_start: number | null;
  year_end: number | null;
  summary: string | null;
  medium: string | null;
  dimensions_display: string | null;
  license: string;
  is_public_domain: boolean;
  has_primary_image: boolean;
  has_3d_model: boolean;
  quality_score: number;
  dominant_hex?: string | null;
  color_family?: string | null;
  attributes: Record<string, string[]>;
  makers: MakerDto[];
  media: MediaDto[];
  tags: TagDto[];
  attribution_text: string;
}

export interface FacetBucket {
  value: string;
  label: string | null;
  count: number;
}

export interface SearchFacets {
  sources: FacetBucket[];
  object_types: FacetBucket[];
  licenses: FacetBucket[];
  has_3d_count: number;
}

export interface SearchResponse {
  items: ObjectSummary[];
  next_cursor: string | null;
  facets: SearchFacets;
}

export interface RelatedObjectsResponse {
  items: ObjectSummary[];
  same_museum: ObjectSummary[];
  other_museums: ObjectSummary[];
}

export interface AuthProviders {
  google: boolean;
  apple: boolean;
  passkeys: boolean;
}

export interface AuthUser {
  id: string;
  email: string | null;
  display_name: string;
  avatar_url: string | null;
  created_at: string;
}

export interface AuthMeResponse {
  user: AuthUser | null;
  passkey_count: number;
  saved_object_ids: string[];
}

export interface PasskeySummary {
  id: string;
  label: string;
  created_at: string;
  last_used_at: string | null;
}

export interface UserCollection {
  id: string;
  name: string;
  slug: string;
  is_default: boolean;
  is_public: boolean;
  item_count: number;
  created_at: string;
  updated_at: string;
}

export interface PublicCollection {
  id: string;
  name: string;
  slug: string;
  owner_name: string;
  item_count: number;
  items: ObjectSummary[];
}

export interface HistoryItem extends ObjectSummary {
  viewed_at: string;
  view_count: number;
}

export interface SuggestItem {
  kind: 'maker' | 'title' | 'tag' | string;
  text: string;
}

export interface IngestionRunSummary {
  id: string;
  source_id: string;
  mode: string;
  status: string;
  started_at: string;
  finished_at: string | null;
  fetched_count: number;
  inserted_count: number;
  updated_count: number;
  unchanged_count: number;
  failed_count: number;
  archived_count: number;
  error_summary: string | null;
}

export interface SourceIngestionStatus {
  source_id: string;
  display_name: string;
  enabled: boolean;
  object_count: number;
  archived_count: number;
  with_image_count: number;
  with_3d_count: number;
  total_media_count: number;
  broken_media_count: number;
  broken_media_pct: number;
  latest_run: IngestionRunSummary | null;
}

export interface SearchParams {
  q?: string;
  source?: string;
  object_type?: string;
  license?: string;
  public_domain?: boolean;
  has_3d?: boolean;
  year_min?: number | null;
  year_max?: number | null;
  maker?: string;
  tag?: string;
  color?: string;
  sort?: string;
  cursor?: string;
  limit?: number;
}

export interface TimelineEraBucket {
  slug: string;
  label: string;
  short_label: string;
  year_min: number;
  year_max: number;
  count: number;
  museum_count: number;
  bins?: number[];
}

export interface TimelineMuseumLane {
  source_id: string;
  source_name: string;
  total_count: number;
  items: ObjectSummary[];
}

export interface TimelineResponse {
  from: number;
  to: number;
  active_era: string | null;
  total_in_window: number;
  total_dated: number;
  eras: TimelineEraBucket[];
  museums: TimelineMuseumLane[];
  chronological: ObjectSummary[];
}

export interface TimelineParams {
  era?: string;
  from?: number;
  to?: number;
  source?: string;
  q?: string;
  public_domain?: boolean;
  has_3d?: boolean;
  per_museum?: number;
}

export interface ExhibitionSummary {
  slug: string;
  title: string;
  subtitle: string;
  curatorial_note: string;
  is_featured: boolean;
  object_count: number;
  museum_count: number;
  source_ids: string[];
  cover_items: ObjectSummary[];
}

export interface ExhibitionMuseumCount {
  source_id: string;
  source_name: string;
  count: number;
}

export interface ExhibitionDetail {
  slug: string;
  title: string;
  subtitle: string;
  curatorial_note: string;
  is_featured: boolean;
  museums: ExhibitionMuseumCount[];
  items: ObjectSummary[];
}

export interface CommunityGallery {
  id: string;
  name: string;
  slug: string;
  owner_name: string;
  item_count: number;
  preview_items: ObjectSummary[];
}

export interface ExhibitionsIndexResponse {
  featured_slug: string;
  exhibitions: ExhibitionSummary[];
  galleries: CommunityGallery[];
}

export interface PigmentSwatch {
  id: string;
  label: string;
  hex: string;
}

export const PIGMENT_SWATCHES: PigmentSwatch[] = [
  { id: 'red', label: 'Venetian Red', hex: '#9f2a2b' },
  { id: 'ochre', label: 'Burnt Ochre', hex: '#b45309' },
  { id: 'gold', label: 'Gilded Gold', hex: '#b5891d' },
  { id: 'green', label: 'Verdigris', hex: '#2f6f4e' },
  { id: 'teal', label: 'Mineral Teal', hex: '#0f766e' },
  { id: 'blue', label: 'Prussian Blue', hex: '#1e40af' },
  { id: 'indigo', label: 'Indigo', hex: '#4338ca' },
  { id: 'plum', label: 'Plum', hex: '#6b21a8' },
  { id: 'neutral', label: 'Stone & Ink', hex: '#78716c' },
];

export function pigmentLabel(id: string): string {
  return PIGMENT_SWATCHES.find((p) => p.id === id)?.label ?? id;
}

export function licenseLabel(license: string): string {
  switch (license) {
    case 'cc0': return 'CC0';
    case 'public_domain': return 'Public Domain';
    case 'cc_by': return 'CC BY';
    case 'cc_by_sa': return 'CC BY-SA';
    case 'cc_by_nc': return 'CC BY-NC';
    case 'restricted': return 'In Copyright';
    default: return 'Rights Unknown';
  }
}

export function museumName(id: string): string {
  switch (id) {
    case 'nasm': return 'National Air and Space Museum';
    case 'nmah': return 'National Museum of American History';
    case 'chndm': return 'Cooper Hewitt, Smithsonian Design Museum';
    case 'nmnh': return 'National Museum of Natural History';
    case 'met': return 'The Metropolitan Museum of Art';
    case 'mia': return 'Minneapolis Institute of Art';
    case 'aic': return 'Art Institute of Chicago';
    case 'cma': return 'Cleveland Museum of Art';
    case 'va': return 'Victoria and Albert Museum';
    case 'smg': return 'Science Museum Group';
    default: return id.toUpperCase();
  }
}
