. (Join-Path $PSScriptRoot 'lib.ps1')

Step '1' {
    New-Item -ItemType Directory -Force $Downloads | Out-Null
    gh release download $Tag --repo $Repo --dir $Downloads --clobber
    Check '1.download' ($LASTEXITCODE -eq 0) ((Get-ChildItem $Downloads | ForEach-Object { "$($_.Name) $($_.Length)" }) -join '; ')

    $listed = @{}
    foreach ($line in Get-Content (Join-Path $Downloads 'SHA256SUMS')) {
        if ($line -match '^([0-9a-fA-F]{64})\s+\*?(.+)$') { $listed[$Matches[2]] = $Matches[1].ToLower() }
    }
    $bad = @()
    foreach ($name in $listed.Keys) {
        $path = Join-Path $Downloads $name
        if (-not (Test-Path $path)) { $bad += "$name missing"; continue }
        $actual = (Get-FileHash $path -Algorithm SHA256).Hash.ToLower()
        if ($actual -ne $listed[$name]) { $bad += "$name differs" }
    }
    $unlisted = @(Get-ChildItem $Downloads | Where-Object { $_.Name -ne 'SHA256SUMS' -and -not $listed.ContainsKey($_.Name) } | ForEach-Object { $_.Name })
    Check '1.sha256' (($bad.Count -eq 0) -and ($unlisted.Count -eq 0)) "listed $($listed.Count) files; bad: $($bad -join ', '); not in SHA256SUMS: $($unlisted -join ', ')"

    $signer = "$Repo/.github/workflows/release.yml"
    foreach ($name in 'pith.exe', 'pith-setup.exe') {
        gh attestation verify (Join-Path $Downloads $name) --repo $Repo --signer-workflow $signer
        Check "1.attestation.$name" ($LASTEXITCODE -eq 0) "gh attestation verify exit $LASTEXITCODE"
    }
    foreach ($name in 'SHA256SUMS', "pith-$($Tag.TrimStart('v'))-x64-portable.zip", "PithApp-$($Tag.TrimStart('v'))-full.nupkg") {
        gh attestation verify (Join-Path $Downloads $name) --repo $Repo --signer-workflow $signer
        Check "1.attestation.$name" ($LASTEXITCODE -eq 0) "gh attestation verify exit $LASTEXITCODE"
    }

    $info = (Get-Item (Join-Path $Downloads 'pith.exe')).VersionInfo
    $version = $Tag.TrimStart('v')
    Check '1.version' (($info.ProductName -eq 'Pith') -and ($info.FileVersion -like "$version*") -and ($info.ProductVersion -like "$version*")) "ProductName=$($info.ProductName) FileVersion=$($info.FileVersion) ProductVersion=$($info.ProductVersion) FileDescription=$($info.FileDescription)"

    $signature = Get-AuthenticodeSignature (Join-Path $Downloads 'pith.exe')
    Note '1.signature' "pith.exe Authenticode status: $($signature.Status) (not signed is expected, see docs/verify.md)"
}
