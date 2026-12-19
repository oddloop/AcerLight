# One-shot cross-check of Acer's mode and Intel IPF's power policy, not a fan tachometer.
# Run elevated. Tested with SFG16-71 V1.14 only. No driver installs or setters.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$cs = Get-CimInstance Win32_ComputerSystem
$bios = (Get-CimInstance Win32_BIOS).SMBIOSBIOSVersion
if ($cs.Manufacturer -ne 'Acer' -or $cs.Model -ne 'Swift SFG16-71' -or $bios -ne 'V1.14') {
    throw 'Unknown ESIF domain layout: expected Acer Swift SFG16-71 BIOS V1.14.'
}
$apge = Get-CimInstance -Namespace root/WMI -ClassName APGeAction
$cpu = @(Get-CimInstance -Namespace root/WMI -ClassName EsifDeviceInformation |
    Where-Object { $_.InstanceName -like 'PCI\VEN_8086&DEV_A71D&*_3' })
if ($cpu.Count -ne 1) { throw 'Could not identify the Intel package participant.' }

function Get-AcerMode {
    (Invoke-CimMethod -InputObject $apge -MethodName GetFunction -Arguments @{uiInput=[uint32]7}).uiOutput
}

# Intel DPTF Common/esif_sdk_primitive_type.h. All IDs below are GETs.
function Get-Primitive([ValidateSet(124,38,477)][int]$Id, [uint16]$Instance = 255) {
    $response = Invoke-CimMethod -InputObject $cpu[0] -MethodName EsifExecutePrimitive -Arguments @{
        methodId = [uint16]$Id
        instanceId = $Instance
        inputData = [byte[]]::new(4096)
    }
    if ($response.returnCode -ne 0 -or $response.outputData.data.Length -lt 4) {
        throw "IPF GET $Id/$Instance failed: $($response.returnCode)"
    }
    [BitConverter]::ToUInt32($response.outputData.data, 0)
}

$before = Get-AcerMode
$name = switch ($before) {
    0x60000 { 'Normal' }
    0x60200 { 'Silent' }
    0x60300 { 'Performance' }
    default { throw "Unknown APGeAction state: $before" }
}
$exponent = Get-Primitive 124  # GET_RAPL_POWER_UNIT
if ($exponent -gt 15) { throw 'Unexpected RAPL unit.' }
$scale = 1 -shl $exponent
$pl1 = (Get-Primitive 38 0) / $scale
$pl2 = (Get-Primitive 38 1) / $scale
$offset = Get-Primitive 477
if ($before -ne (Get-AcerMode)) { throw 'Mode changed during sampling; retry.' }
[pscustomobject]@{
    Mode = $name
    Readback = '0x{0:X8}' -f $before
    IpfPL1_W = $pl1
    IpfPL2_W = $pl2
    TccOffset_C = $offset
}
