<#
.SYNOPSIS
  spec 35 Phase E (E-2): 台本プレイを 1 モデルで回し、計器 (play --observe) の jsonl を集める。

.DESCRIPTION
  モデルの設定 (接続先・モデル名・思考の深さ・出力上限) は Lorekeel に登録してあるモデルと同じ値にしてある。
  CLI は OS の資格情報ストアを読まないので、API キーは実行のたびに伏せ字で入力する
  (このプロセスの環境変数にだけ渡し、終わったら元に戻す。ファイルには書かない)。
  grok だけは repo の .env の設定と鍵をそのまま使う。

.EXAMPLE
  ./measure/spec35_phase_e/run.ps1 -Preset muse
  ./measure/spec35_phase_e/run.ps1 -Preset opus -Package friday_lemmon
  ./measure/spec35_phase_e/run.ps1 -Preset dryrun -MaxLines 1   # 課金なしの結線確認
  ./measure/spec35_phase_e/run.ps1 -Preset sakura -Lenient       # 話者を緩く扱う (LLM_LENIENT_SPEAKERS=true)
  ./measure/spec35_phase_e/run.ps1 -Preset sakura -NoTools       # ツールを送らない経路 (LLM_USE_TOOLS=false)
#>
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('muse', 'gpt6', 'opus', 'gemini', 'grok', 'sakura', 'dryrun')]
    [string]$Preset,

    # 回すパッケージ (既定は 3 本すべて)。
    [ValidateSet('all', 'friday_lemmon', 'ui_and_ruka', 'station_of_sand_girl_en')]
    [string]$Package = 'all',

    # 台本の先頭 N 行だけ使う (0 = 全部)。結線確認用。
    [int]$MaxLines = 0,

    # 出力先 (既定は measure/spec35_phase_e/out/<preset>-<日時>)。
    [string]$OutDir = '',

    # パッケージの置き場所 (既定はこの PC の場所)。
    [string]$UiAndRukaPath = (Join-Path $env:APPDATA 'jp.lorekeel.app\packages\ui_and_ruka'),
    [string]$StationPath = 'D:\語り部\station_of_sand_girl_en',

    [int]$Seed = 42,
    [switch]$NoBuild,

    # spec 35 の逃げ道: 引けない話者名の段を地の文に降ろす (LLM_LENIENT_SPEAKERS=true)。既定は strict。
    [switch]$Lenient,

    # ツールを送らない経路 (LLM_USE_TOOLS=false = JSON 指示 + content)。既定は登録モデルと同じ (ツールを使う)。
    [switch]$NoTools
)

$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$repo = (Resolve-Path (Join-Path $here '..\..')).Path

# Lorekeel の登録モデルと同じ値 (settings.json の kataribe.aiModelProfiles、2026-12-01 時点。
# 2026-10-16 の値から、grok は 4.3 → 4.7、さくらは Qwen3.6 → Kimi-K2.6、Gemini は 4-argon → 3.8 flash、
# gpt6 と opus の思考の深さと出力上限が変わった)。登録はどれもツールを使う設定。
$presets = @{
    muse   = @{ BaseUrl = 'https://api.meta.ai/v1/'; Model = 'muse-spark-1.3-contributor'; Effort = ''; MaxTokens = '16000' }
    gpt6   = @{ BaseUrl = 'https://api.openai.com/v1/'; Model = 'gpt-6-luna'; Effort = 'high'; MaxTokens = '16000' }
    opus   = @{ BaseUrl = 'https://api.anthropic.com/v1'; Model = 'claude-opus-5-5'; Effort = 'medium'; MaxTokens = '16000' }
    gemini = @{ BaseUrl = 'https://generativelanguage.googleapis.com/v1beta'; Model = 'gemini-3.8-flash'; Effort = ''; MaxTokens = '' }
    grok   = @{ BaseUrl = 'https://api.x.ai/v1'; Model = 'grok-4.7'; Effort = ''; MaxTokens = '' }
    sakura = @{ BaseUrl = 'https://api.ai.sakura.ad.jp/v1/'; Model = 'preview/Kimi-K2.6'; Effort = ''; MaxTokens = '' }
    dryrun = @{ BaseUrl = 'http://127.0.0.1:9/v1'; Model = 'dryrun-model'; Effort = ''; MaxTokens = '' }
}

$packages = [ordered]@{
    friday_lemmon           = (Join-Path $repo 'packages\friday_lemmon')
    ui_and_ruka             = $UiAndRukaPath
    station_of_sand_girl_en = $StationPath
}
$targets = if ($Package -eq 'all') { @($packages.Keys) } else { @($Package) }

foreach ($name in $targets) {
    if (-not (Test-Path (Join-Path $packages[$name] 'package.yaml'))) {
        throw "パッケージが見つかりません: $name ($($packages[$name]))"
    }
    if (-not (Test-Path (Join-Path $here "scripts\$name.txt"))) { throw "台本が見つかりません: scripts\$name.txt" }
}

if (-not $NoBuild) {
    Write-Host '[build] cargo build -p harness --bin play'
    Push-Location $repo
    try { cargo build -q -p harness --bin play; if ($LASTEXITCODE -ne 0) { throw 'ビルドに失敗しました' } }
    finally { Pop-Location }
}
$exe = Join-Path $repo 'target\debug\play.exe'

if (-not $OutDir) {
    $suffix = ''
    if ($Lenient) { $suffix += '-lenient' }
    if ($NoTools) { $suffix += '-notools' }
    $OutDir = Join-Path $here ("out\{0}{1}-{2}" -f $Preset, $suffix, (Get-Date -Format 'yyyyMMdd-HHmmss'))
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

# 環境変数を消す / 戻す。**[Environment]::SetEnvironmentVariable(名前, $null, 'Process') は使わない** —
# PowerShell 7.7 では消したはずの変数が子プロセスに空文字として渡り、CLI の dotenv が「設定済み」と見て
# .env の値で上書きしない (grok の鍵が「未設定」になった、2026-12-01)。Env: ドライブから消せば渡らない。
function Clear-ProcessVar([string]$Name) { Remove-Item -Path "Env:$Name" -ErrorAction SilentlyContinue }
function Restore-ProcessVar([string]$Name, $Value) {
    if ($null -eq $Value) { Clear-ProcessVar $Name } else { Set-Item -Path "Env:$Name" -Value $Value }
}

# 環境変数: このプロセスにだけ設定し、終わったら元に戻す。
$vars = 'LLM_BASE_URL', 'LLM_MODEL', 'LLM_API_KEY', 'LLM_EFFORT', 'LLM_MAX_TOKENS', 'LLM_USE_TOOLS', 'LLM_LENIENT_SPEAKERS'
$saved = @{}
foreach ($v in $vars) { $saved[$v] = [Environment]::GetEnvironmentVariable($v, 'Process') }

try {
    if ($Preset -eq 'grok') {
        # 鍵は repo の .env (CLI が dotenv で読む)。シェルに残った値で上書きしないよう消してから、
        # 接続先とモデル名だけ登録と同じ値にする (dotenv はプロセスの環境変数を上書きしない)。
        foreach ($v in $vars) { Clear-ProcessVar $v }
        $p = $presets[$Preset]
        $env:LLM_BASE_URL = $p.BaseUrl
        $env:LLM_MODEL = $p.Model
        Write-Host ("[model] grok: {0} / {1} (鍵は repo の .env、出力上限は .env の値)" -f $p.BaseUrl, $p.Model)
    }
    else {
        $p = $presets[$Preset]
        if ($Preset -eq 'dryrun') {
            $key = 'dryrun'
        }
        else {
            $sec = Read-Host -AsSecureString "API キー ($Preset / $($p.Model))"
            $bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($sec)
            try { $key = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr) }
            finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr) }
            if (-not $key) { throw 'API キーが空です' }
        }
        $env:LLM_BASE_URL = $p.BaseUrl
        $env:LLM_MODEL = $p.Model
        $env:LLM_API_KEY = $key
        # 空は「送らない」(= 環境変数ごと消す。.env にも無いので既定になる)。出力上限だけは .env の 4096 が残る。
        if ($p.Effort) { $env:LLM_EFFORT = $p.Effort } else { Clear-ProcessVar 'LLM_EFFORT' }
        if ($p.MaxTokens) { $env:LLM_MAX_TOKENS = $p.MaxTokens } else { Clear-ProcessVar 'LLM_MAX_TOKENS' }
        Write-Host ("[model] {0} / {1} (effort={2}, max_tokens={3})" -f $p.BaseUrl, $p.Model, $(if ($p.Effort) { $p.Effort } else { '未設定' }), $(if ($p.MaxTokens) { $p.MaxTokens } else { '.env の値' }))
    }

    # 測定の条件 (話者の方針とツールの経路)。false も明示して書く (.env やシェルの値を持ち込まない)。
    $env:LLM_LENIENT_SPEAKERS = $(if ($Lenient) { 'true' } else { 'false' })
    $env:LLM_USE_TOOLS = $(if ($NoTools) { 'false' } else { 'true' })
    Write-Host ("[cond] speakers={0} / tools={1}" -f $(if ($Lenient) { 'lenient' } else { 'strict' }), $(if ($NoTools) { 'off' } else { 'on' }))

    foreach ($name in $targets) {
        $script = Join-Path $here "scripts\$name.txt"
        if ($MaxLines -gt 0) {
            $cut = Join-Path $OutDir "$name.script.txt"
            Get-Content -Encoding utf8 $script | Select-Object -First $MaxLines | Set-Content -Encoding utf8 $cut
            $script = $cut
        }
        $jsonl = Join-Path $OutDir "$name.jsonl"
        $stdout = Join-Path $OutDir "$name.stdout.txt"
        $stderr = Join-Path $OutDir "$name.stderr.txt"
        $save = Join-Path $OutDir "$name.save.yaml"
        $argLine = "--package `"$($packages[$name])`" --seed $Seed --save `"$save`" --observe `"$jsonl`""
        $t0 = Get-Date
        Write-Host ("[run] {0} ... ({1})" -f $name, $t0.ToString('HH:mm:ss'))
        # 標準入出力はファイルへ直に繋ぐ (PowerShell のパイプを通すと日本語の台本が文字化けしうる)。
        $proc = Start-Process -FilePath $exe -ArgumentList $argLine -WorkingDirectory $repo -NoNewWindow -Wait -PassThru `
            -RedirectStandardInput $script -RedirectStandardOutput $stdout -RedirectStandardError $stderr
        $recs = if (Test-Path $jsonl) { @(Get-Content -Encoding utf8 $jsonl | Where-Object { $_.Trim() } | ForEach-Object { $_ | ConvertFrom-Json }) } else { @() }
        $accepted = @($recs | Where-Object { $_.accepted }).Count
        $failed = @($recs | Where-Object { $_.error }).Count
        $elapsed = [int]((Get-Date) - $t0).TotalSeconds
        Write-Host ("[done] {0}: exit={1} / {2} ターン (受理 {3}・失敗 {4}) / {5} 秒" -f $name, $proc.ExitCode, $recs.Count, $accepted, $failed, $elapsed)
        # 全ターンが認証で弾かれたら、鍵が違う。残りのパッケージも同じ結果になるので止める
        # (2026-12-01: さくらで 30 ターンすべてが 401 Invalid token だった。鍵は「UUID:シークレット」の形)。
        $auth = @($recs | Where-Object { $_.error -match 'status=(401|403)' }).Count
        if ($recs.Count -gt 0 -and $auth -eq $recs.Count) {
            Write-Host ("[stop] 全ターンが認証エラー: {0}" -f $recs[0].error) -ForegroundColor Red
            Write-Host '       API キーを確かめてください (さくら AI Engine は「UUID:シークレット」の形)。残りのパッケージは回しません。' -ForegroundColor Red
            break
        }
    }
}
finally {
    foreach ($v in $vars) { Restore-ProcessVar $v $saved[$v] }
    $key = $null
}

Write-Host ""
Write-Host "[出力] $OutDir"
Write-Host "[集計] python -I measure/spec35_phase_e/report.py `"$OutDir`""
