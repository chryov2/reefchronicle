import type { BucketItem, Passport, Taxon, TaxonProfile } from '@reefchronicle/shared-types';
import { call } from './client';

export const resolveTaxon = (name: string, aphiaId?: number | null, online = true) =>
	call<Taxon | null>('resolve_taxon', { name, aphiaId: aphiaId ?? null, online });
export const taxonProfile = (taxonId: string, online = true) =>
	call<TaxonProfile>('taxon_profile', { taxonId, online });
export const biologyForName = (name: string, aphiaId?: number | null, online = true) =>
	call<TaxonProfile | null>('biology_for_name', { name, aphiaId: aphiaId ?? null, online });
export const searchTaxa = (query: string) => call<Taxon[]>('search_taxa', { query });
export const listTaxa = () => call<Taxon[]>('list_taxa');

export const passport = (onlyAdded = false) => call<Passport>('passport', { onlyAdded });
export const bucketList = () => call<BucketItem[]>('bucket_list');
export const bucketAdd = (label: string, taxonId?: string | null) =>
	call<BucketItem>('bucket_add', { label, taxonId: taxonId ?? null });
export const bucketAchieve = (id: string, encounterId: string | null) =>
	call<BucketItem[]>('bucket_achieve', { id, encounterId });
export const bucketRemove = (id: string) => call<BucketItem[]>('bucket_remove', { id });
