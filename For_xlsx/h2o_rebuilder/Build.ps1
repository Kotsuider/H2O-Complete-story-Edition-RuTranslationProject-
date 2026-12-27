param([Parameter(Mandatory)][string]$Destination,[string]$Tables)
$ErrorActionPreference='Stop'
$destinationPath=[IO.Path]::GetFullPath($Destination)
$tools=Join-Path $destinationPath 'TrnTools'
[void][IO.Directory]::CreateDirectory($tools)
$target=Join-Path $destinationPath 'target'
Push-Location $PSScriptRoot
try{
    cargo build --release --locked --target-dir $target
    if($LASTEXITCODE){throw 'Ошибка сборки Rust'}
    $options=@()
    if($Tables){$options=@('--src',$Tables)}
    python -B prepare.py "$destinationPath\tables" "$destinationPath\Translation.zip" @options
    if($LASTEXITCODE){throw 'Ошибка упаковки'}
    & "$target\release\H2ORebuilder.exe" verify --game "$PSScriptRoot\..\.." --archive "$destinationPath\Translation.zip"
    if($LASTEXITCODE){throw 'Ошибка проверки сценариев'}
    Copy-Item -LiteralPath "$destinationPath\Translation.zip","$target\release\H2ORebuilder.exe" -Destination $tools
    Copy-Item deploy\*.png,deploy\*.ps1 -Destination $tools
    $config=Get-Content ..\..\TrnTools\config.json -Raw -Encoding UTF8 | ConvertFrom-Json
    $config | Add-Member -Force -NotePropertyName localization -NotePropertyValue (Get-Content deploy\localization.json -Raw -Encoding UTF8 | ConvertFrom-Json)
    $plan=Get-Content ..\..\TrnTools\config_migrations.json -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($plan.steps[-1].schema -ne $config.config_schema) { throw 'Неверная схема миграций' }
    $plan.steps[-1].version=$config.version
    foreach($entry in $plan.required.PSObject.Properties){
        if($entry.Name -notmatch '^TrnTools/[a-z0-9_.-]+$'){ throw 'Неверный путь пакета' }
        $entry.Value=(Get-FileHash -LiteralPath (Join-Path $destinationPath $entry.Name) -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    [IO.File]::WriteAllText("$tools\config_migrations.json",($plan | ConvertTo-Json -Depth 16),(New-Object Text.UTF8Encoding($false)))
    [IO.File]::WriteAllText("$tools\config.json",($config | ConvertTo-Json -Depth 8),(New-Object Text.UTF8Encoding($false)))
}finally{Pop-Location}
