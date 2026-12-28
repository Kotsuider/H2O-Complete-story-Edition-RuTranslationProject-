[CmdletBinding()]
param([ValidateSet('Japanese','English')][string]$Translation='Japanese',
      [switch]$NoSuffixes,[switch]$NoScr,[switch]$RestoreSettings,
      [ValidatePattern('^[0-9a-f]{64}$')][string]$MigrationHash,
      [ValidatePattern('^[0-9a-f]{64}$')][string]$PreviousHash)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$patch=Join-Path $root 'patch'
$configFile=Join-Path $PSScriptRoot 'config.json'
$nextConfig=Join-Path $PSScriptRoot 'config.migration.tmp'
$store=Join-Path $PSScriptRoot '.h2o_translation'
$legacy=Join-Path $root '.h2o_translation'
$marker=Join-Path $store 'state.json'
$journal=Join-Path $store 'pending.json'
$exe=Join-Path $PSScriptRoot 'H2ORebuilder.exe'
$zip=Join-Path $PSScriptRoot 'Translation.zip'
$utf=New-Object Text.UTF8Encoding($false)
function Assert-Closed {
    foreach($p in 'BGI','OpenBGI'){
        if(Get-Process -Name $p -ErrorAction SilentlyContinue){throw "Закройте $p перед пересборкой."}
    }
}
function Save-Atomic($path,[byte[]]$data){
    $temp=$path+'.'+[guid]::NewGuid().ToString('N')+'.tmp'
    try{
        [IO.File]::WriteAllBytes($temp,$data)
        if([IO.File]::Exists($path)){[IO.File]::Replace($temp,$path,($temp+'.old')); [IO.File]::Delete($temp+'.old')}
        else{[IO.File]::Move($temp,$path)}
    }finally{[IO.File]::Delete($temp)}
}
function Save-Json($path,$value){
    Save-Atomic $path ($utf.GetBytes(($value | ConvertTo-Json -Depth 6)))
}
function Get-Digest($path){$sha=[Security.Cryptography.SHA256]::Create();try{[BitConverter]::ToString($sha.ComputeHash([IO.File]::ReadAllBytes($path))).Replace("-","")}finally{$sha.Dispose()}}
function Restore-Pending {
    if(!(Test-Path -LiteralPath $journal)){return}
    $old=[IO.File]::ReadAllText($journal) | ConvertFrom-Json
    if($old.id -notmatch '^[a-f0-9]{32}$'){throw 'Повреждён журнал установки.'}
    if($old.migration -and (Get-Digest $configFile) -eq $old.migration){
        [IO.File]::Delete($journal)
        return
    }
    $dir=Join-Path $store $old.id
    foreach($n in $old.names){
        if($n -notmatch '^[a-z0-9_]+$'){throw 'Ошибка имени сценария.'}
        $target=Join-Path $patch $n
        $original=Join-Path $dir $n
        if($old.missing -contains $n){[IO.File]::Delete($target)}
        else{Save-Atomic $target ([IO.File]::ReadAllBytes($original))}
    }
    if(Test-Path -LiteralPath "$dir\state.json"){Save-Atomic $marker ([IO.File]::ReadAllBytes("$dir\state.json"))}
    else{[IO.File]::Delete($marker)}
    [IO.File]::Delete($journal)
}
function Invoke-Builder($folder,$options){
    $log=Join-Path $store 'build.log'
    $proc=Start-Process -FilePath $exe -ArgumentList ('build --game "'+$root+'" --archive "'+$zip+'" --output "'+$folder+'" '+$options) -WindowStyle Hidden -RedirectStandardError $log -PassThru -Wait
    if($proc.ExitCode -ne 0){throw ("Ошибка пересборки. "+[IO.File]::ReadAllText($log))}
    if(@(Get-ChildItem -LiteralPath $folder -File).Count -ne 199){throw 'Ожидалось 199 сценариев.'}
}
Assert-Closed
if([IO.Directory]::Exists($legacy)){
    if(([IO.File]::GetAttributes($legacy) -band [IO.FileAttributes]::ReparsePoint) -or
       ([IO.File]::GetAttributes($PSScriptRoot) -band [IO.FileAttributes]::ReparsePoint)){throw 'Нельзя перенести настройки через ссылку.'}
    if([IO.Directory]::Exists($store)){throw 'Обнаружены две папки .h2o_translation. Проверьте настройки перед пересборкой.'}
    if([IO.File]::Exists("$legacy\switch.lock")){
        [IO.File]::Open("$legacy\switch.lock",'Open','ReadWrite','None').Dispose()
    }
    [IO.Directory]::Move($legacy,$store)
}
foreach($folder in $store,$patch){
    $item=[IO.Directory]::CreateDirectory($folder)
    if($item.Attributes -band [IO.FileAttributes]::ReparsePoint){throw "Ссылка вместо папки: $folder"}
}
$lock=[IO.File]::Open("$store\switch.lock",'OpenOrCreate','ReadWrite','None')
try{
    Restore-Pending
    if($MigrationHash){
        if((Get-Digest $configFile) -ne $PreviousHash -or (Get-Digest $nextConfig) -ne $MigrationHash){throw 'Конфигурация изменилась перед миграцией.'}
        $candidate=[IO.File]::ReadAllBytes($nextConfig)
        if([BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($candidate)).Replace('-','') -ne $MigrationHash){throw 'Проверьте конфигурацию.'}
    }
    if($RestoreSettings -and (Test-Path -LiteralPath $marker)){
        $state=[IO.File]::ReadAllText($marker) | ConvertFrom-Json
        $Translation=$state.translation
        $NoSuffixes=$state.remove_suffixes
        $NoScr=$state.disable_scr
    }
    Assert-Closed
    $labels=@()
    $options='--translation '+$Translation.ToLowerInvariant()
    if($Translation -eq 'English'){$labels+='С английского'}
    if($NoSuffixes){$options+=' --no-suffixes'; $labels+='Без суффиксов'}
    if($NoScr){$options+=' --no-scr'; $labels+='Без склейки'}
    $previous=$null
    if([IO.File]::Exists($marker)){$previous=([IO.File]::ReadAllText($marker) | ConvertFrom-Json).backup}
    $id=[guid]::NewGuid().ToString('N')
    $dir=Join-Path $store $id
    $out=Join-Path $dir 'work'
    [void][IO.Directory]::CreateDirectory($dir)
    $archiveHash=Get-Digest $zip
    Invoke-Builder $out $options
    if($archiveHash -ne (Get-Digest $zip)){throw 'Архив изменился во время пересборки.'}
    $names=@([IO.Directory]::GetFiles($out) | ForEach-Object {[IO.Path]::GetFileName($_)})
    $missing=@()
    $files=@{}
    foreach($n in $names){
        if($n -notmatch '^[a-z0-9_]+$'){throw 'Недопустимое имя файла.'}
        if([IO.File]::Exists("$patch\$n")){[IO.File]::Copy("$patch\$n","$dir\$n")}
        else{$missing+=$n}
        $digest=Get-Digest "$out\$n"
        $files["patch/$n"]=@{base=$digest;installed=$digest}
    }
    if([IO.File]::Exists($marker)){[IO.File]::Copy($marker,"$dir\state.json")}
    Assert-Closed
    Save-Json $journal @{id=$id;names=$names;missing=$missing;migration=$MigrationHash}
    try{
        foreach($n in $names){
            Save-Atomic "$patch\$n" ([IO.File]::ReadAllBytes("$out\$n"))
            if((Get-Digest "$patch\$n") -ne (Get-Digest "$out\$n")){throw "Ошибка записи $n"}
        }
        Save-Json $marker @{translation=$Translation;remove_suffixes=[bool]$NoSuffixes;disable_scr=[bool]$NoScr;badge=($labels -join ' · ');package=$archiveHash;files=$files;backup=$id}
        if($MigrationHash){
            if((Get-Digest $configFile) -ne $PreviousHash){throw 'Конфигурация изменилась во время установки.'}
            Save-Atomic $configFile $candidate
        }
        [IO.File]::Delete($journal)
    }catch{Restore-Pending;throw}
    try{
    # Keep one rollback snapshot. Delete only files created by this installer.
    foreach($folder in @($out)){
        if([IO.Directory]::Exists($folder)){
            foreach($n in $names){[IO.File]::Delete("$folder\$n")}
            [IO.Directory]::Delete($folder)
        }
    }
    if($previous -match '^[a-f0-9]{32}$' -and $previous -ne $id){
        $prior=Join-Path $store $previous
        if([IO.Directory]::Exists($prior) -and !((Get-Item -LiteralPath $prior).Attributes -band [IO.FileAttributes]::ReparsePoint)){
            foreach($n in $names){[IO.File]::Delete("$prior\$n")}
            [IO.File]::Delete("$prior\state.json")
            if(![IO.Directory]::GetFileSystemEntries($prior).Length){[IO.Directory]::Delete($prior)}
        }
    }
    }catch{Write-Warning $_.Exception.Message}
    Write-Output "Установлено 199 сценариев. $($labels -join ', ')"
}finally{
    $lock.Dispose()
}


