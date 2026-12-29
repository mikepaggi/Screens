# Run on an interactive Windows desktop. Keep the benchmark window unobscured.
param([ValidateRange(1,20)][int]$Runs = 4, [string]$Adapter)
$ErrorActionPreference = 'Stop'
$app = Split-Path $PSScriptRoot -Parent
$root = (Resolve-Path "$app\..\..").Path
$bin = Join-Path $app 'bin\benchmark'
$dir = Join-Path $app ("bin\measurements\" + [guid]::NewGuid())
$null = New-Item -ItemType Directory -Path $dir
Write-Output "Measurements: $dir"
cargo build --locked --release -p screens-ffi --features screens-ffi/d3d --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE) { throw 'Rust build failed' }
dotnet build "$app\Screens.csproj" -c Release -p:CanvasBenchmark=true -o $bin --nologo
if ($LASTEXITCODE) { throw 'Benchmark build failed' }

function Get-Percentile([double[]]$Values, [double]$Fraction) {
    $sorted = $Values | Sort-Object
    [Math]::Round($sorted[[int][Math]::Ceiling($Fraction * $Values.Length) - 1], 3)
}

function Measure-Canvas($project, $size, $renderer, $round) {
    $out = Join-Path $dir "$project-$size-$round-$renderer.json"
    $start = [Diagnostics.ProcessStartInfo]::new("$bin\Screens.exe", ('"{0}\{1}.screens"' -f $dir,$project))
    $start.UseShellExecute = $false
    $start.EnvironmentVariables['SCREENS_BENCH_RESULT'] = $out
    $start.EnvironmentVariables['SCREENS_BENCH_SIZE'] = $size
    $start.EnvironmentVariables['SCREENS_RENDERER'] = $renderer
    if ($Adapter) { $start.EnvironmentVariables['SCREENS_D3D_ADAPTER'] = $Adapter }
    else { $start.EnvironmentVariables.Remove('SCREENS_D3D_ADAPTER') }
    $start.EnvironmentVariables.Remove('SCREENS_SHOW_RENDERER')
    $process = [Diagnostics.Process]::Start($start)
    if (!$process.WaitForExit(30000)) {
        $null = $process.CloseMainWindow()
        throw "Benchmark timed out: $out"
    }
    if ($process.ExitCode -or !(Test-Path -LiteralPath $out)) {
        throw "Benchmark failed ($($process.ExitCode)): $out"
    }
    $process.Dispose()
    $data = Get-Content -Raw -LiteralPath $out | ConvertFrom-Json
    if ($data.renderer -ne $renderer) { throw "Expected $renderer, got $($data.renderer)" }
    $row = [pscustomobject]@{
        Project=$project; Size=$size; Pixels="$($data.width)x$($data.height)"; Renderer=$renderer; Run=$round; AdapterFilter=$Adapter
        StartupMs=[Math]::Round($data.startupMs,2); FirstDrawMs=[Math]::Round($data.firstDrawMs,2)
        GPUReadyMs=[Math]::Round($data.gpuReadyMs,2); HandoffDrawMs=[Math]::Round($data.handoffDrawMs,2)
        MaxGapMs=[Math]::Round($data.maxTransitionGapMs,2); PendingDraws=$data.pendingRedraws
        MaxPendingDrawMs=[Math]::Round($data.maxPendingDrawMs,2)
        DrawP50=Get-Percentile $data.drawMs 0.5; DrawP95=Get-Percentile $data.drawMs 0.95
        IntervalP95=Get-Percentile $data.intervalMs 0.95
        RedrawsPerSecond=[Math]::Round(1000 / ($data.intervalMs | Measure-Object -Average).Average,1)
        CpuMsPerFrame=[Math]::Round($data.cpuMsPerFrame,3)
    }
    $row | Export-Csv -Path "$dir\runs.csv" -Append -NoTypeInformation
    Write-Output "$project $size $renderer run $round took $($row.DrawP50) ms median, $($row.DrawP95) ms p95"
}

foreach ($project in 'starter','mac-app') {
    Copy-Item -LiteralPath "$root\examples\$project.screens" -Destination $dir -Recurse
}
for ($round=1; $round -le $Runs; $round++) {
    $order = if ($round % 2) { 'cpu','d3d' } else { 'd3d','cpu' }
    foreach ($project in 'starter','mac-app') {
        foreach ($size in 'normal','large') {
            foreach ($renderer in $order) {
                Measure-Canvas $project $size $renderer $round
            }
        }
    }
}

# Give each launch equal weight, including the first launch of each renderer.
$summary = Import-Csv "$dir\runs.csv" | Group-Object Project,Size,Renderer | ForEach-Object {
    $rows = $_.Group
    $first = $rows[0]
    $values = [ordered]@{
        Project=$first.Project; Size=$first.Size; Pixels=$first.Pixels; Renderer=$first.Renderer
    }
    foreach ($key in 'StartupMs','FirstDrawMs','GPUReadyMs','HandoffDrawMs','MaxGapMs','PendingDraws',
            'MaxPendingDrawMs','DrawP50','DrawP95','IntervalP95','RedrawsPerSecond','CpuMsPerFrame') {
        $sorted = $rows | ForEach-Object { [double]$_.$key } | Sort-Object
        $mid = ($rows.Count - 1) / 2
        $values[$key] = [Math]::Round(($sorted[[Math]::Floor($mid)] + $sorted[[Math]::Ceiling($mid)]) / 2, 3)
    }
    [pscustomobject]$values
}
$summary | Export-Csv -Path "$dir\summary.csv" -NoTypeInformation
$summary | Format-Table Project,Pixels,Renderer,StartupMs,DrawP50,DrawP95,RedrawsPerSecond,CpuMsPerFrame -AutoSize
