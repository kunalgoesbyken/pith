. (Join-Path $PSScriptRoot 'lib.ps1')

Step '1' {
    New-Item -ItemType Directory -Force $Downloads | Out-Null
    if ($RunId) {
        foreach ($artifact in 'pith-exe', 'velopack') { gh run download $RunId --repo $Repo --name $artifact --dir $Downloads }
    } else {
        gh release download $Tag --repo $Repo --dir $Downloads --clobber
    }
    Check '1.download' ($LASTEXITCODE -eq 0) ((Get-ChildItem $Downloads | ForEach-Object { "$($_.Name) $($_.Length)" }) -join '; ')

    if ($RunId) { Note '1.published' "testing the build of run $RunId, not a published release: SHA256SUMS and attestations do not exist for it" }
    else {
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
        $full = @(Get-ChildItem $Downloads -Filter "PithApp-$Version-*full.nupkg" | ForEach-Object { $_.Name })
        Check '1.full-packages' ($full.Count -gt 0) "full update packages: $($full -join ', ')"
        foreach ($name in @('SHA256SUMS', "pith-$Version-x64-portable.zip") + $full) {
            gh attestation verify (Join-Path $Downloads $name) --repo $Repo --signer-workflow $signer
            Check "1.attestation.$name" ($LASTEXITCODE -eq 0) "gh attestation verify exit $LASTEXITCODE"
        }

    }

    $info = (Get-Item (Join-Path $Downloads 'pith.exe')).VersionInfo
    Check '1.version' (($info.ProductName -eq 'Pith') -and ($info.FileVersion -like "$Version*") -and ($info.ProductVersion -like "$Version*")) "ProductName=$($info.ProductName) FileVersion=$($info.FileVersion) ProductVersion=$($info.ProductVersion) FileDescription=$($info.FileDescription)"

    $signature = Get-AuthenticodeSignature (Join-Path $Downloads 'pith.exe')
    Note '1.signature' "pith.exe Authenticode status: $($signature.Status) (not signed is expected, see docs/verify.md)"
}
