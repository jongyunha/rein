# Installs rein on Windows: downloads the release, compares it with its
# checksum, tries it, and only then puts it in place.
#
#   REIN_VERSION      such as 0.1.0; the latest release without it
#   REIN_INSTALL_DIR  %LOCALAPPDATA%\rein\bin without it
#   REIN_BASE_URL     a mirror of the releases on GitHub
#   REIN_SIGNATURE    "required": only run what the release workflow of rein has
#                     signed for REIN_VERSION; needs gh, and a token for it
#
# Only ASCII, because Windows PowerShell 5.1 reads other text wrongly. Errors
# are thrown and never `exit`, which would close the window of whoever pipes
# this into `iex`. The last line starts everything, so that a script of which
# only a part has arrived does nothing.

function Install-Rein {
    $ErrorActionPreference = 'Stop'
    $repo = 'https://github.com/jongyunha/rein'
    $file = 'rein-x86_64-pc-windows-msvc.zip'

    $cpu = $env:PROCESSOR_ARCHITEW6432
    if (-not $cpu) { $cpu = $env:PROCESSOR_ARCHITECTURE }
    # Windows on ARM runs programs for x64.
    if (@('AMD64', 'ARM64') -notcontains $cpu) {
        throw "There is no build of rein for Windows $cpu. With Rust it can be made here: cargo install --locked --git $repo --bin rein rein-cli"
    }

    $base = $env:REIN_BASE_URL
    if (-not $base) { $base = "$repo/releases" }
    if ($base -notmatch '^(https|file)://') {
        throw "REIN_BASE_URL has to begin with https://: $base"
    }
    $version = "$env:REIN_VERSION" -replace '^v', ''
    # Also "v" alone: whoever wrote "v$x" wanted a certain one, not the latest.
    if ($version -notmatch '\A[0-9A-Za-z.+-]*\z' -or ($env:REIN_VERSION -and -not $version)) {
        throw "This is no version: $env:REIN_VERSION"
    }
    $signature = "$env:REIN_SIGNATURE"
    if ($signature -and $signature -cne 'required') {
        throw "REIN_SIGNATURE can only be `"required`": $signature"
    }
    if ($signature -and -not $version) { throw 'REIN_SIGNATURE needs a certain REIN_VERSION' }
    $from = "$base/latest/download"
    if ($version) { $from = "$base/download/v$version" }

    $dir = $env:REIN_INSTALL_DIR
    if (-not $dir) { $dir = Join-Path (Join-Path $env:LOCALAPPDATA 'rein') 'bin' }
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('rein-install-' + [Guid]::NewGuid())
    $new = $null
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        foreach ($name in 'SHA256SUMS', $file) {
            & curl.exe --fail --silent --show-error --location --retry 3 --connect-timeout 20 `
                --proto '=https,file' --proto-redir '=https' --output (Join-Path $tmp $name) "$from/$name"
            if ($LASTEXITCODE -ne 0) { throw "Could not download $from/$name" }
        }

        $sums = @(Get-Content -LiteralPath (Join-Path $tmp 'SHA256SUMS') | ForEach-Object {
                if ($_ -cmatch '^([0-9a-f]{64}) [ *](.+)$' -and $Matches[2] -ceq $file) { $Matches[1] }
            })
        if ($sums.Count -ne 1) { throw "SHA256SUMS has no checksum of $file" }
        $archive = Join-Path $tmp $file
        # Get-FileHash and Expand-Archive are missing where PowerShell 7 has
        # started Windows PowerShell.
        $sha = [Security.Cryptography.SHA256]::Create()
        $bytes = $sha.ComputeHash([IO.File]::ReadAllBytes($archive))
        $actual = [BitConverter]::ToString($bytes).Replace('-', '').ToLowerInvariant()
        if ($actual -cne $sums[0]) {
            throw "The checksum of $file is wrong, so it is not installed. Expected $($sums[0]), got $actual"
        }

        # Before anything of the file is run. A signature of another version is
        # none: whoever can exchange files could bring back an old mistake.
        if ($signature) {
            if (-not (Get-Command gh -CommandType Application -ErrorAction SilentlyContinue)) {
                throw 'gh is needed to check the signature'
            }
            $global:LASTEXITCODE = 1
            & gh attestation verify $archive --repo jongyunha/rein `
                --signer-workflow jongyunha/rein/.github/workflows/release.yml `
                --source-ref "refs/tags/v$version" --deny-self-hosted-runners | Out-Host
            if ($LASTEXITCODE -ne 0) {
                throw "The signature of $file could not be confirmed, so it is not installed"
            }
        }

        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $unpacked = Join-Path $tmp 'unpacked'
        [IO.Compression.ZipFile]::ExtractToDirectory($archive, $unpacked)
        $program = Join-Path $unpacked 'rein.exe'
        if (-not (Test-Path -LiteralPath $program -PathType Leaf)) { throw "$file has no rein.exe" }

        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        $dir = (Get-Item -LiteralPath $dir).FullName
        $target = Join-Path $dir 'rein.exe'
        if (Test-Path -LiteralPath $target -PathType Container) { throw "$target is a folder" }
        # Beside the old one, so that the last step only changes a name.
        $new = Join-Path $dir ".rein-new-$PID.exe"
        Copy-Item -LiteralPath $program -Destination $new
        $global:LASTEXITCODE = 1
        $shown = "$(& $new --version)".Trim()
        if ($LASTEXITCODE -ne 0) { throw "The downloaded rein does not run here: $shown" }
        $expected = 'rein [0-9]*'
        if ($version) { $expected = "rein $version" }
        # The commit that it is built from may follow.
        if ($shown -cnotlike $expected -and $shown -cnotlike "$expected (*)") { throw "The downloaded file is not the rein asked for: $shown" }
        try {
            # `Move-Item -Force` would delete the old one first.
            if (Test-Path -LiteralPath $target) {
                [IO.File]::Replace($new, $target, [NullString]::Value)
            } else {
                [IO.File]::Move($new, $target)
            }
        } catch {
            throw "Could not replace $target; is it running? $_"
        }
        $new = $null
        # What Windows calls the old one while it still runs. It goes now, or
        # with the next installation.
        Get-ChildItem -LiteralPath $dir -Filter 'rein.exe~RF*.TMP' -Force -ErrorAction SilentlyContinue |
            Remove-Item -Force -ErrorAction SilentlyContinue
    } finally {
        # A file that something still holds must not hide how it went.
        if ($new) { Remove-Item -LiteralPath $new -Force -ErrorAction SilentlyContinue }
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }

    Write-Output "Installed ${shown}: $target"
    if ($signature) {
        Write-Output 'It is signed by the release workflow of jongyunha/rein'
    } else {
        Write-Output 'The checksum finds a broken download, not a forged one. To check who built it:'
        Write-Output "  gh attestation verify '$($target.Replace("'", "''"))' --repo jongyunha/rein"
    }
    $found = Get-Command rein -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $found) {
        Write-Output 'The folder is not on PATH. To add it for your account, and then open a new window:'
        Write-Output "  [Environment]::SetEnvironmentVariable('Path', '$($dir.Replace("'", "''"));' + [Environment]::GetEnvironmentVariable('Path', 'User'), 'User')"
    } elseif ($found.Source -ne $target) {
        Write-Output "But ``rein`` starts another program: $($found.Source). Put $dir before its folder in PATH, or git hooks will call that one"
    }
}

Install-Rein
