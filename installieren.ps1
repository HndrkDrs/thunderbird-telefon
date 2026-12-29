# Richtet das Hilfsprogramm fuer den angemeldeten Benutzer ein.
# Mit -Entfernen (englisch -Uninstall) wird alles wieder geloescht.
param([Alias('Uninstall')][switch]$Entfernen)
$ErrorActionPreference = 'Stop'
$deutsch = (Get-UICulture).TwoLetterISOLanguageName -eq 'de'
function Get-Text($de, $en) { if ($deutsch) { $de } else { $en } }
$ziel = Join-Path $env:LOCALAPPDATA 'Programs\Thunderbird-Telefon'
$schluessel = 'HKCU:\Software\Mozilla\NativeMessagingHosts\thunderbird_telefon'

# Damit Windows das Programm unter Standard-Apps fuer tel: und callto: anbietet.
# Die Namen kennt auch helfer\src\verknuepfung.rs.
$progId = 'ThunderbirdTelefon.tel'
$klasse = "HKCU:\Software\Classes\$progId"
$app = 'HKCU:\Software\ThunderbirdTelefon'
$apps = 'HKCU:\Software\RegisteredApplications'
$appName = 'Thunderbird Telefon'
# Diese Datei bleibt reines ASCII, sonst liest Windows PowerShell die Umlaute falsch.
$anzeige = "Telefon f$([char]0xFC)r Thunderbird"

function Set-Wert($pfad, $name, $wert) {
    if (-not (Test-Path $pfad)) { New-Item -Path $pfad -Force | Out-Null }
    Set-ItemProperty -Path $pfad -Name $name -Value $wert
}

function Update-Zuordnungen {
    Add-Type -Namespace Telefon -Name Shell -MemberDefinition '[DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, uint f, IntPtr a, IntPtr b);'
    [Telefon.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
}

# Laeuft das Hilfsprogramm noch, ist die Datei gesperrt. Thunderbird startet es selbst neu.
Get-Process telefon-helfer -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith($ziel, 'OrdinalIgnoreCase') } | Stop-Process -Force
Start-Sleep -Milliseconds 300

if ($Entfernen) {
    if (Test-Path $schluessel) { Remove-Item $schluessel }
    foreach ($k in $klasse, $app) { if (Test-Path $k) { Remove-Item $k -Recurse } }
    if (Test-Path $apps) { Remove-ItemProperty -Path $apps -Name $appName -ErrorAction SilentlyContinue }
    Update-Zuordnungen
    if (Test-Path $ziel) { Remove-Item $ziel -Recurse }
    Write-Host (Get-Text 'Das Hilfsprogramm ist entfernt. Die Erweiterung entfernen Sie in Betterbird oder Thunderbird unter Add-ons.' `
        'The helper program is removed. Remove the add-on in Betterbird or Thunderbird under Add-ons.')
    return
}

# Im Download liegt alles neben dem Skript, im Quelltext in dist\.
$quelle = if (Test-Path (Join-Path $PSScriptRoot 'telefon-helfer.exe')) { $PSScriptRoot } else { Join-Path $PSScriptRoot 'dist' }
$exe = Join-Path $quelle 'telefon-helfer.exe'
if (-not (Test-Path $exe)) { throw (Get-Text 'telefon-helfer.exe fehlt. Zuerst bauen.ps1 ausfuehren.' 'telefon-helfer.exe is missing. Run bauen.ps1 first.') }
New-Item -ItemType Directory -Force $ziel | Out-Null
Copy-Item $exe $ziel -Force
Copy-Item (Join-Path $quelle 'telefon.ico') $ziel -Force

$beschreibung = [ordered]@{
    name               = 'thunderbird_telefon'
    description        = 'SIP-Telefon fuer Thunderbird'
    path               = 'telefon-helfer.exe'
    type               = 'stdio'
    allowed_extensions = @('telefon@thunderbird-telefon.local')
}
$json = Join-Path $ziel 'thunderbird_telefon.json'
# Ohne BOM, sonst liest Thunderbird die Datei nicht.
[IO.File]::WriteAllText($json, ($beschreibung | ConvertTo-Json))
New-Item -Path $schluessel -Force | Out-Null
Set-ItemProperty -Path $schluessel -Name '(default)' -Value $json

$exe = Join-Path $ziel 'telefon-helfer.exe'
$ico = Join-Path $ziel 'telefon.ico'
Set-Wert $klasse '(default)' 'URL:Telefonnummer'
Set-Wert $klasse 'URL Protocol' ''
Set-Wert "$klasse\DefaultIcon" '(default)' $ico
Set-Wert "$klasse\Application" 'ApplicationName' $anzeige
Set-Wert "$klasse\Application" 'ApplicationIcon' $ico
Set-Wert "$klasse\shell\open\command" '(default)' "`"$exe`" `"%1`""
Set-Wert "$app\Capabilities" 'ApplicationName' $anzeige
Set-Wert "$app\Capabilities" 'ApplicationDescription' (Get-Text 'Telefonieren mit Betterbird oder Thunderbird' 'Make calls with Betterbird or Thunderbird')
Set-Wert "$app\Capabilities" 'ApplicationIcon' $ico
Set-Wert "$app\Capabilities\URLAssociations" 'tel' $progId
Set-Wert "$app\Capabilities\URLAssociations" 'callto' $progId
Set-Wert $apps $appName 'Software\ThunderbirdTelefon\Capabilities'
Update-Zuordnungen

Write-Host (Get-Text "Hilfsprogramm eingerichtet in $ziel" "Helper program installed in $ziel")
Write-Host (Get-Text "In Windows steht jetzt '$anzeige' unter Standard-Apps bei TEL zur Wahl." `
    "Windows now offers '$anzeige' for TEL under Default apps.")
Write-Host (Get-Text 'Jetzt in Betterbird oder Thunderbird: Add-ons, Zahnrad, Add-on aus Datei installieren, dann waehlen:' `
    'Next, in Betterbird or Thunderbird: Add-ons, gear icon, Install Add-on From File, then choose:')
Write-Host "  $(Join-Path $quelle 'telefon.xpi')"
