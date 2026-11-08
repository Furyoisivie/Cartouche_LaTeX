# SPDX-License-Identifier: GPL-3.0-or-later
# Génère les références SyncTeX (queries.json) d'une fixture avec le binaire `synctex` de TeX Live.
# Usage : pwsh scripts/gen-synctex-refs.ps1 -Case crates/synctex/tests/fixtures/<cas>
# Prérequis : TeX Live 2026 (pdflatex, synctex) dans le PATH.
param([Parameter(Mandatory = $true)][string]$Case, [string]$Engine = "pdflatex")
$ErrorActionPreference = "Stop"
Push-Location $Case
try {
  & $Engine -synctex=1 -interaction=nonstopmode -file-line-error main.tex | Out-Null
  & $Engine -synctex=1 -interaction=nonstopmode -file-line-error main.tex | Out-Null
  $base = (Get-Location).Path -replace '\\', '/'
  $forward = @(); $inverse = @()
  $texFiles = Get-ChildItem -Recurse -Filter *.tex | ForEach-Object { $_.FullName.Substring($base.Length + 1) -replace '\\', '/' }
  foreach ($rel in $texFiles) {
    $lines = (Get-Content $rel).Count
    for ($l = 1; $l -le $lines; $l++) {
      $out = & synctex view -i "${l}:0:$rel" -o main.pdf 2>$null
      $rects = @(); $page = $null; $cur = @{}
      foreach ($o in $out) {
        if ($o -match '^Page:(\d+)') { $cur = @{ page = [int]$Matches[1] } }
        elseif ($o -match '^h:([\d.\-]+)') { $cur.h = [double]$Matches[1] }
        elseif ($o -match '^v:([\d.\-]+)') { $cur.v = [double]$Matches[1] }
        elseif ($o -match '^W:([\d.\-]+)') { $cur.W = [double]$Matches[1] }
        elseif ($o -match '^H:([\d.\-]+)') {
          $cur.H = [double]$Matches[1]
          # synctex view : (h, v) = coin inférieur gauche, repère en haut à gauche, unités bp.
          $rects += @{ page = $cur.page; x = $cur.h; y = $cur.v - $cur.H; width = $cur.W; height = $cur.H }
          if (-not $page) { $page = $cur.page }
        }
      }
      if ($rects.Count -gt 0) {
        $forward += @{ file = $rel; line = $l; expectedPage = $page; expectedRects = $rects }
        $r = $rects[0]
        $x = $r.x + $r.width * 0.37; $y = $r.y + $r.height * 0.5
        $edit = & synctex edit -o "$($r.page):${x}:${y}:main.pdf" 2>$null
        $inp = ($edit | Where-Object { $_ -match '^Input:' } | Select-Object -First 1) -replace '^Input:', ''
        $ln = ($edit | Where-Object { $_ -match '^Line:' } | Select-Object -First 1) -replace '^Line:', ''
        if ($inp) {
          $inverse += @{ page = $r.page; x = $x; y = $y; expectedFile = ((Resolve-Path $inp).Path.Substring($base.Length + 1) -replace '\\', '/'); expectedLine = [int]$ln }
        }
      }
    }
  }
  @{ basePath = $base; caseInsensitive = $true; forward = $forward; inverse = $inverse } | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 queries.json
  Copy-Item .build/main.synctex.gz . -ErrorAction SilentlyContinue
} finally { Pop-Location }
