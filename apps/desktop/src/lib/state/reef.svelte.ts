import type {
	DiveSite,
	MonitoringPlot,
	Project,
	ReefEntity,
	Survey
} from '@reefchronicle/shared-types';
import * as api from '$lib/api/reef';
import { onEvent } from '$lib/api/client';

/** Reference data for the conservation hierarchy, shared by pickers and pages. */
class ReefStore {
	projects = $state<Project[]>([]);
	sites = $state<DiveSite[]>([]);
	plots = $state<MonitoringPlot[]>([]);
	surveys = $state<Survey[]>([]);
	entities = $state<ReefEntity[]>([]);
	loaded = $state(false);
	/** Bumped on `reef:update` events so panels can refetch proposals. */
	revision = $state(0);
	#unlisten: (() => void) | null = null;

	start() {
		if (this.#unlisten) return;
		this.#unlisten = onEvent<{ observation_id?: string }>('reef:update', () => {
			this.revision++;
			void this.refreshEntities();
		});
		void this.refresh();
	}

	stop() {
		this.#unlisten?.();
		this.#unlisten = null;
	}

	async refresh() {
		const [projects, sites, plots, surveys, entities] = await Promise.all([
			api.listProjects(),
			api.listSites(),
			api.listPlots(),
			api.listSurveys(),
			api.listReefEntities()
		]);
		this.projects = projects;
		this.sites = sites;
		this.plots = plots;
		this.surveys = surveys;
		this.entities = entities;
		this.loaded = true;
	}

	async refreshEntities() {
		this.entities = await api.listReefEntities();
	}

	project(id: string | null | undefined) {
		return this.projects.find((p) => p.id === id);
	}
	site(id: string | null | undefined) {
		return this.sites.find((s) => s.id === id);
	}
	plot(id: string | null | undefined) {
		return this.plots.find((p) => p.id === id);
	}
	entity(id: string | null | undefined) {
		return this.entities.find((e) => e.id === id);
	}
	plotsFor(projectId: string) {
		return this.plots.filter((p) => p.project_id === projectId);
	}
	surveysFor(projectId: string, plotId?: string | null) {
		return this.surveys.filter(
			(s) => s.project_id === projectId && (!plotId || s.plot_id === plotId)
		);
	}
	entitiesFor(projectId: string) {
		return this.entities.filter((e) => e.project_id === projectId);
	}

	upsertProject(p: Project) {
		const i = this.projects.findIndex((x) => x.id === p.id);
		if (i === -1) this.projects = [...this.projects, p];
		else this.projects[i] = p;
	}
	upsertSite(s: DiveSite) {
		const i = this.sites.findIndex((x) => x.id === s.id);
		if (i === -1) this.sites = [...this.sites, s];
		else this.sites[i] = s;
	}
	upsertPlot(p: MonitoringPlot) {
		const i = this.plots.findIndex((x) => x.id === p.id);
		if (i === -1) this.plots = [...this.plots, p];
		else this.plots[i] = p;
	}
	upsertSurvey(s: Survey) {
		const i = this.surveys.findIndex((x) => x.id === s.id);
		if (i === -1) this.surveys = [s, ...this.surveys];
		else this.surveys[i] = s;
	}
	upsertEntity(e: ReefEntity) {
		const i = this.entities.findIndex((x) => x.id === e.id);
		if (i === -1) this.entities = [...this.entities, e];
		else this.entities[i] = e;
	}
}

export const reef = new ReefStore();

export function mapsUrl(lat: number, lon: number): string {
	return `https://www.openstreetmap.org/?mlat=${lat}&mlon=${lon}#map=15/${lat}/${lon}`;
}

export function formatCoords(lat: number | null, lon: number | null, approximate = false): string {
	if (lat == null || lon == null) return 'No coordinates';
	const digits = approximate ? 2 : 5;
	return `${lat.toFixed(digits)}, ${lon.toFixed(digits)}${approximate ? ' (approx.)' : ''}`;
}
