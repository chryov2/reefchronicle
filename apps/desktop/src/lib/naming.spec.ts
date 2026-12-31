import { describe, expect, it } from 'vitest';
import type { Identification, Taxon } from '@reefchronicle/shared-types';
import { alternativeChoices, choiceFromTaxon, displayName, exactTaxon } from './naming';

const turtle = {
	aphia_id: 137206,
	scientific_name: 'Chelonia mydas',
	rank: 'Species',
	family: 'Cheloniidae',
	genus: 'Chelonia',
	species: 'Chelonia mydas',
	common_names: [
		{ name: 'tortue verte', language: 'fra', source: 'test' },
		{ name: 'green sea turtle', language: 'eng', source: 'test' }
	]
} as Taxon;

describe('displayName', () => {
	it('uses the same wording as the worker', () => {
		expect(displayName('Chelonia mydas', 'species')).toBe('Chelonia mydas');
		expect(displayName('Acropora', 'genus')).toBe('Acropora sp.');
		expect(displayName('Teleostei', 'class')).toBe('Teleostei (class)');
	});

	it('does not add the wording twice', () => {
		expect(displayName('Acropora sp.', 'genus')).toBe('Acropora sp.');
		expect(displayName('Teleostei (class)', 'class')).toBe('Teleostei (class)');
	});
});

describe('choiceFromTaxon', () => {
	it('keeps the species id, the ranks and the English name', () => {
		const c = choiceFromTaxon(turtle);
		expect(c).toMatchObject({
			display_name: 'Chelonia mydas',
			rank: 'species',
			common_name: 'green sea turtle',
			aphia_id: 137206
		});
		expect(c.ranks?.genus?.name).toBe('Chelonia');
	});
});

describe('alternativeChoices', () => {
	it('drops the current name and repeats', () => {
		const ident = {
			display_name: 'Chelonia mydas',
			alternatives: [
				{ scientific_name: 'Chelonia mydas', rank: 'species' },
				{ scientific_name: 'Caretta caretta', rank: 'species', aphia_id: 137205 },
				{ scientific_name: 'caretta caretta', rank: 'species' },
				{ rank: 'species' },
				{ scientific_name: 'Acropora', rank: 'genus' }
			]
		} as Identification;
		expect(alternativeChoices(ident).map((c) => c.display_name)).toEqual([
			'Caretta caretta',
			'Acropora sp.'
		]);
		expect(alternativeChoices(ident)[0]?.aphia_id).toBe(137205);
		expect(alternativeChoices(null)).toEqual([]);
	});
});

describe('exactTaxon', () => {
	it('matches whole names only', () => {
		expect(exactTaxon('chelonia MYDAS', [turtle])).toBe(turtle);
		expect(exactTaxon('Chelonia', [turtle])).toBeUndefined();
	});
});
