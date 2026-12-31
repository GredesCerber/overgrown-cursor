# Is this exe ready for somebody else's computer? The right version, and it needs
# nothing that a fresh Windows does not have. It is not started: that needs a real desktop,
# see `examples/live_check.rs`.
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path

# Names of the libraries in the import table of the exe.
$b = [IO.File]::ReadAllBytes($Exe)
$u16 = { param($o) [BitConverter]::ToUInt16($b, $o) }
$u32 = { param($o) [BitConverter]::ToUInt32($b, $o) }
$pe = & $u32 0x3c
if ((& $u16 ($pe + 4)) -ne 0x8664) { throw 'not a 64-bit exe' }
$sections = $pe + 24 + (& $u16 ($pe + 20))
$place = {
    param($rva)
    foreach ($i in 0..((& $u16 ($pe + 6)) - 1)) {
        $s = $sections + 40 * $i
        $from = & $u32 ($s + 12)
        if ($rva -ge $from -and $rva -lt $from + [Math]::Max((& $u32 ($s + 8)), (& $u32 ($s + 16)))) {
            return $rva - $from + (& $u32 ($s + 20))
        }
    }
    throw "address $rva is in no section"
}
$at = & $place (& $u32 ($pe + 24 + 112 + 8))
$libraries = while ($name = & $u32 ($at + 12)) {
    $from = & $place $name
    [Text.Encoding]::ASCII.GetString($b, $from, [Array]::IndexOf($b, [byte]0, $from) - $from)
    $at += 20
}
"needs: $(($libraries | Sort-Object -Unique) -join ', ')"
$foreign = $libraries | Where-Object { $_ -match '^(vcruntime|msvcp|msvcr|ucrtbase|api-ms-win-crt)' }
if ($foreign) { throw "needs the Visual C++ runtime: $($foreign -join ', ')" }
if ($libraries.Count -lt 5) { throw 'the import table was not read' }

$said = (Get-Item $Exe).VersionInfo.ProductVersion
if ($said -ne $Version) { throw "the version inside is '$said', not '$Version'" }
"overgrown-cursor $Version, $($b.Length) bytes, needs nothing extra"
