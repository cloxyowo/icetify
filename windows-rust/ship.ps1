# Collects everything the installer needs in ship\: the program, Microsoft's C++ files it uses, and bin\ if it is there
param([string]$Built = "$PSScriptRoot\target\release")
$ErrorActionPreference = 'Stop'
$ship = "$PSScriptRoot\ship"
New-Item -ItemType Directory -Force "$ship\bin" | Out-Null
Copy-Item "$Built\icetify.exe" $ship -Force
$studio = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
$runtime = Get-ChildItem "$studio\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory | Sort-Object FullName | Select-Object -Last 1
if (-not $runtime) { throw 'The Visual C++ files were not found' }
foreach ($file in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') { Copy-Item "$($runtime.FullName)\$file" $ship -Force }
Get-ChildItem $ship -Recurse -File | ForEach-Object { '{0,12:N0}  {1}' -f $_.Length, $_.FullName.Substring($ship.Length + 1) }
