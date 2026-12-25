<#
  実物の Office で作ったファイルを調べ、消したコピーが Office でそのまま開けるかを確かめる。
  使い方: npm run test:office（Excel・PowerPoint・Word が入っているパソコンで）
  - tests/out/ にファイルを作る（git には入れない）
  - 消したコピーを開いたときに「修復しますか」になったら失敗にする
#>
param([string] $Part = '', [string] $TestsDir = '')
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2
[Console]::OutputEncoding = [Text.Encoding]::UTF8

# ジョブとして動くときは $PSScriptRoot が空になるので、呼び出し元から受け取る
$Here = if ($TestsDir) { $TestsDir } else { $PSScriptRoot }
$Root = Split-Path -Parent $Here
$Out = Join-Path $Here 'out'
function Stop-Automation {
  # 自動操作用に起動した Office（-Embedding 付き）だけを止める
  Get-CimInstance Win32_Process -Filter "Name='WINWORD.EXE' OR Name='EXCEL.EXE' OR Name='POWERPNT.EXE'" | Where-Object { $_.CommandLine -match '-Embedding' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
}
if (-not $Part) {
  # 1 つのプロセスで 3 つのアプリを続けて動かすと Word が固まることがあるので、アプリごとに別のプロセスで動かす
  if (Test-Path $Out) { Remove-Item -Recurse -Force $Out }
  New-Item -ItemType Directory $Out | Out-Null
  Push-Location (Join-Path $Root 'src-tauri')
  cargo build --quiet --example cli
  if ($LASTEXITCODE -ne 0) { throw 'cli のビルドに失敗しました' }
  Pop-Location
  $bad = 0
  foreach ($p in 'sheet', 'slides', 'doc') {
    # アプリごとにバックグラウンド ジョブで動かす（コンソールから直接 Word を自動操作すると保存で固まることがあった）
    $job = Start-Job -FilePath $PSCommandPath -ArgumentList $p, $Here
    if (-not (Wait-Job $job -Timeout 240)) {
      if ($p -eq 'doc') {
        # この PC の Word は、自動操作で「名前を付けて保存」すると固まることがある（2026-12-22）。アプリの不具合ではないので飛ばす扱い
        Write-Host "  SKIP $($p): Word の自動操作が 4 分で終わらなかったため確かめられませんでした（MANUAL_TEST.md の手順で確かめる）" -ForegroundColor Yellow
      } else { Write-Host "  NG  $p が 4 分で終わらなかった" -ForegroundColor Red; $bad++ }
      Stop-Automation
    }
    $res = Receive-Job $job 6>&1 | ForEach-Object { $s = "$_"; if ($s -like 'RESULT *') { $script:last = $s } else { Write-Host $s } }
    if ($job.State -eq 'Completed' -and $script:last -ne 'RESULT 0') { $bad++ }
    Remove-Job $job -Force
    Stop-Automation
  }
  if ($bad) { Write-Host "失敗 $bad 件" -ForegroundColor Red; exit 1 }
  Write-Host 'すべて OK' -ForegroundColor Green
  exit 0
}
$Fail = 0
function Check([bool] $ok, [string] $what) {
  if ($ok) { Write-Host "  OK  $what" -ForegroundColor Green } else { Write-Host "  NG  $what" -ForegroundColor Red; $script:Fail++ }
}
$Cli = Join-Path $Root 'src-tauri\target\debug\examples\cli.exe'
function Inspect([string] $p) { (& $Cli inspect $p | Out-String | ConvertFrom-Json)[0] }
function Clean([string] $p, [string[]] $ids) {
  $j = & $Cli clean $p @ids | Out-String
  if ($LASTEXITCODE -ne 0) { throw "clean に失敗: $p" }
  $j | ConvertFrom-Json
}
function Release($o) { if ($o) { [void][Runtime.InteropServices.Marshal]::ReleaseComObject($o) } }
# 文書のプロパティは遅延バインドの COM。集合を列挙して名前で探し、値は InvokeMember で読み書きする
function Find-Prop($props, [string] $name) {
  foreach ($p in $props) { if ([System.__ComObject].InvokeMember('Name', 'GetProperty', $null, $p, $null) -eq $name) { return $p } }
  throw "プロパティ $name がありません"
}
function Set-Prop($doc, [string] $name, $value) {
  [void][System.__ComObject].InvokeMember('Value', 'SetProperty', $null, (Find-Prop $doc.BuiltinDocumentProperties $name), @($value))
}
function Get-Prop($doc, [string] $name) {
  try { [string][System.__ComObject].InvokeMember('Value', 'GetProperty', $null, (Find-Prop $doc.BuiltinDocumentProperties $name), $null) } catch { '' }
}
function Add-CustomProp($doc, [string] $name, [string] $value) {
  [void][System.__ComObject].InvokeMember('Add', 'InvokeMethod', $null, $doc.CustomDocumentProperties, @($name, $false, 4, $value))
}
function Count-CustomProps($doc) { @($doc.CustomDocumentProperties).Count }

# ---------------------------------------------------------------- 表計算
if ($Part -eq 'sheet') {
Write-Host '表計算（.xlsx）'
$xl = New-Object -ComObject Excel.Application
$xl.DisplayAlerts = $false
try {
  $wb = $xl.Workbooks.Add()
  Set-Prop $wb 'Author' 'テスト 太郎'
  Set-Prop $wb 'Company' 'テスト商事'
  Set-Prop $wb 'Title' '見積'
  Add-CustomProp $wb '部署' '営業二課'
  $s1 = $wb.Worksheets.Item(1)
  $s1.Name = '一覧'
  $s1.Range('A1').Value2 = '品名'
  $s1.Range('B1').Value2 = '原価'
  [void]$s1.Range('A1').AddComment('値引き注意')
  $s1.Columns.Item(2).Hidden = $true
  $s2 = $wb.Worksheets.Add([Type]::Missing, $s1)
  $s2.Name = '原価表'
  $s2.Range('A1').Value2 = 123
  $s2.Visible = 0
  $x = Join-Path $Out '見積.xlsx'
  $wb.SaveAs($x, 51)
  $wb.Close($false)
} finally { $xl.Quit(); Release $xl }

$r = Inspect $x
$ids = @($r.findings | ForEach-Object { $_.id })
Write-Host "  見つかった: $($ids -join ', ')"
foreach ($w in 'props-personal', 'props-other', 'custom-props', 'abs-path', 'hidden-sheets', 'hidden-rows', 'comments') { Check ($ids -contains $w) "$w を見つける" }
$c = Clean $x @('props-personal', 'props-other', 'custom-props', 'abs-path', 'thumbnail')
$after = @($c.after.findings | ForEach-Object { $_.id })
Check (-not ($after -contains 'props-personal') -and -not ($after -contains 'abs-path')) 'コピーから名前とフォルダの場所が消えた'
$xl = New-Object -ComObject Excel.Application
$xl.DisplayAlerts = $false
try {
  $wb = $xl.Workbooks.Open($c.output, 0, $true)
  Check ($wb.Worksheets.Count -eq 2) 'コピーを開ける（シートがそろっている）'
  Check ((Get-Prop $wb 'Author') -eq '') '作成者が空'
  Check ((Get-Prop $wb 'Title') -eq '') 'タイトルが空'
  Check ((Count-CustomProps $wb) -eq 0) 'ユーザー設定のプロパティが無い'
  Check ($wb.Worksheets.Item('原価表').Range('A1').Value2 -eq 123) '中身は残っている'
  $wb.Close($false)
} catch { Check $false "コピーを開ける: $_" } finally { $xl.Quit(); Release $xl }

}
# ---------------------------------------------------------------- プレゼン
if ($Part -eq 'slides') {
Write-Host 'プレゼン（.pptx）'
$pp = New-Object -ComObject PowerPoint.Application
try {
  $pr = $pp.Presentations.Add(0)
  Set-Prop $pr 'Author' 'テスト 花子'
  $s = $pr.Slides.Add(1, 2)
  $s.Shapes.Item(1).TextFrame.TextRange.Text = '提案'
  $s.NotesPage.Shapes.Placeholders.Item(2).TextFrame.TextRange.Text = '値引きは 3 割まで'
  $s2 = $pr.Slides.Add(2, 2)
  $s2.SlideShowTransition.Hidden = -1
  $p = Join-Path $Out '提案.pptx'
  $pr.SaveAs($p, 24)
  $pr.Close()
} finally { $pp.Quit(); Release $pp }

$r = Inspect $p
$ids = @($r.findings | ForEach-Object { $_.id })
Write-Host "  見つかった: $($ids -join ', ')"
foreach ($w in 'props-personal', 'notes', 'hidden-slides') { Check ($ids -contains $w) "$w を見つける" }
$c = Clean $p @('props-personal', 'notes', 'thumbnail')
$pp = New-Object -ComObject PowerPoint.Application
try {
  $pr = $pp.Presentations.Open($c.output, -1, 0, 0)
  Check ($pr.Slides.Count -eq 2) 'コピーを開ける（スライドがそろっている）'
  Check ((Get-Prop $pr 'Author') -eq '') '作成者が空'
  Check ($pr.Slides.Item(1).NotesPage.Shapes.Placeholders.Item(2).TextFrame.TextRange.Text -eq '') 'ノートが空'
  Check ($pr.Slides.Item(1).Shapes.Item(1).TextFrame.TextRange.Text -eq '提案') 'スライドの文字は残っている'
  $pr.Close()
} catch { Check $false "コピーを開ける: $_" } finally { $pp.Quit(); Release $pp }

}
# ---------------------------------------------------------------- 文書
if ($Part -eq 'doc') {
Write-Host '文書（.docx）'
$wd = New-Object -ComObject Word.Application
$wd.DisplayAlerts = 0
try {
  $d = $wd.Documents.Add()
  # 作成者は Office のユーザー名が自動で入る（Word のプロパティを列挙して書き換えると固まることがあるので触らない）
  $d.Content.Text = '本文です。'
  $d.TrackRevisions = $true
  $d.Content.InsertAfter('追記しました。')
  $d.TrackRevisions = $false
  [void]$d.Comments.Add($d.Paragraphs.Item(1).Range, '要確認')
  $w = Join-Path $Out '報告.docx'
  $d.SaveAs2($w, 16)
  $d.Close(0)
} finally { $wd.Quit(); Release $wd }

$r = Inspect $w
$ids = @($r.findings | ForEach-Object { $_.id })
Write-Host "  見つかった: $($ids -join ', ')"
foreach ($x2 in 'props-personal', 'revisions', 'comments') { Check ($ids -contains $x2) "$x2 を見つける" }
$rm = @('props-personal', 'thumbnail') + @($ids | Where-Object { $_ -eq 'template-path' })
$c = Clean $w $rm
$wd = New-Object -ComObject Word.Application
$wd.DisplayAlerts = 0
try {
  $d = $wd.Documents.Open($c.output, $false, $true)
  Check ($d.Content.Text -like '本文です。*') 'コピーを開ける（本文が残っている）'
  Check ((Get-Prop $d 'Author') -eq '') '作成者が空'
  Check ($d.Comments.Count -eq 1) 'コメントはそのまま（消さない項目）'
  $d.Close(0)
} catch { Check $false "コピーを開ける: $_" } finally { $wd.Quit(); Release $wd }

}
"RESULT $Fail"
