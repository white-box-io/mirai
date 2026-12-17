# Mirai shell integration for PowerShell. Mirai runs this after your profile. It wraps your prompt so each
# prompt also prints a few invisible marks: the last command's exit code, the current folder, and where the
# prompt starts and ends. Mirai's terminal uses them to jump between commands and show whether each worked.
if ($global:__MiraiShell) { return }
$global:__MiraiShell = $true
$global:__MiraiPrompt = $function:prompt
$global:__MiraiHistory = (Get-History -Count 1).Id

function global:prompt {
    $ok = $global:?
    $code = $global:LASTEXITCODE
    $e = [char]27
    $b = [char]7
    $marks = ''
    $last = (Get-History -Count 1).Id
    if ($null -ne $last -and $last -ne $global:__MiraiHistory) {
        $global:__MiraiHistory = $last
        $exit = if ($ok) { 0 } elseif ($code) { $code } else { 1 }
        $marks += "$e]633;D;$exit$b"
    }
    $location = $executionContext.SessionState.Path.CurrentLocation
    if ($location.Provider.Name -eq 'FileSystem') {
        $marks += "$e]633;P;Cwd=$($location.ProviderPath)$b"
    }
    $text = if ($global:__MiraiPrompt) { & $global:__MiraiPrompt } else { "PS $($location.Path)> " }
    $global:LASTEXITCODE = $code
    "$marks$e]633;A$b$text$e]633;B$b"
}
