# 共有前かんたんチェック

表計算（.xlsx）・プレゼン（.pptx）・文書（.docx）ファイルを人に渡す前に、残っている作成者の名前・フォルダの場所・隠したシートや行・発表者ノート・コメント・変更履歴などを一覧にし、消せるものは消した「共有用のコピー」を作る Windows アプリ（Tauri 2）。

- ファイルは ZIP として開いて中の XML を読むだけ。展開してディスクに書くことはしない。読む量には上限がある
- 元のファイルには触らない。コピーは同じフォルダに「（元の名前）_共有用.拡張子」で作り、作ったあと読み直して確かめる
- ネットワークには接続しない

## 開発

```
npm ci
npm run dev           # 画面を開く
npm test              # ライセンス一覧の鮮度 + 画面の部品と商標の決まり + Rust のテスト
npm run test:office   # 実物の Office で作ったファイルで確かめる（Excel・PowerPoint・Word が要る）
npm run build         # src-tauri/target/release/share-check.exe
npm run build:msix -- -Version 0.1.0   # Store 用 MSIX（store/msix.json に Partner Center の値が要る）
npm run licenses      # 依存を変えたら打ち直す
```

## ファイル

| 場所 | 中身 |
|---|---|
| src-tauri/src/office.rs | 調べる・消したコピーを作る |
| src-tauri/src/xml.rs | XML を読む・書き換える道具 |
| src-tauri/src/lib.rs | 画面から呼ぶコマンド |
| src/ | 画面（view.js が表示の組み立て、app.js が動き） |
| store/ | MSIX のひな形・スクリーンショット |

## オープンソースとして

共有前かんたんチェックは [MIT ライセンス](LICENSE)のオープンソース ソフトウェアです。著作権は株式会社ハシトシステムにあります。

- 入手: [Microsoft Store](https://apps.microsoft.com/detail/9P4F557075W8)（無料・自動で更新）か、[GitHub の Releases](https://github.com/hashito/share-check/releases/latest) の ZIP。ZIP は展開して `share-check.exe` を起動します（インストール不要・自動更新なし）
- 不具合の報告・要望は GitHub の Issues へ。直してくれる場合は Pull Request を歓迎します（大きな変更は先に Issue で相談してください）
- セキュリティの問題は Issues に書かず、GitHub の「Security」→「Report a vulnerability」から知らせてください
- MIT ライセンスが許すのはコードの利用です。アプリの名前とアイコンは、改変版を配るときは別のものに変えてください
- 無保証です。文中の他社の製品名・会社名は各社の商標で、このアプリは各社とは関係がありません

English: This app is open source under the MIT License. Issues and pull requests are welcome in Japanese or English.
