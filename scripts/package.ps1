$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $metadata = cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
    $version = $metadata.packages[0].version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a stable version' }
    $base = "memreduct-$version"
    $env:MEMREDUCT_REPOSITORY = 'hikiasi/memreduct-rust'
    cargo build --locked --profile distribution
    if ($LASTEXITCODE) {throw 'Build failed'}
    $output = Join-Path $PWD 'dist'
    $stage = Join-Path $PWD ("target/package-" + [guid]::NewGuid())
    New-Item -ItemType Directory -Force $output, $stage | Out-Null
    $exe = 'target/distribution/memreduct.exe'
    $pdb = 'target/distribution/memreduct.pdb'
    if (!(Test-Path $pdb)) {throw 'MSVC PDB missing'}
    Copy-Item $exe,LICENSE,README.md -Destination $stage
    New-Item -ItemType File -Path "$stage/portable.dat" | Out-Null
    $seven = "$env:ProgramFiles\7-Zip\7z.exe"
    & $seven a -t7z -mx=9 "$output/$base-bin.7z" "$stage\*"
    if ($LASTEXITCODE) {throw 'Portable archive failed'}
    & $seven a -t7z -mx=9 "$output/$base-pdb.7z" $pdb
    if ($LASTEXITCODE) {throw 'PDB archive failed'}
    foreach ($archive in 'bin','pdb'){
        & $seven t "$output/$base-$archive.7z"
        if ($LASTEXITCODE) {throw 'Archive integrity error'}
    }
    $iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    if (!(Test-Path $iscc)) { $iscc = (Get-Command ISCC.exe -ErrorAction Stop).Source }
    & $iscc "/DAppVersion=$version" packaging/memreduct.iss
    if ($LASTEXITCODE) {throw 'Inno Setup failed'}
if ($env:GITHUB_ACTIONS -eq 'true') {
    $install = "$stage\installed"
    $flags = '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/NOICONS'
    $proc = Start-Process "$output/$base-setup.exe" -WindowStyle Hidden -ArgumentList ($flags + "/DIR=`"$install`"") -PassThru -Wait
    if ($proc.ExitCode -or (Get-FileHash "$install\memreduct.exe").Hash -ne (Get-FileHash $exe).Hash) {throw 'Installer verification failed'}
    $proc = Start-Process "$install\unins000.exe" -WindowStyle Hidden -ArgumentList $flags -Wait -PassThru
    if ($proc.ExitCode -or (Test-Path "$install\memreduct.exe")) {throw 'Uninstall failed'}
}
    Get-FileHash $exe,$pdb,"$output/$base-setup.exe" | Format-List
} finally {
    Pop-Location
}


