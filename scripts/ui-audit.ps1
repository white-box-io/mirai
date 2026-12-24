# UI audit: counts literal text sizes, literal corner radii and colour literals per crate, so each round of the
# UI consistency pass can show the numbers going down. Reads only; changes nothing.
#
#   powershell -NoProfile -File scripts/ui-audit.ps1            # counts per crate
#   powershell -NoProfile -File scripts/ui-audit.ps1 -List mmwm # every hit in one crate, file:line

param([string]$List = '')

$root = Split-Path -Parent $PSScriptRoot
$crates = Join-Path $root 'crates'
$checks = [ordered]@{
    'text px'    = '\.text_size\(px\(\d+\.?\d*\)\)'
    'rounded px' = '\.rounded\(px\(\d+\.?\d*\)\)'
    'colour'     = '\b(rgb|rgba|hsla)\(0x[0-9a-fA-F]+|\bhsla\(\d'
}

if ($List -ne '') {
    foreach ($name in $checks.Keys) {
        "== $name"
        & rg -n --no-heading -g '*.rs' -g '!**/tests/**' $checks[$name] (Join-Path $crates $List)
    }
    return
}

$rows = foreach ($crate in Get-ChildItem $crates -Directory) {
    $row = [ordered]@{ crate = $crate.Name }
    $total = 0
    foreach ($name in $checks.Keys) {
        $count = (& rg -c --no-filename -g '*.rs' $checks[$name] $crate.FullName | Measure-Object -Sum).Sum
        if (-not $count) { $count = 0 }
        $row[$name] = [int]$count
        $total += $count
    }
    $row['total'] = $total
    if ($total -gt 0) { [pscustomobject]$row }
}
$rows | Sort-Object total -Descending | Format-Table -AutoSize
$sums = [ordered]@{}
foreach ($name in $checks.Keys) { $sums[$name] = ($rows | Measure-Object -Property $name -Sum).Sum }
"Total: " + (($sums.GetEnumerator() | ForEach-Object { "$($_.Key) $($_.Value)" }) -join ', ')
