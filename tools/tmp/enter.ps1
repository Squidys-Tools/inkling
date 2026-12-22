param($Title, $Keys)
$s = New-Object -ComObject WScript.Shell
Write-Output "activated: $($s.AppActivate($Title))"
Start-Sleep -Milliseconds 700
$s.SendKeys($Keys)
