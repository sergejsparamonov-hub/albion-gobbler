# Builds zones.tsv (the route planner's map) from the game's own world file.
#
#   powershell -ExecutionPolicy Bypass -File tools\gen-zones.ps1 [-Out zones.tsv] [-GameDir <path to the game folder>]
#
# Reads GameData\cluster\world.bin (DES-CBC + gzip, the same key the game ships), keeps the open-world and city
# zones (4-digit ids), colours them blue / yellow / red / black from the zone type and writes one line per zone:
#   id <TAB> name <TAB> colour (B Y R K) <TAB> target:SIDE:x:y,target:SIDE:x:y,...
# SIDE is the map side of the exit (NW, NE, SE, SW) as the game's map shows it: x < 0 is NW, x > 0 is SE,
# y > 0 is NE, y < 0 is SW; the zone border the exit stands closest to decides.
# Run it again after a game update, then rebuild the program.
param(
    [string]$Out = (Join-Path (Split-Path $PSScriptRoot -Parent) 'zones.tsv'),
    [string]$GameDir = (Join-Path $env:LOCALAPPDATA 'AlbionOnline\game')
)
$ErrorActionPreference = 'Stop'
$inv = [Globalization.CultureInfo]::InvariantCulture
$file = Join-Path $GameDir 'Albion-Online_Data\StreamingAssets\GameData\cluster\world.bin'
if (-not (Test-Path $file)) { throw "world.bin not found: $file" }

$bytes = [IO.File]::ReadAllBytes($file)
$des = [Security.Cryptography.DES]::Create()
$des.Key = [byte[]](48, 239, 114, 71, 66, 242, 4, 50)
$des.IV = [byte[]](14, 166, 220, 137, 219, 237, 220, 79)
$des.Mode = 'CBC'
$plain = $des.CreateDecryptor().TransformFinalBlock($bytes, 0, $bytes.Length)
$gz = New-Object IO.Compression.GZipStream((New-Object IO.MemoryStream(, $plain)), [IO.Compression.CompressionMode]::Decompress)
$xml = New-Object Xml.XmlDocument
$xml.LoadXml((New-Object IO.StreamReader($gz)).ReadToEnd())

function Colour([string]$type) {
    if ($type -eq 'OPENPVP_YELLOW') { return 'Y' }
    if ($type -eq 'OPENPVP_RED') { return 'R' }
    if ($type -like 'OPENPVP_BLACK*') { return 'K' }
    if ($type -in 'SAFEAREA', 'STARTINGCITY', 'PLAYERCITY_SAFEAREA_01', 'PLAYERCITY_SAFEAREA_02', 'PLAYERCITY_BLACK') { return 'B' } # blue zones, royal cities, Brecilien
    if ($type -eq 'PLAYERCITY_BLACK_ROYAL') { return 'R' } # Caerleon
    return $null # tutorial and start areas, markets, banks, portal cities, rests, dungeons...
}

function Pair([string]$s) { $p = $s -split '\s+'; return @([double]::Parse($p[0], $inv), [double]::Parse($p[1], $inv)) }

# 1. zones of the open world and the cities
$zones = @{}
foreach ($c in $xml.SelectNodes('//cluster[@id]')) {
    if ($c.id -notmatch '^\d{4}$') { continue }
    $col = Colour $c.type
    if (-not $col) { continue }
    $zones[$c.id] = @{ node = $c; colour = $col }
}

# 1b. cave passages (PASSAGE_*): they join two zones and are walkable shortcuts, so they are route nodes too
foreach ($c in $xml.SelectNodes('//cluster[@id]')) {
    if ($c.id -match '^\d{4}$' -or $c.type -notlike 'PASSAGE_*') { continue }
    $targets = @{}
    foreach ($e in $c.SelectNodes('exits/exit')) {
        if ($e.targettype -eq 'Cluster' -and $e.targetid -match '@([^@]+)$' -and $zones.ContainsKey($Matches[1])) { $targets[$Matches[1]] = 1 }
    }
    if ($targets.Count -lt 2) { continue }
    $col = switch ($c.type) { 'PASSAGE_YELLOW' { 'Y' } 'PASSAGE_RED' { 'R' } 'PASSAGE_BLACK' { 'K' } default { 'B' } }
    $zones[$c.id] = @{ node = $c; colour = $col }
}

# 2. exits to other kept zones, with the side computed from the position on the zone border
function Fmt([double]$v) { [Math]::Round($v, 1).ToString('0.#', $inv) }
$exits = @{}   # zone id -> ordered hashtable: target id -> "SIDE:x:y"
$sideOf = @{}  # "from>to" -> side
foreach ($id in $zones.Keys) {
    $c = $zones[$id].node
    # exit positions are measured from the zone's local (0, 0); the zone size only scales the two axes
    $sz = Pair $c.size
    $hx = $sz[0] / 2; $hy = $sz[1] / 2
    $cx = 0; $cy = 0
    $list = [ordered]@{}
    foreach ($e in $c.SelectNodes('exits/exit')) {
        if ($e.targettype -ne 'Cluster' -or $e.targetid -notmatch '@([^@]+)$') { continue }
        $t = $Matches[1]
        if (-not $zones.ContainsKey($t) -or $t -eq $id -or $list.Contains($t)) { continue }
        $pp = Pair $e.pos
        $x = $pp[0] - $cx; $y = $pp[1] - $cy
        $rx = [Math]::Abs($x) / $hx; $ry = [Math]::Abs($y) / $hy
        if ($rx -ge $ry) { $side = if ($x -lt 0) { 'NW' } else { 'SE' } } else { $side = if ($y -gt 0) { 'NE' } else { 'SW' } }
        $list[$t] = "${side}:$(Fmt $pp[0]):$(Fmt $pp[1])"
        $sideOf["$id>$t"] = $side
    }
    $exits[$id] = $list
}
# the way into a cave passage is not listed in the zone's own exits: add it on the side opposite to the passage's way out
$opposite = @{ NW = 'SE'; SE = 'NW'; NE = 'SW'; SW = 'NE' }
$added = 0
foreach ($id in @($zones.Keys)) {
    if ($zones[$id].node.type -notlike 'PASSAGE_*') { continue }
    foreach ($t in @($exits[$id].Keys)) {
        if (-not $exits[$t].Contains($id)) {
            $exits[$t][$id] = "$($opposite[$sideOf["$id>$t"]]):0:0"   # position unknown: the planner uses the zone centre
            $added++
        }
    }
}
$lines = New-Object Collections.Generic.List[string]
$edges = @{}
$sideCount = @{ NW = 0; NE = 0; SE = 0; SW = 0 }
foreach ($id in ($zones.Keys | Sort-Object)) {
    $name = $zones[$id].node.displayname
    if (-not $name) { $name = $id }
    $parts = foreach ($t in $exits[$id].Keys) {
        $edges["$id>$t"] = 1
        $sideCount[($exits[$id][$t] -split ':')[0]]++
        "${t}:$($exits[$id][$t])"
    }
    $lines.Add("$id`t$name`t$($zones[$id].colour)`t$($parts -join ',')")
}
[IO.File]::WriteAllText($Out, (($lines -join "`n") + "`n"), (New-Object Text.UTF8Encoding($false)))
"Passage entrances added to zones: $added"

# 3. summary and checks
"Zones: $($zones.Count)  ->  $Out"
$zones.Values | Group-Object { $_.colour } | ForEach-Object { "  colour $($_.Name): $($_.Count)" }
"Exits: $($edges.Count)   sides: NW $($sideCount.NW)  NE $($sideCount.NE)  SE $($sideCount.SE)  SW $($sideCount.SW)"
$oneWay = $edges.Keys | Where-Object { $a, $b = $_ -split '>'; -not $edges.ContainsKey("$b>$a") }
"One-way exits: $(@($oneWay).Count)"
$oneWay | Select-Object -First 10 | ForEach-Object { "  $_" }
$alone = $zones.Keys | Where-Object { $id = $_; -not ($edges.Keys | Where-Object { $_.StartsWith("$id>") }) }
"Zones without exits: $(@($alone).Count)  $((@($alone) | Select-Object -First 12) -join ' ')"
