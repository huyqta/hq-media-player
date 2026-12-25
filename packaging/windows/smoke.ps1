# Starts the built program, checks that it is still running after a while and
# saves a picture of the screen.
param([Parameter(Mandatory)][string]$Program, [Parameter(Mandatory)][string]$Screenshot)
$ErrorActionPreference = 'Stop'

$process = Start-Process -FilePath $Program -PassThru
Start-Sleep -Seconds 15
if ($process.HasExited) { throw "the player exited with code $($process.ExitCode)" }

try {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bitmap = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  $graphics.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
  $bitmap.Save($Screenshot)
} catch {
  # The picture is a help for review, not part of the check.
  Write-Warning "no screenshot: $_"
}
Stop-Process -Id $process.Id
