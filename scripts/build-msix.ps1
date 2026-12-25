<#
  Microsoft Store に出す MSIX を作る
  使い方: npm run build:msix              （Store 提出用。store/msix.json に Partner Center の値が要る）
          npm run build:msix -- -LocalTest （この PC で試す用。ID をテスト用の値にする）
  - 先に npm run build（src-tauri/target/release/share-check.exe を作る）
  - 出力: src-tauri/target/msix/ に .msix と、展開したままのフォルダ（layout）
  - Store 提出用の .msix は署名しない（Store が Microsoft の証明書で署名し直す）
#>
param(
  [switch] $LocalTest,
  [string] $Version = ''
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2
[Console]::OutputEncoding = [Text.Encoding]::UTF8

$Root = Split-Path -Parent $PSScriptRoot
$Exe = Join-Path $Root 'src-tauri\target\release\share-check.exe'
$Icon = Join-Path $Root 'src-tauri\icons\icon.png'
$Template = Join-Path $Root 'store\msix\AppxManifest.template.xml'
$Out = Join-Path $Root 'src-tauri\target\msix'
$Layout = Join-Path $Out $(if ($LocalTest) { 'layout-localtest' } else { 'layout' })

if (-not (Test-Path $Exe)) { throw "見つかりません: $Exe （先に npm run build を打ってください）" }
$MakeAppx = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\*\x64\makeappx.exe' -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
if (-not $MakeAppx) { throw 'makeappx.exe がありません。Windows SDK を入れてください' }

$cfg = Get-Content (Join-Path $Root 'store\msix.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$conf = Get-Content (Join-Path $Root 'src-tauri\tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
if (-not $Version) { $Version = $conf.version }
# MSIX の版は 4 つの数字。Store では 4 つ目は 0 にする決まり
$parts = @($Version.Split('.') | ForEach-Object { [int]$_ })
while ($parts.Count -lt 4) { $parts += 0 }
if ($parts[3] -ne 0) { throw "4 つ目の数字は 0 にしてください（$Version）" }
$MsixVersion = ($parts[0..3] -join '.')
if (-not $PSBoundParameters.ContainsKey('Version') -and ($cfg.PSObject.Properties.Name -contains 'version') -and $cfg.version -ne $MsixVersion) {
  throw "store/msix.json の version（$($cfg.version)）と tauri.conf.json の version（$MsixVersion）が違います"
}

if ($LocalTest) {
  $id = @{ IdentityName = 'HashitoSystem.ShareCheck.LocalTest'; Publisher = 'CN=ShareCheckLocalTest'; PublisherDisplayName = 'ローカルテスト' }
} else {
  if ($cfg.identityName -like 'TODO*' -or $cfg.publisher -like '*TODO*' -or $cfg.publisherDisplayName -like 'TODO*') {
    throw 'store/msix.json に Partner Center の「製品 ID」の値を入れてください（試すだけなら -LocalTest）'
  }
  $id = @{ IdentityName = $cfg.identityName; Publisher = $cfg.publisher; PublisherDisplayName = $cfg.publisherDisplayName }
}

# ---------- 並べる ----------
if (Test-Path $Layout) { Remove-Item -Recurse -Force $Layout }
New-Item -ItemType Directory -Force (Join-Path $Layout 'Assets') | Out-Null
Copy-Item $Exe (Join-Path $Layout 'share-check.exe')

# アイコン: 512px のアプリアイコンから、タイルの大きさに合わせて作る（横長タイルは中央に置く）
Add-Type -AssemblyName System.Drawing
$src = [Drawing.Image]::FromFile($Icon)
function Save-Asset([string] $name, [int] $w, [int] $h, [double] $scale = 1.0) {
  $bmp = New-Object Drawing.Bitmap $w, $h
  $g = [Drawing.Graphics]::FromImage($bmp)
  $g.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $g.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::HighQuality
  $g.PixelOffsetMode = [Drawing.Drawing2D.PixelOffsetMode]::HighQuality
  $g.Clear([Drawing.Color]::Transparent)
  $s = [int][Math]::Round([Math]::Min($w, $h) * $scale)
  $g.DrawImage($src, [int](($w - $s) / 2), [int](($h - $s) / 2), $s, $s)
  $g.Dispose()
  $bmp.Save((Join-Path $Layout "Assets\$name"), [Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
}
try {
  Save-Asset 'StoreLogo.png' 50 50
  Save-Asset 'Square44x44Logo.png' 44 44
  Save-Asset 'Square71x71Logo.png' 71 71 0.8
  Save-Asset 'Square150x150Logo.png' 150 150 0.66
  Save-Asset 'Wide310x150Logo.png' 310 150 0.66
  Save-Asset 'Square310x310Logo.png' 310 310 0.66
  # タスクバー・スタートメニュー・Alt+Tab 用。targetsize が無いと Windows は 44px を
  # アクセントカラーの「プレート」に載せて描くので、角丸の透けた四隅にその色が出る
  # （2026-11-23「端っこが赤い」）。unplated（ダーク）と lightunplated（ライト）を両方置く
  foreach ($t in 16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256) {
    Save-Asset "Square44x44Logo.targetsize-$t.png" $t $t
    Save-Asset "Square44x44Logo.targetsize-${t}_altform-unplated.png" $t $t
    Save-Asset "Square44x44Logo.targetsize-${t}_altform-lightunplated.png" $t $t
  }
} finally { $src.Dispose() }

$esc = { param($s) [Security.SecurityElement]::Escape([string]$s) }
$xml = [IO.File]::ReadAllText($Template)
$xml = $xml.Replace('{{IdentityName}}', (& $esc $id.IdentityName)).Replace('{{Publisher}}', (& $esc $id.Publisher)).Replace('{{PublisherDisplayName}}', (& $esc $id.PublisherDisplayName))
$xml = $xml.Replace('{{Version}}', $MsixVersion)
if ($xml -match '\{\{[A-Za-z]+\}\}') { throw 'マニフェストに埋めていない {{…}} が残っています' }
[IO.File]::WriteAllText((Join-Path $Layout 'AppxManifest.xml'), $xml, (New-Object Text.UTF8Encoding $false))

# 言語ごとの表示名と説明（マニフェストの ms-resource:AppDisplayName / AppDescription）。
# Strings/<言語>/Resources.resw を置いて resources.pri に入れ、入れたら .resw はパッケージから外す
$Langs = @('ja-JP', 'en-US')
foreach ($lang in $Langs) {
  $loc = $cfg.localized.$lang
  if (-not $loc -or -not $loc.displayName -or -not $loc.description) { throw "store/msix.json の localized.$lang に displayName と description を入れてください" }
  $dir = Join-Path $Layout "Strings\$lang"
  New-Item -ItemType Directory -Force $dir | Out-Null
  $resw = @"
<?xml version="1.0" encoding="utf-8"?>
<root>
  <resheader name="resmimetype"><value>text/microsoft-resx</value></resheader>
  <resheader name="version"><value>2.0</value></resheader>
  <resheader name="reader"><value>System.Resources.ResXResourceReader, System.Windows.Forms, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089</value></resheader>
  <resheader name="writer"><value>System.Resources.ResXResourceWriter, System.Windows.Forms, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089</value></resheader>
  <data name="AppDisplayName" xml:space="preserve"><value>$(& $esc $loc.displayName)</value></data>
  <data name="AppDescription" xml:space="preserve"><value>$(& $esc $loc.description)</value></data>
</root>
"@
  [IO.File]::WriteAllText((Join-Path $dir 'Resources.resw'), $resw, (New-Object Text.UTF8Encoding $false))
}

# 修飾子付きのアセット（targetsize-NN）と言語ごとの文字は resources.pri が無いと使われない
$MakePri = Join-Path $MakeAppx.DirectoryName 'makepri.exe'
if (-not (Test-Path $MakePri)) { throw 'makepri.exe がありません。Windows SDK を入れてください' }
$PriConfig = Join-Path $Out 'priconfig.xml'
& $MakePri createconfig /cf $PriConfig /dq ($Langs -join '_') /pv 10.0.0 /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw "makepri createconfig が失敗しました（$LASTEXITCODE）" }
& $MakePri new /pr $Layout /cf $PriConfig /of (Join-Path $Layout 'resources.pri') /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw "makepri new が失敗しました（$LASTEXITCODE）" }
Remove-Item -Recurse -Force (Join-Path $Layout 'Strings')

# ---------- 包む ----------
$name = '{0}_{1}_x64{2}.msix' -f 'ShareCheck', $MsixVersion, $(if ($LocalTest) { '_localtest' } else { '' })
$msix = Join-Path $Out $name
if (Test-Path $msix) { Remove-Item -Force $msix }
$log = & $MakeAppx.FullName pack /d $Layout /p $msix /o 2>&1
if ($LASTEXITCODE -ne 0) { throw "makeappx が失敗しました`n$($log -join "`n")" }
Write-Host "MSIX を作りました: $msix（版 $MsixVersion、$([Math]::Round((Get-Item $msix).Length / 1MB, 2)) MB）" -ForegroundColor Green
Write-Host "展開したフォルダ: $Layout"
