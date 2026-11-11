<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Demandes de changement de contrat (Palier 1b)

Journal des ajustements du contrat IPC convenus entre les deux pistes, hors de la
table figée du `palier1b_spec.md`. Préfixe de l'auteur, une entrée par demande.

## Track A : nouvelle clé de réglage `ai.providers`

Contexte : la persistance de la liste des fournisseurs distants (tâche A1) passe par
une clé de réglages `ai.providers` (tableau JSON de `ProviderConfig`, défaut `[]`,
sans clé API). Elle est ajoutée au schéma Rust (`settings/schema.rs`), ce qui fait
que le test de contrat `tests/ipc_contract.rs::settings_keys_match_types_ts` exige la
même clé côté TypeScript.

Demande à Track B : ajouter la clé à l'interface `Settings` de `src/ipc/types.ts`,
parmi les autres `ai.*` :

```ts
'ai.providers': ProviderConfig[];   // Palier 1b : fournisseurs distants (sans clé API)
```

avec le type miroir :

```ts
export interface ProviderConfig {
  id: string; kind: ProviderKind; label: string; baseUrl: string;
  enabled: boolean; defaultModel: string | null;
}
```

Le mock et l'interface n'ont pas besoin d'écrire cette clé via `settings_set` (la
gestion passe par les commandes `provider_*`) ; il s'agit seulement de refléter le
schéma pour que `settings_keys_match_types_ts` reste vert à l'intégration.
