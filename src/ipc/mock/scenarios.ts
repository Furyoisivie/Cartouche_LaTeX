// SPDX-License-Identifier: GPL-3.0-or-later
// Scénarios nommés du backend simulé, sélectionnés par `?scenario=` (plusieurs séparés par des virgules).
//   compileSuccess (défaut), compileFailure, noTex, ollamaOffline, agentWrites, miktexInstall,
//   firstRun (onboarding), welcome (aucun projet), untrusted (bandeau de confiance), noModel, compileStalled.
//   providerUnreachable : provider_models distant échoue (hôte injoignable).
//   providerNoModels : provider_models distant répond sans aucun modèle.

export type ScenarioName =
  | 'compileSuccess' | 'compileFailure' | 'noTex' | 'ollamaOffline' | 'agentWrites' | 'miktexInstall'
  | 'firstRun' | 'welcome' | 'untrusted' | 'noModel' | 'compileStalled' | 'ollamaNotInstalled'
  | 'providerUnreachable' | 'providerNoModels';

export interface Scenario {
  names: Set<ScenarioName>;
  has(n: ScenarioName): boolean;
  /** Accélère les délais simulés (tests unitaires). */
  speed: number;
}

export function readScenario(search = typeof location !== 'undefined' ? location.search : ''): Scenario {
  const params = new URLSearchParams(search);
  const raw = params.get('scenario') ?? 'compileSuccess';
  const names = new Set(raw.split(',').map((s) => s.trim()).filter(Boolean) as ScenarioName[]);
  const speed = Number(params.get('mockSpeed') ?? '1') || 1;
  return { names, has: (n) => names.has(n), speed };
}
