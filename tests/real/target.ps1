# A window with a text box. What arrives in it goes to a file.
param([string]$Title, [string]$Log, [int]$X)
Add-Type -AssemblyName System.Windows.Forms
$form = New-Object Windows.Forms.Form -Property @{ Text = $Title; StartPosition = 'Manual'; Width = 420; Height = 300; Left = $X; Top = 60; TopMost = $true; KeyPreview = $true }
$box = New-Object Windows.Forms.TextBox -Property @{ Multiline = $true; Dock = 'Fill'; Font = 'Segoe UI,14' }
$form.Controls.Add($box)
$utf8 = New-Object Text.UTF8Encoding $false
$box.Add_TextChanged({ [IO.File]::WriteAllText($Log, $box.Text, $utf8) })
$form.Add_KeyDown({ if ($_.KeyCode -match '^F\d') { [IO.File]::AppendAllText("$Log.keys", "$($_.KeyCode) ") } })
[IO.File]::WriteAllText($Log, '', $utf8)
[Windows.Forms.Application]::Run($form)
