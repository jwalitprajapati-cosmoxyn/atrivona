$ErrorActionPreference = 'Stop'

$RepoRoot = Split-Path -Parent $PSScriptRoot
$CargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if ((Test-Path $CargoBin) -and (($env:PATH -split ';') -notcontains $CargoBin)) {
    $env:PATH = "$CargoBin;$env:PATH"
}

function Invoke-Step {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Name,
        [Parameter(Mandatory = $true)]
        [scriptblock]$Action
    )

    Write-Host ""
    Write-Host "==> $Name"
    $global:LASTEXITCODE = 0
    & $Action
    if ($LASTEXITCODE -ne 0) {
        throw "Step '$Name' failed with exit code $LASTEXITCODE."
    }
}

function Compare-BytesEqual {
    param(
        [Parameter(Mandatory = $true)]
        [string]$ExpectedPath,
        [Parameter(Mandatory = $true)]
        [string]$ActualPath
    )

    $expected = [System.IO.File]::ReadAllBytes($ExpectedPath)
    $actual = [System.IO.File]::ReadAllBytes($ActualPath)
    return [System.Linq.Enumerable]::SequenceEqual([byte[]]$expected, [byte[]]$actual)
}

Push-Location $RepoRoot
try {
    Invoke-Step "Backend: cargo fmt --check" {
        cargo fmt --manifest-path backend/Cargo.toml --all -- --check
    }

    Invoke-Step "Backend: cargo clippy" {
        cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets -- -D warnings
    }

    Invoke-Step "Backend: cargo test" {
        cargo test --manifest-path backend/Cargo.toml --workspace
    }

    Invoke-Step "Backend: cargo check (SQLX_OFFLINE=true)" {
        $hadSqlxOffline = Test-Path Env:SQLX_OFFLINE
        $prevSqlxOffline = $env:SQLX_OFFLINE
        try {
            $env:SQLX_OFFLINE = 'true'
            cargo check --manifest-path backend/Cargo.toml --workspace --all-targets
        }
        finally {
            if ($hadSqlxOffline) {
                $env:SQLX_OFFLINE = $prevSqlxOffline
            }
            else {
                Remove-Item Env:SQLX_OFFLINE -ErrorAction SilentlyContinue
            }
        }
    }

    Invoke-Step "OpenAPI & TypeScript schema drift check" {
        $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("atrivona-openapi-" + [System.Guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Path $tempDir | Out-Null
        try {
            $tmpOpenApi = Join-Path $tempDir 'openapi.json'
            $tmpSchema = Join-Path $tempDir 'schema.d.ts'

            $hadSqlxOffline = Test-Path Env:SQLX_OFFLINE
            $prevSqlxOffline = $env:SQLX_OFFLINE
            try {
                $env:SQLX_OFFLINE = 'true'
                cargo run --manifest-path backend/Cargo.toml --bin export-openapi -- $tmpOpenApi
                if ($LASTEXITCODE -ne 0) {
                    throw "export-openapi failed with exit code $LASTEXITCODE."
                }
            }
            finally {
                if ($hadSqlxOffline) {
                    $env:SQLX_OFFLINE = $prevSqlxOffline
                }
                else {
                    Remove-Item Env:SQLX_OFFLINE -ErrorAction SilentlyContinue
                }
            }

            $openapiTsCmd = Join-Path $RepoRoot 'frontend\node_modules\.bin\openapi-typescript.cmd'
            if (-not (Test-Path $openapiTsCmd)) {
                throw "Missing '$openapiTsCmd'. Run 'npm --prefix frontend ci' first."
            }

            & $openapiTsCmd $tmpOpenApi -o $tmpSchema
            if ($LASTEXITCODE -ne 0) {
                throw "openapi-typescript failed with exit code $LASTEXITCODE."
            }

            $committedOpenApi = Join-Path $RepoRoot 'docs\openapi.json'
            $committedSchema = Join-Path $RepoRoot 'frontend\src\api\schema.d.ts'

            $drifted = @()
            if (-not (Compare-BytesEqual -ExpectedPath $committedOpenApi -ActualPath $tmpOpenApi)) {
                $drifted += 'docs/openapi.json'
            }
            if (-not (Compare-BytesEqual -ExpectedPath $committedSchema -ActualPath $tmpSchema)) {
                $drifted += 'frontend/src/api/schema.d.ts'
            }

            if ($drifted.Count -gt 0) {
                throw ("OpenAPI/TypeScript contract drift detected in: {0}. Regenerate via export-openapi and 'npm --prefix frontend run api:gen'." -f ($drifted -join ', '))
            }
        }
        finally {
            if (Test-Path $tempDir) {
                Remove-Item -LiteralPath $tempDir -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
    }

    Invoke-Step "Frontend: lint" {
        npm --prefix frontend run lint
    }

    Invoke-Step "Frontend: typecheck" {
        npm --prefix frontend run typecheck
    }

    Invoke-Step "Frontend: test" {
        npm --prefix frontend run test -- --run
    }

    Invoke-Step "Frontend: build" {
        npm --prefix frontend run build
    }

    Write-Host ""
    Write-Host "All local CI parity checks passed."
}
finally {
    Pop-Location
}
