import { Routes } from '@angular/router';
import { CollectionsComponent } from './pages/collections/collections.component';
import { HomeComponent } from './pages/home/home.component';
import { ObjectDetailComponent } from './pages/object-detail/object-detail.component';
import { StatusComponent } from './pages/status/status.component';

export const routes: Routes = [
  { path: '', component: HomeComponent },
  { path: 'collections', component: CollectionsComponent },
  { path: 'collections/:id', component: ObjectDetailComponent },
  { path: 'status', component: StatusComponent },
  { path: '**', redirectTo: '' },
];
