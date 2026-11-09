#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Compilation automatique de Cartouche (Git Bash sous Windows, Linux, macOS).
# Résume les étapes de docs/BUILD_WINDOWS.md : prérequis, npm ci, vérifications, tauri build.
#
#   scripts/build.sh              installeur NSIS (release)
#   scripts/build.sh --test       vérifications complètes, puis installeur
#   scripts/build.sh --mock       interface seule en mode simulé (sans Rust)
#   scripts/build.sh --help       toutes les options

set -euo pipefail

# --- Affichage -------------------------------------------------------------------------------------
if [[ -t 1 ]]; then
  B=$'\e[1m'; R=$'\e[31m'; G=$'\e[32m'; Y=$'\e[33m'; C=$'\e[36m'; N=$'\e[0m'
else
  B=''; R=''; G=''; Y=''; C=''; N=''
fi
step() { printf '\n%s==> %s%s\n' "$C$B" "$*" "$N"; }
ok()   { printf '%s  ✓ %s%s\n' "$G" "$*" "$N"; }
warn() { printf '%s  ! %s%s\n' "$Y" "$*" "$N" >&2; }
die()  { printf '%s  ✗ %s%s\n' "$R" "$*" "$N" >&2; exit 1; }

usage() {
  cat <<EOF
${B}Usage${N} : scripts/build.sh [options]

${B}Modes${N} (un seul, défaut : release)
  --release        Installeur release (NSIS par défaut)            [défaut]
  --debug          Build de débogage sans installeur (plus rapide, F12 actif)
  --dev            Lance l'application en développement (tauri dev)
  --mock           Build de l'interface en mode simulé, sans Rust (dist-mock/)
  --check          Vérifications seules, sans construire

${B}Options${N}
  --test           Lance les vérifications avant de construire
                   (tsc, ESLint, Vitest ; cargo fmt, clippy, test si Rust est présent)
  --all-bundles    Installeurs NSIS et MSI (MSI : télécharge WiX au premier build)
  --notices        Régénère THIRD_PARTY_NOTICES.md avant de construire
  --skip-install   Ne lance pas npm ci (même si package-lock.json a changé)
  -h, --help       Affiche cette aide

${B}Exemples${N}
  scripts/build.sh                      # installeur NSIS
  scripts/build.sh --test --notices     # installeur à diffuser
  scripts/build.sh --mock               # interface seule, sans Rust
EOF
}

# --- Arguments -------------------------------------------------------------------------------------
MODE=release TEST=0 BUNDLES=nsis NOTICES=0 INSTALL=1
for a in "$@"; do
  case "$a" in
    --release) MODE=release ;;
    --debug)   MODE=debug ;;
    --dev)     MODE=dev ;;
    --mock)    MODE=mock ;;
    --check)   MODE=check; TEST=1 ;;
    --test)    TEST=1 ;;
    --all-bundles) BUNDLES=all ;;
    --notices) NOTICES=1 ;;
    --skip-install) INSTALL=0 ;;
    -h|--help) usage; exit 0 ;;
    *) usage >&2; die "Option inconnue : $a" ;;
  esac
done

# Racine du dépôt, quel que soit le dossier d'appel.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
START=$SECONDS

case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) OS=windows ;;
  Darwin) OS=macos ;;
  *) OS=linux ;;
esac

NEED_RUST=1
[[ $MODE == mock || $MODE == check ]] && NEED_RUST=0

# --- Prérequis -------------------------------------------------------------------------------------
step "Prérequis ($OS, mode $MODE)"

command -v node >/dev/null || die "Node.js introuvable : installer Node 22 LTS (docs/BUILD_WINDOWS.md §1.3)."
command -v npm  >/dev/null || die "npm introuvable."
NODE_V="$(node -p 'process.versions.node')"
NODE_MAJOR="${NODE_V%%.*}"
if (( NODE_MAJOR < 22 )); then
  die "Node $NODE_V trop ancien : Node 22 ou plus requis."
elif (( NODE_MAJOR != 22 && NODE_MAJOR != 24 && NODE_MAJOR < 26 )); then
  warn "Node $NODE_V : versions prévues 22 ou 24 LTS (la CI utilise 22)."
else
  ok "Node $NODE_V"
fi

# Cargo installé par rustup mais absent du PATH de ce shell : on l'ajoute.
if ! command -v cargo >/dev/null && [[ -x "$HOME/.cargo/bin/cargo" || -x "$HOME/.cargo/bin/cargo.exe" ]]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi
HAVE_RUST=0
if command -v cargo >/dev/null; then
  HAVE_RUST=1
  ok "$(cargo --version) (version imposée par rust-toolchain.toml)"
elif (( NEED_RUST )); then
  die "Rust introuvable : installer rustup (https://rustup.rs, chaîne MSVC sous Windows), ou utiliser --mock pour l'interface seule."
else
  warn "Rust absent : sans effet en mode --$MODE (vérifications Rust ignorées)."
fi

if [[ $OS == windows ]] && (( NEED_RUST )); then
  VSWHERE="/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe"
  if [[ -x "$VSWHERE" ]] && [[ -n "$("$VSWHERE" -latest -products '*' \
        -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>/dev/null)" ]]; then
    ok "Outils C++ MSVC"
  else
    warn "Outils C++ MSVC non détectés : installer Visual Studio Build Tools, charge « Développement Desktop en C++ » (§1.1)."
  fi
fi

case "$ROOT" in
  *OneDrive*) (( NEED_RUST )) && warn "Dépôt dans OneDrive : target/ contiendra des dizaines de milliers de fichiers synchronisés. Préférer un dossier hors OneDrive, ou exporter CARGO_TARGET_DIR vers un dossier local." ;;
esac

# --- Dépendances JavaScript ------------------------------------------------------------------------
# npm ci seulement si node_modules manque ou est plus ancien que package-lock.json.
if (( INSTALL )); then
  if [[ ! -f node_modules/.package-lock.json || package-lock.json -nt node_modules/.package-lock.json ]]; then
    step "Dépendances JavaScript (npm ci)"
    npm ci --no-audit --no-fund
    ok "node_modules à jour"
  else
    step "Dépendances JavaScript"
    ok "node_modules déjà à jour (npm ci ignoré)"
  fi
else
  [[ -d node_modules ]] || die "--skip-install mais node_modules absent."
fi

# --- Vérifications ---------------------------------------------------------------------------------
if (( TEST )); then
  step "Vérifications frontend"
  # Une commande par ligne : `set -e` ignore l'échec du membre gauche d'un `&&`.
  npx tsc --noEmit;             ok "TypeScript"
  npm run --silent lint;        ok "ESLint"
  npx vitest run;               ok "Vitest"

  if (( HAVE_RUST )); then
    step "Vérifications Rust"
    cargo fmt --all --check;    ok "cargo fmt"
    cargo clippy --workspace --all-targets -- -D warnings; ok "cargo clippy"
    cargo test --workspace;     ok "cargo test"
  else
    warn "Rust absent : vérifications Rust ignorées."
  fi
fi

if (( NOTICES )); then
  step "Avis de licence"
  (( HAVE_RUST )) || die "--notices nécessite cargo (cargo metadata)."
  npm run --silent notices
  ok "THIRD_PARTY_NOTICES.md régénéré"
fi

# --- Construction ----------------------------------------------------------------------------------
case "$MODE" in
  check)
    ;;
  mock)
    step "Build du mode simulé"
    npm run build:mock
    ok "Sortie : dist-mock/  (aperçu : npm run preview:mock, puis http://localhost:4173)"
    ;;
  dev)
    step "Application en développement (Ctrl+C pour arrêter)"
    exec npm run tauri dev
    ;;
  debug)
    step "Build de débogage"
    npm run tauri build -- --debug --no-bundle
    EXE="target/debug/cartouche"; [[ $OS == windows ]] && EXE+=".exe"
    ok "Exécutable : ${CARGO_TARGET_DIR:-target}/debug/$(basename "$EXE")"
    ;;
  release)
    step "Build release (frontend, cœur Rust en LTO, installeur) : 5 à 15 minutes"
    if [[ $BUNDLES == all ]]; then
      npm run tauri build
    elif [[ $OS == windows ]]; then
      npm run tauri build -- --bundles nsis
    else
      npm run tauri build   # cibles natives de la plateforme
    fi
    OUT="${CARGO_TARGET_DIR:-target}/release/bundle"
    ok "Installeurs dans $OUT :"
    find "$OUT" -maxdepth 2 -type f \( -name '*.exe' -o -name '*.msi' -o -name '*.deb' -o -name '*.AppImage' -o -name '*.dmg' -o -name '*.rpm' \) \
      -exec ls -lh {} \; 2>/dev/null | awk '{print "    " $5 "  " $NF}'
    ;;
esac

T=$((SECONDS - START))
printf '\n%sTerminé en %dmin %02ds.%s\n' "$G$B" $((T / 60)) $((T % 60)) "$N"
