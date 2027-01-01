import { Routes } from '@angular/router';
import { AttributionComponent } from './pages/attribution/attribution.component';
import { CollectionsComponent } from './pages/collections/collections.component';
import { HomeComponent } from './pages/home/home.component';
import { ObjectDetailComponent } from './pages/object-detail/object-detail.component';
import { SavedComponent } from './pages/saved/saved.component';
import { SharedCollectionComponent } from './pages/shared-collection/shared-collection.component';
import { SigninComponent } from './pages/signin/signin.component';
import { StatusComponent } from './pages/status/status.component';

export const routes: Routes = [
  { path: '', component: HomeComponent },
  { path: 'collections', component: CollectionsComponent },
  { path: 'collections/:id', component: ObjectDetailComponent },
  {
    path: 'timeline',
    loadComponent: () =>
      import('./pages/timeline/timeline.component').then((m) => m.TimelineComponent),
  },
  {
    path: 'exhibitions',
    loadComponent: () =>
      import('./pages/exhibitions/exhibitions.component').then((m) => m.ExhibitionsComponent),
  },
  {
    path: 'exhibitions/:slug',
    loadComponent: () =>
      import('./pages/exhibitions/exhibition-detail.component').then(
        (m) => m.ExhibitionDetailComponent
      ),
  },
  {
    path: 'galleries',
    loadComponent: () =>
      import('./pages/exhibitions/exhibitions.component').then((m) => m.ExhibitionsComponent),
    data: { initialTab: 'galleries' },
  },
  { path: 'saved', component: SavedComponent },
  { path: 'c/:slug', component: SharedCollectionComponent },
  { path: 'signin', component: SigninComponent },
  { path: 'status', component: StatusComponent },
  { path: 'attribution', component: AttributionComponent },
  { path: '**', redirectTo: '' },
];
