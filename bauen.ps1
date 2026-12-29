# Baut alles fuer eine Veroeffentlichung nach dist\
$ErrorActionPreference = 'Stop'
$wurzel = $PSScriptRoot
$dist = Join-Path $wurzel 'dist'
$repo = 'https://github.com/HndrkDrs/thunderbird-telefon'
New-Item -ItemType Directory -Force $dist | Out-Null

# Die Erweiterung erkennt an der Fassung, ob das Hilfsprogramm veraltet ist.
$manifest = Get-Content (Join-Path $wurzel 'erweiterung\manifest.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$fassung = $manifest.version
$cargo = [regex]::Match((Get-Content (Join-Path $wurzel 'helfer\Cargo.toml') -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
$npm = (Get-Content (Join-Path $wurzel 'package.json') -Raw -Encoding UTF8 | ConvertFrom-Json).version
if ($cargo -ne $fassung -or $npm -ne $fassung) { throw "Fassungen verschieden: Erweiterung $fassung, Hilfsprogramm $cargo, package.json $npm" }

cargo build --release --locked --manifest-path (Join-Path $wurzel 'helfer\Cargo.toml')
if ($LASTEXITCODE -ne 0) { throw 'Das Hilfsprogramm liess sich nicht bauen.' }
$exe = Join-Path $dist 'telefon-helfer.exe'
$lizenzen = Join-Path $dist 'LIZENZEN-DRITTER.txt'
Copy-Item (Join-Path $wurzel 'helfer\target\release\telefon-helfer.exe') $exe -Force
Copy-Item (Join-Path $wurzel 'helfer\telefon.ico') $dist -Force
node (Join-Path $wurzel 'werkzeuge\lizenzen.mjs') $lizenzen
if ($LASTEXITCODE -ne 0) { throw 'Die Lizenztexte fehlen.' }

# Compress-Archive schreibt unter Windows PowerShell falsche Trennzeichen in die Pfade.
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
function New-Archiv($ziel, $inhalt) {
    if (Test-Path $ziel) { Remove-Item $ziel }
    $zip = [IO.Compression.ZipFile]::Open($ziel, 'Create')
    try {
        foreach ($name in $inhalt.Keys) {
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $inhalt[$name], $name) | Out-Null
        }
    } finally { $zip.Dispose() }
}

$lizenz = Join-Path $wurzel 'LICENSE'
$quelle = Join-Path $wurzel 'erweiterung'
$inhalt = [ordered]@{}
foreach ($datei in Get-ChildItem $quelle -Recurse -File) {
    $inhalt[$datei.FullName.Substring($quelle.Length + 1).Replace('\', '/')] = $datei.FullName
}
# Betterbird aktualisiert nur die Erweiterung, deshalb reist das Hilfsprogramm mit.
$inhalt['helfer/telefon-helfer.exe'] = $exe
$inhalt['LICENSE'] = $lizenz
$inhalt['LIZENZEN-DRITTER.txt'] = $lizenzen
$xpi = Join-Path $dist 'telefon.xpi'
New-Archiv $xpi $inhalt

New-Archiv (Join-Path $dist 'Telefon-fuer-Thunderbird.zip') ([ordered]@{
    'Installieren.cmd'     = Join-Path $wurzel 'Installieren.cmd'
    'installieren.ps1'     = Join-Path $wurzel 'installieren.ps1'
    'telefon.xpi'          = $xpi
    'telefon-helfer.exe'   = $exe
    'telefon.ico'          = Join-Path $dist 'telefon.ico'
    'LICENSE'              = $lizenz
    'LIZENZEN-DRITTER.txt' = $lizenzen
})

# Hier sehen Betterbird und Thunderbird nach, ob es eine neue Fassung gibt.
$gecko = $manifest.browser_specific_settings.gecko
$update = [ordered]@{
    version      = $fassung
    update_link  = "$repo/releases/download/v$fassung/telefon.xpi"
    update_hash  = 'sha256:' + (Get-FileHash $xpi -Algorithm SHA256).Hash.ToLower()
    applications = @{ gecko = @{ strict_min_version = $gecko.strict_min_version } }
}
$json = @{ addons = @{ $gecko.id = @{ updates = @($update) } } } | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText((Join-Path $dist 'updates.json'), $json)
Get-ChildItem $dist | Select-Object Name, Length
