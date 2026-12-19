import type {
	Contribution,
	DiveSite,
	EntityHistory,
	MatchProposal,
	MonitoringPlot,
	Observation,
	Project,
	ProjectImpact,
	ReefEntity,
	Survey
} from '@reefchronicle/shared-types';
import { call } from './client';

// Projects
export const listProjects = () => call<Project[]>('list_projects');
export const getProject = (id: string) => call<Project>('get_project', { id });
export const createProject = (project: Partial<Project>) =>
	call<Project>('create_project', { project });
export const updateProject = (id: string, patch: Partial<Project>) =>
	call<Project>('update_project', { id, patch });
export const deleteProject = (id: string) => call<void>('delete_project', { id });
export const projectImpact = (id: string) => call<ProjectImpact>('project_impact', { id });

// Sites
export const listSites = () => call<DiveSite[]>('list_sites');
export const createSite = (site: Partial<DiveSite>) => call<DiveSite>('create_site', { site });
export const updateSite = (id: string, patch: Partial<DiveSite>) =>
	call<DiveSite>('update_site', { id, patch });
export const deleteSite = (id: string) => call<void>('delete_site', { id });

// Plots and surveys
export const listPlots = (opts: { projectId?: string; siteId?: string } = {}) =>
	call<MonitoringPlot[]>('list_plots', {
		projectId: opts.projectId ?? null,
		siteId: opts.siteId ?? null
	});
export const createPlot = (projectId: string, plot: Partial<MonitoringPlot>) =>
	call<MonitoringPlot>('create_plot', { projectId, plot });
export const updatePlot = (id: string, patch: Partial<MonitoringPlot>) =>
	call<MonitoringPlot>('update_plot', { id, patch });
export const deletePlot = (id: string) => call<void>('delete_plot', { id });
export const listSurveys = (opts: { projectId?: string; diveId?: string } = {}) =>
	call<Survey[]>('list_surveys', {
		projectId: opts.projectId ?? null,
		diveId: opts.diveId ?? null
	});
export const createSurvey = (survey: Partial<Survey>) => call<Survey>('create_survey', { survey });
export const updateSurvey = (id: string, patch: Partial<Survey>) =>
	call<Survey>('update_survey', { id, patch });

// Entities
export const listReefEntities = (opts: { projectId?: string; plotId?: string } = {}) =>
	call<ReefEntity[]>('list_reef_entities', {
		projectId: opts.projectId ?? null,
		plotId: opts.plotId ?? null
	});
export const getReefEntity = (id: string) => call<ReefEntity>('get_reef_entity', { id });
export const createReefEntity = (projectId: string, entity: Partial<ReefEntity>) =>
	call<ReefEntity>('create_reef_entity', { projectId, entity });
export const updateReefEntity = (id: string, patch: Partial<ReefEntity>) =>
	call<ReefEntity>('update_reef_entity', { id, patch });
export const reefEntityHistory = (id: string) => call<EntityHistory>('reef_entity_history', { id });

// Observations and matching
export const observeEncounter = (request: {
	encounter_id: string;
	project_id: string;
	plot_id?: string | null;
	survey_id?: string | null;
	depth_m?: number | null;
	condition?: unknown;
	coverage_note?: string | null;
	notes?: string | null;
	landmarks?: string[];
}) => call<Observation>('observe_encounter', { request });
export const observationForEncounter = (encounterId: string) =>
	call<Observation | null>('observation_for_encounter', { encounterId });
export const updateObservation = (id: string, patch: Partial<Observation>) =>
	call<Observation>('update_observation', { id, patch });
export const deleteObservation = (id: string) => call<void>('delete_observation', { id });
export const listObservations = (
	opts: { entityId?: string; plotId?: string; diveId?: string } = {}
) =>
	call<Observation[]>('list_observations', {
		entityId: opts.entityId ?? null,
		plotId: opts.plotId ?? null,
		diveId: opts.diveId ?? null
	});
export const findMatches = (observationId: string) =>
	call<string>('find_matches', { observationId });
export const matchProposals = (observationId: string) =>
	call<MatchProposal[]>('match_proposals', { observationId });
export const unverifiedMatchProposals = () => call<MatchProposal[]>('unverified_match_proposals');
export const decideMatch = (request: {
	observation_id: string;
	decision: 'confirm' | 'reject' | 'create_new' | 'leave_unverified';
	proposal_id?: string;
	entity?: Partial<ReefEntity>;
	note?: string;
	reviewer_role?: string;
}) => call<Observation>('decide_match', { request });

// Contributions
export const offerContributions = (diveId: string) =>
	call<Contribution[]>('offer_contributions', { diveId });
export const listContributions = (diveId?: string) =>
	call<Contribution[]>('list_contributions', { diveId: diveId ?? null });
export const respondToContribution = (id: string, accept: boolean, note?: string) =>
	call<Contribution>('respond_to_contribution', { id, accept, note: note ?? null });
