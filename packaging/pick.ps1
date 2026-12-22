# The file or folder window of owner.mjs. Writes what was chosen, or nothing. Every file shows, because a key is a text file.
# -Try makes the window and says how it is, without opening it.
param([string]$What, [string]$Title, [switch]$Try)
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
Add-Type -AssemblyName System.Windows.Forms
# In front of all other windows.
$top = New-Object System.Windows.Forms.Form
$top.TopMost = $true
# A USB stick, when there is one.
$usb = Get-CimInstance Win32_LogicalDisk | Where-Object { $_.DriveType -eq 2 -and $_.Size } | Select-Object -First 1
if ($What -eq 'folder') {
  $f = New-Object System.Windows.Forms.FolderBrowserDialog
  $f.Description = $Title
  $f.ShowNewFolderButton = $true
  if ($usb) { $f.SelectedPath = $usb.DeviceID + '\' }
} else {
  $f = New-Object System.Windows.Forms.OpenFileDialog
  $f.Title = $Title
  $f.Filter = 'All files (*.*)|*.*'
  if ($usb) { $f.InitialDirectory = $usb.DeviceID + '\' }
}
if ($Try) { [Console]::Write("$($f.GetType().Name)|$($f.Title)$($f.Description)|$($f.Filter)|$($top.TopMost)"); exit }
if ($f.ShowDialog($top) -eq 'OK') { [Console]::Write("$($f.FileName)$($f.SelectedPath)") }
