# Puts this folder, which holds inkling.cmd, on the user's own PATH, takes it off, or says whether it is
# there. `inkling path add` and the uninstaller run it. The rest of the PATH stays exactly as it was: entries such as
# %USERPROFILE%\bin keep their variables, and the value keeps its registry type.
param([Parameter(Mandatory)][ValidateSet('add', 'remove', 'check')][string]$Action)
$ErrorActionPreference = 'Stop'

$folder = $PSScriptRoot
$isOurs = { param($entry) $entry.Trim('"').TrimEnd('\') -ieq $folder }
$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $Action -ne 'check')
$exists = $key.GetValueNames() -contains 'Path'
$kind = if ($exists) { $key.GetValueKind('Path') } else { [Microsoft.Win32.RegistryValueKind]::ExpandString }
if ($kind -notin 'String', 'ExpandString') { throw "The user's PATH has an unexpected type." }
$path = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
$entries = @($path -split ';')
$added = [bool]($entries | Where-Object { & $isOurs $_ })

if ($Action -eq 'check') { Write-Output $added; exit 0 }
if ($Action -eq 'add' -and -not $added) {
  # Taking it off again must leave the value as it was, a last semicolon included.
  $new = if ($path -eq '') { $folder } elseif ($path.EndsWith(';')) { "$path$folder;" } else { "$path;$folder" }
  $key.SetValue('Path', $new, $kind)
} elseif ($Action -eq 'remove' -and $added) {
  $key.SetValue('Path', (@($entries | Where-Object { -not (& $isOurs $_) }) -join ';'), $kind)
} else { exit 0 }
# Removing a variable that is not there changes nothing, but Windows then tells every program to read
# the environment again, so a new terminal finds the command.
[Environment]::SetEnvironmentVariable('INKLING_PATH_CHANGED', $null, 'User')
