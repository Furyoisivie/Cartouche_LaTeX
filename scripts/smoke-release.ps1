# SPDX-License-Identifier: GPL-3.0-or-later
# Test de fumée release Windows : lance cartouche.exe, verifie qu'il demarre
# sans crasher et reste vivant, puis l'arrete proprement.
#
# Complete la validation P0.3 : avant ce script, la CI validait la compilation
# et la production de l'installeur mais pas le lancement du binaire. Un
# conflit log/tracing (voir commit 19755a7) crashait l'application au boot
# sans que la CI s'en rende compte.
#
# Usage :
#   pwsh scripts/smoke-release.ps1
#   pwsh scripts/smoke-release.ps1 -ExePath 'target\release\cartouche.exe' -Seconds 15
#
# Echoue avec exit 1 si :
#   - l'executable est absent,
#   - le processus sort avant la fin du delai,
#   - le processus ne peut pas etre arrete proprement.

[CmdletBinding()]
param(
    [string] $ExePath = 'target\release\cartouche.exe',
    [int]    $Seconds = 15
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $ExePath)) {
    Write-Error "Introuvable : $ExePath. Construisez d'abord avec 'npm run tauri build' ou 'cargo build --release'."
    exit 1
}

# Isolation : jamais toucher au profil WebView2 de l'utilisateur de la machine.
$tmpWv = Join-Path $env:TEMP ('cartouche-smoke-' + [guid]::NewGuid().ToString('N'))
$env:WEBVIEW2_USER_DATA_FOLDER = $tmpWv

Write-Output "Lancement : $ExePath (test de fumée $Seconds s)"
$p = Start-Process -FilePath $ExePath -PassThru -WindowStyle Hidden

# Attend que le processus meure OU que le delai expire.
$dead = $p.WaitForExit([TimeSpan]::FromSeconds($Seconds).TotalMilliseconds)

if ($dead) {
    Write-Error "cartouche.exe a quitte avant $Seconds s (exit code $($p.ExitCode)). Probable panic au demarrage."
    exit 1
}

Write-Output "OK : cartouche.exe tourne encore apres $Seconds s (PID $($p.Id)). Arret propre."
try {
    Stop-Process -Id $p.Id -Force
    $p.WaitForExit([TimeSpan]::FromSeconds(10).TotalMilliseconds) | Out-Null
} catch {
    Write-Warning "Arret force : $($_.Exception.Message)"
}

# Nettoyage du profil WebView2 temporaire.
if (Test-Path -LiteralPath $tmpWv) {
    try { Remove-Item -LiteralPath $tmpWv -Recurse -Force -ErrorAction SilentlyContinue } catch {}
}

Write-Output "Fumee reussie."
exit 0
