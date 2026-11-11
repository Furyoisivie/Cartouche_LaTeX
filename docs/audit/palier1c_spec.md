<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Palier 1c : assistant de connexion fournisseur (OAuth-like, sans vrai OAuth)

Suite du Palier 1b. But : rendre la connexion à OpenAI et Anthropic aussi
simple que « bouton Connecter → page web du fournisseur → coller la clé → c'est
connecté », sans exposer la logique de création de clé brute à l'utilisateur.

## Contexte

Ni OpenAI ni Anthropic n'exposent de flux OAuth public pour qu'une application
tierce obtienne un token d'API avec le compte de l'utilisateur. Claude Code
utilise un flux « Sign in with Claude » réservé aux clients approuvés par
Anthropic. Pour Cartouche, le chemin réaliste immédiat est donc une
expérience utilisateur qui **ressemble à un OAuth** mais passe par une clé
API créée par l'utilisateur dans son tableau de bord fournisseur.

## Portée

Ajoutés :
- Un parcours « Connecter OpenAI » et « Connecter Anthropic » dans les
  **Réglages → Fournisseurs d'IA**, en haut de la section.
- Le même parcours accessible depuis l'**étape « IA locale » de l'onboarding**
  (renommée « IA » pour couvrir local + distant).

Non modifiés :
- Contrat IPC (5 commandes `provider_*` suffisent).
- Fournisseurs OpenAI-compatible auto-hébergés (LM Studio, llama.cpp,
  vLLM...). Ils gardent la saisie manuelle à travers le formulaire existant,
  parce qu'il n'y a pas de dashboard tiers à ouvrir.

## Parcours utilisateur

État initial : ni OpenAI ni Anthropic connectés.

1. Dans Réglages → Fournisseurs d'IA, en haut : deux grandes cartes
   « OpenAI » et « Anthropic ».
   - État « non connecté » : un bouton **« Connecter OpenAI »**, un lien
     secondaire **« Je n'ai pas de compte »** (ouvre la page d'inscription),
     une mention du modèle par défaut suggéré.
   - État « connecté » : un badge « ✓ Compte OpenAI associé », les modèles
     par défaut, un bouton **« Déconnecter »**, un bouton **« Revérifier »**
     (relance `provider_models`).

2. Clic sur « Connecter OpenAI » :
   - Ouvre `https://platform.openai.com/api-keys` dans le navigateur par
     défaut (via `tauri-plugin-opener`).
   - Affiche un dialogue modal dans l'app :
     - Titre : « Coller la clé OpenAI ».
     - Texte guidé : « 1. Dans la page qui vient de s'ouvrir, clique sur
       "Create new secret key" et nomme-la "Cartouche". 2. Copie la clé
       affichée (elle n'est visible qu'une fois). 3. Colle-la ici. »
     - Champ `type="password"`, autocomplete off.
     - Bouton **« Tester et connecter »** / **« Annuler »**.
   - Clic sur « Tester et connecter » :
     - Pose la clé (`provider_upsert` + `provider_set_key`).
     - Teste immédiatement (`provider_models`). En cas d'échec, retire le
       fournisseur (clé déjà effacée), garde le dialogue ouvert avec le
       message d'erreur.
     - En cas de succès : ferme le dialogue, affiche notification succès et
       la carte passe en état « connecté ».

3. Clic sur « Déconnecter » :
   - Demande confirmation (comme pour la suppression existante).
   - Appelle `provider_remove`, qui efface la clé du Credential Manager et
     retire le fournisseur de `ai.providers`.

4. Modèles par défaut suggérés (purement informatifs, l'utilisateur garde
   le contrôle via le formulaire existant s'il veut changer) :
   - OpenAI : `gpt-4o-mini`.
   - Anthropic : `claude-haiku-4-5`.

## Identifiants réservés

Les parcours rapides utilisent deux ids fixes pour éviter les doublons :
- `openai` → OpenAI officiel (`api.openai.com`).
- `anthropic` → Anthropic officiel (`api.anthropic.com`).

Le formulaire manuel reste disponible pour tout autre id. Si un fournisseur
porte déjà l'id `openai` ou `anthropic` avec une url différente, l'assistant
propose soit de remplacer, soit d'annuler (il n'écrase pas silencieusement).

## Compatibilité contrat IPC

Aucune nouvelle commande. Le parcours utilise exclusivement :
- `provider_upsert` : pose de la configuration.
- `provider_set_key` : pose de la clé.
- `provider_models` : test immédiat (sert aussi à « Revérifier »).
- `provider_remove` : déconnexion.
- `provider_list` : lecture de l'état (haskey, enabled).

Le plugin Tauri `opener` (déjà présent dans le projet) ouvre les URLs des
dashboards. Les URLs utilisées sont whiteliste `http(s)` dans la capability.

## Garde-fou d'egress

Le test automatique au moment de « Tester et connecter » est un appel distant
explicite déclenché par l'utilisateur, donc conforme au garde-fou existant
(aucun appel sans action explicite).

## Textes français

- Boutons : « Connecter OpenAI », « Connecter Anthropic », « Déconnecter »,
  « Revérifier », « Tester et connecter », « Annuler ».
- Badges : « ✓ Compte OpenAI associé », « ✓ Compte Anthropic associé ».
- Erreurs : reprises de `IpcError.message` (déjà en français côté Rust).

## Tests

- Vitest : composant `ProvidersSection` avec mock de `openLink` et des
  commandes `provider_*`. Scénarios : connect OK, connect KO (clé invalide),
  déconnecter, revérifier.
- `ipc_contract` : inchangé (aucune nouvelle commande).
- Essai réel : dérouler dans `npm run tauri dev` avec de vraies clés. Noter
  dans `palier1c_rapport.md`.

## Suite

Une fois 1c clos, on reprend la validation P1-3/P1-4 (chat réel contre
OpenAI/Anthropic) directement via l'UI de l'assistant, sans variables
d'environnement à positionner.
