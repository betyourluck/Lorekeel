# CLAUDE — Lorekeel (旧名 Kataribe / 語り部)

クラウド LLM をナレーター、Rust の決定論エンジンを正本とした TRPG-GM。

## 北極星

**「忘れない・矛盾しない GM」。** 売りは無限の自由ではなく一貫性。buzz/karma は反指標。
LLM-GM の死因は文章力でなく忘却と矛盾 → LLM に状態の真実を持たせないことで構造的に断つ。

## アーキテクチャ — 三権分立

> LLM は提案し、エンジンが裁き、Memoria が覚え、シナリオが縛る。

- **エンジン（正本 / Rust `crates/gm_core`）**: HP/所持品/ダイス/フラグ/位置の唯一の真実。
  - `adjudicate(state, scenario, delta) -> Verdict`: **state を一切変えない純粋関数**。却下理由は構造化 `RejectReason`（文字列でなくデータ）で返し、文面は提示層が `localize(lang)` で生成（Ja/En、i18n の土台）。検証ルールはエンジン不変、文字列だけ分離。
  - `apply(...)`: 受理時のみ**原子的**に適用。1つでも不正 op があれば全体却下・state 無傷。
  - ダイスは seeded RNG（`RngState`）で決定論・監査可能。LLM は出目を持てない（op 構造上不可能）。
- **LLM（提案 / Rust `crates/llm_client`）**: `StateDelta { narration, ops }` を返す。`narration` の**本文**の内容は検証しない（LLMの領分。1 字も無い語りだけは却下）、`ops` は全件検証。spec 35 以降 `narration` は地の文と話者つき台詞の段の配列で、**話者だけは照合する**（その場にいない人物の台詞は却下。主人公の台詞は単騎では主人公の吹き出しで出し読み上げない・多人数で人が操作する人物の台詞は却下 = 2026-10-16 改訂）。
  - OpenAI 互換 chat/completions を `base_url`+`api_key` で抽象化。**tool-use 強制**（単一ツール `emit_delta`）で構造化出力。
  - `emit_delta` の schema は schemars が `gm_core::StateDelta` から**機械生成**（規格=実装の単一真実源・手書き禁止）。
  - `tool_choice` 非尊重サーバ向けに content のフェンス JSON フォールバックあり。パース失敗は `raw` を保持し再生成の燃料にする。
  - **裁定はしない**。messages 構築と `adjudicate` は上位（harness）の責務。
- **ターンループ（結線 / Rust `crates/harness`）**: 三権を 1 ターンに繋ぐ。`run_turn`: 提案 → `adjudicate` → `Accept` なら `apply`／`Reject` なら理由を messages に積んで再生成（最大N回、LocalAI `_self_repair_loop` 同型）。ループは `DeltaProposer` trait に対して書き、実 LLM とテスト用 fake を差し替えられる。
- **シナリオ（拘束 / `scenarios/*.yaml`）**: `Gate` 条件つきの場所グラフ。即興が筋から外れすぎないよう縛る。
- **Memoria（記憶）**: 伏線・キャラ性格の semantic recall。**可変世界状態は絶対に置かない**（曖昧な recall は「忘れる GM」を再現する）。

## 掟（Mandate）

- **データ・ファースト**: コードの前に `data_contract.yaml`（名詞）を凍結する。
- **PoC 必須**: バグ修正・新機能は Red→Green をテストで実証してから完了。推測修正は不可。
- **リサーチ先行**: 実装前に三点測量（既存コード grep / 仕様 / 記憶）。
- **撤去したら grep**: 機構・enum 値・フィールド・op を**撤去**したら、その名前で全台帳（`CLAUDE.md` / `docs/ledger/*.md` / `specs/*.md` / `data_contract.yaml` / doc comment / package_spec）を grep し、追従漏れを回収してから完了とする。**追加は書き足すので必ず目に入るが、撤去は既存節の読み直しを要求する**——この非対称が漏れの機序で、実測では回収を主題に据えたコミット（`89b9926`）ですら 3 箇所取りこぼした（2026-07-22 に `106b53c` で回収）。人の注意力でなく grep で発生させること。撤去した enum 値は**未知キー lint の射程外**（キーは既知で値が無効＝lint 到達前に serde が落ちる）なので、機械の網は代わりにならない。
- **提示層の修正にはマウントテスト**: `app/src/components` の不具合を直したら、spec 31 の「届く範囲」表で判定し、届くなら `*.mount.test.ts` を 1 本（修正を一時的に戻して Red を確かめてから）、届かないなら failures.md に射程外の理由を 1 行。手順は specs/31 Phase C の規律。
- **失敗時に謝罪しない**: 観察 → 仮説棄却 → 次の検証ステップの三段で進む。失敗は接地を深める信号。
- **層分け**: 仕様・契約はこの file 台帳（`data_contract.yaml` / README / docs）に書く。Memoria には蒸留した教訓・判断だけを残す。
- **台帳の置き場**: この CLAUDE.md は毎セッション自動で読み込まれる**索引**で、目安 30 KB 以内に保つ。機能の詳細と経緯は `docs/ledger/status.md`（spec があれば `specs/NN_*.md` が正）、リリースと配布の記録は `docs/ledger/releases.md`、罠は `failures.md`（`### N.` の番号見出しと目次の 1 行を必ず付ける。書き方は同ファイルの冒頭）、契約は `data_contract.yaml`（値は現行の型と不変条件だけ。経緯は `docs/ledger/data_contract_history.yaml` と specs へ。書き方は同ファイルの冒頭）に書き、ここの索引には**1 行だけ**足す。既存の行に追補を重ねて伸ばさない — 2026-12-01 に 587 KB まで膨らみ（1 項目 28 KB もあった）、書いてあるのに読まれない状態になっていた（同日、spec 30 の節に書いてあった「エピローグは gm に数える」を読み落として切り分けに時間をかけた）。

## 主要コマンド

```bash
cargo test --workspace            # PoC テスト (件数は「テスト数」節。app backend = cd app/src-tauri && cargo test / frontend = cd app && npm test + npm run build)
cargo clippy --workspace --all-targets  # lint
cargo run -p harness --bin play -- lint packages/<name>                 # 静的検分 (LLM ゼロ・キー不要)
cargo run -p harness --bin play -- edit packages/<name> scenarios/main.yaml "指示…" [--write]  # AI 編集 (spec 29、GUI と同じ道具とループ。--write で書く)
cargo run -p harness --bin play -- spec-vocab / spec-assemble           # 作者向け仕様の列挙・連結 (docs/package_spec)
```

## 現状（索引）

詳細は `docs/ledger/status.md` の同じ見出しを grep する（2026-12-01 にこの節の本文をそこへ移した）。仕様は `specs/NN_*.md` が正。
✅ 完了 / 🟡 残あり / ⬜ 保留・見送り。

### エンジン — 正本（`crates/gm_core`）

- ✅ 状態は閉世界（宣言したものだけ在る）: 数値 stats（四則は engine・境界 clamp・主人公も `{initial,min,max}` で宣言可）/ キャラ別 entities / 文字列 attributes / 所持品（キャラ別・`give_item`）/ 能力 skills / フラグ / presence
- ✅ authored 専権 op（LLM が出すと却下）: grant_skill / set_attribute / record_turn / set_presence / move_character / resolve_vote / roll_stat。トリガー等が書く専権フラグは LLM から真偽とも却下（#50）
- ✅ トリガー（edge-triggered・repeatable・連鎖・効果からの判定起動と場所移動）・禁忌 taboos・遅延イベント（record_turn / turns_since）
- ✅ 判定: 即興 check / challenge（成否・極・degree の帰結フラグと effects と narration と sound、requires / modifiers、entity 固定、max_per_turn、tier 閾値、複数ダイス×乗数）/ d100 ロールアンダー spec 16 / 式修正 spec 19 / 確定行動 spec 21
- 🟡 プレイヤーが振るダイス spec 18（開帳・プッシュ・差分買い・対決）— 残 = GUI と実 LLM の目視
- ✅ 裁定は逐次射影 spec 09（全帰結共通効果の射影・`broken_by` の名指し・却下理由は「何をすれば通るか」を語る）
- ✅ Gate: all / any / not / presence_is / stat_at_most ほか。goal は名前つき（title / hint / visible / epilogue_prompt）
- ✅ campaign: transition / reached / advance_campaign、フラグの三値持続 spec 02
- ✅ presence: present の明示宣言、同行者と来訪者（volatile）、move_character、`"*"` sentinel（cast / present）spec 04
- ✅ フラグ: 語彙提示・表示名・真化ターン、hidden_*（GM は見る秘密）と internal_*（帳簿）、flag_hints spec 03、前提の現在形接地
- ✅ 人狼盤面 spec 06（配役・秘匿属性・投票）
- ✅ lint: 未知キー（型から導出・バリアント別）、scenario lints（死んだ参照・行けない場所・present の幻キャラ ほか）、`play lint`
- ✅ アイテム取得様式 take、場所の表示名、本人未知の秘匿属性 hidden_attributes

### 語りと記憶（`crates/harness`）

- ✅ ターンループ run_turn（提案 → 裁定 → 却下なら理由を戻して再生成。`DeltaProposer` で fake と差し替え）
- ✅ 語りの接地: 未所持物の捏造 #23・情景の二度出し #27・発火ビートと判定結末の還流・移動の正本 #42・presence の接地・置き去り #49・山場を 1 判定で潰さない
- ✅ 記憶の層: Memoria 脚（伏線の recall・exact wins）/ 経緯ログ chronicle（GM の summary + 機械タグ・retrieval spec 08）/ あらすじ spec 10 / エピローグ spec 11 / 直前 K ターンの逐語（`LOREKEEL_RECENT_TURNS`）
- ✅ 既成事実 spec 20（ユーザーが宣言し GM が守る。GM の書き込みは撤去済み・facts_policy）
- 🟡 台詞と地の文の分離 spec 35（話者照合・吹き出し・キャラ別の声・空の語りの却下）— E-2 は 5 モデルで直すもの無し。残 = 弱いモデル枠の実測（見送り中・道具 `measure/spec35_phase_e/`）
- 🟡 一貫性検査 spec 32（Jev・開発者モードのみ・観測だけ）— 残 = 新しい問いでのベースライン
- ✅ 移動を語るターンに行き先の顔ぶれを見せる spec 39（`present_on_arrival`・出口の行に「着くと居る / ついて来ない」）
- ✅ 語りの言語 spec 40（package.yaml / シナリオの `language: ja|en`、無宣言なら UI の言語。1 本目の system の末尾に 1 節・あらすじとエピローグにも）
- ✅ 想起された伏線の役割 spec 41（memoria の `mode: hint | scene`・見せた場面は語り直させず、背景は引用せずに 1 ターン 1〜2 点だけ織り込む）
- 🟡 即興の設定の台帳 spec 42（GM が語りで決めた設定を別の役割で抽出し、鍵の比較で矛盾を照合する。Muse Memory の claim ledger が前例）— rev1 確定（Q1〜Q5 は推奨どおり）。Phase 0 の判定 = Phase A へ進む（2026-12-17、本物の矛盾は 2 件とも呼び方）。道具は `measure/spec42_phase0/`。rev2 確定（2026-12-18、Q6〜Q8 も推奨どおり）→ rev3（同日、査読 5 点に対応）→ Phase A 実装（同日、`harness/src/claims.rs`・開発者モードの台帳タブ）。残 = 実プレイでの観測と締め
- ⬜ 再開したときの「前回のところ」と「自分へのひとこと」 spec 44（プレイヤーの 1 行メモ。GM には渡さない）— rev1 確定（2026-12-25、5 点とも推奨どおり）・未実装
- ⬜ 語りを会話履歴へ spec 33 は保留（キャッシュ目的では畳んだ）/ Jev による語りの剪定は見送り（failures #106）
- ✅ 開発者モードのメタ質問 `<meta: …>`
- ✅ CLI `play`（`--package` は単発・campaign 両方、`--save` / `--resume`、`edit`、`build`、`lint`、`--observe`）

### LLM 接続（`crates/llm_client`）

- ✅ 統一ツール層 spec 12: canonical + 4 adapter（openai_compat / anthropic / gemini / responses = Perplexity・Meta）、道具の往復（spec 29 Phase A）
- ✅ 送り分け: max_completion_tokens と reasoning_effort（gpt-5 以降）・ToolMode と 400 からの降格・アグリゲータの `vendor/` 接頭辞・Opus 5.5 の tool_choice 降格と strict（#108・#118）・出力上限 OutputTruncated（#109）・拒否 Blocked（#61・#111）
- ✅ キャッシュ: Anthropic 多段 breakpoint と道具の往復の末尾キャッシュ（実測 87%）・Gemini 明示キャッシュ spec 13・入力キャッシュ最大化 spec 14・Grok sticky routing・健全性の警告・コンテキスト使用率の表示
- ✅ 弱いサーバ対応: no-tools JSON モード・CoT 除去・漏れマークアップ掃除・Grok の schema inline・Gemini の adapt_schema（oneOf / additionalProperties / type 配列 / thoughtSignature）
- ✅ LLM_EFFORT と出力上限を登録モデルごとに
- 🟡 ローカル LLM spec 43（試験的。`llama-server` を子プロセスで起こし、接続先 `local://…` の登録モデルにする。`crates/local_llm`・Fuseforks Spec 86 / 87 からの移植）— Phase E 済（MIT で出すことも了承済み）。配布版も確認済（2026-12-25、9B・RTX 2080 SUPER・3 ターン。語りの崩れは spec に記録）。残 = GM の適性の実測
- 🟡 利用量の計器 spec 30（役割 gm / summary / epilogue / editor / image_prompt、`usage.jsonl`、単価の取り込み）— 残 = 取り込みの実機確認

### アプリ（`app/`、Tauri 2 + Vue 3）

- ✅ 殻: backend が正本を握り frontend は view DTO を描く。パッケージ一覧（追加・新規作成・フォルダを開く・削除は三択）、セーブ/ロード spec 07（autosave + 5 スロット）
- ✅ 没入アセット spec 01（場所の背景・顔アイコン・イベント CG と image_hold・BGM/SE）、右ペイン（進行 / マップ spec 15 / あらすじ / 既成事実）、目標一覧、会話ログの保存、「最新へ」ボタン、シードリセット
- ✅ 設定: AI モデル（登録モデル・思考の深さ・出力上限・単価）、本文の文字サイズ、ライトテーマの減光カーブ、初回ナビ、macOS のタイトルバー、localStorage の settings.json ミラー、API キーは OS の資格情報ストア spec 34
- ✅ 読み上げ（WebSpeech / VOICEVOX / AivisSpeech / OpenAI 互換は backend 経由 spec 36、キャラ別の声）
- ✅ 挿絵 spec 24（OpenAI / Gemini / ComfyUI / Meta / xAI）・設定画集 spec 25・プロバイダ別プロファイル spec 26・参照ストックとプロンプト工房 spec 27・挿絵の履歴 spec 37
- 🟡 パッケージエディタ spec 28（CodeMirror・診断二層・補完・メディア）/ ✅ AI 編集 spec 29 / 🟡 AI でパッケージを組む spec 38 — 残 = 他モデルの実測・長いループの特定
- ✅ マウントテスト spec 31（`*.mount.test.ts` = happy-dom）
- ⬜ UI 磨き込み（複数キャラ表示・narration ストリーミング）

### 多人数・配布

- 🟡 複数同時プレイ spec 23（ホスト権威・入力窓・WebRTC 音声・ノックサーバー `knock/`・パッケージ中継）— 残 = Phase E（3 人 live）
- 🟡 書庫 spec 05（`lorekeel.outcasts.jp`・アプリ内取得）/ ✅ パッケージ更新 spec 17 / ✅ macOS の署名と公証 + Homebrew tap / ✅ winget（`Outcasts.Lorekeel`）/ ✅ 製品名 Lorekeel への改名（識別子 `jp.lorekeel.app`・旧データの移行）

## テスト数

- 2026-12-25: workspace **630**（gm_core 188 + harness 267 + play の bin 10 + 統合 2 + llm_client 119 + local_llm 44、live は ignored）/ app backend **104**（ignored 13）/ frontend **299**（unit + mount）。local_llm のサーバーのテストは PATH に python が無いと飛ばす（緑のまま）。
- 数える手順は 3 本: `cargo test --workspace` / `cd app/src-tauri && cargo test` / `cd app && npm test`。**frontend は `npm run build`（vue-tsc）も走らせる** — vitest は型検査をしない（2026-09-21 に vitest 緑のまま vue-tsc が落ちていた）。
- テストを足した回はここを書き換える（足した回に数を直さないのが前科のある穴）。これまでの内訳の推移は `docs/ledger/status.md` の「合計」の行。

## 運用の要点

- **データの場所**（Windows）: `%APPDATA%\jp.lorekeel.app\` — `saves/`（パッケージパスの FNV 16 桁）・`packages/`・`logs/usage.jsonl`（利用量、1 リクエスト 1 行）・`logs/build.jsonl`（組み立て）・`.env`（非秘密の設定）・`settings.json`（localStorage の写し）。API キーは OS の資格情報ストア（サービス名 `jp.lorekeel.app`）。
- **コードの置き場**（2026-12-01 に分割）: gm_core の裁定は `engine/`（adjudicate / apply / contest / decision、テストは `engine/tests/` の主題別）・app backend の command は `src/commands/` の領域別（view DTO は `views.rs`）・設定画面は `components/settings/`。古い記録の `engine.rs` / `lib.rs:NNNN` / `SettingsDialog.vue` の読み替えは status.md「巨大ファイルの分割」。
- **作者向け仕様**: 正本は `docs/package_spec/`（断片 + `index.yaml`、Gate と op の表は型から生成）。サイト版 `docs/package_spec.md` は `play spec-assemble` の連結で、鮮度はテストが固定（`UPDATE_PACKAGE_SPEC=1` で作り直す）。
- **リリース**（版ごとの記録と細部は `docs/ledger/releases.md`）: タグ push はユーザー → CI 3 OS → ノートを英 → 日で当てて publish → cask → winget。
  - publish の前に `gh api repos/betyourluck/Lorekeel/releases` で**同じタグの draft が 1 つ・アセット 7 本**かを数える（`gh release view` は 1 件しか返さない。v0.7.7 で draft が 2 つできた）。
  - draft への PATCH には `tag_name` と `target_commitish` を必ず一緒に送り、当てた後は本文・tag_name・アセット数を読み戻す（本文だけの PATCH で `untagged-…` に化けた）。
  - ノートは利用者から見える変化だけ。画面の名前は `messages.ts` の両言語と突き合わせる。
  - cask（`D:\Github\homebrew-tap`）: version と sha256（release API の digest）だけを差し替え、verify-cask を `cask=lorekeel` で走らせる（無指定だと別の cask を検証して緑になる）。
  - winget: `wingetcreate update --out` → `InstallerLocale` と `Documentations`（空の Wiki）を **submit の前に**外す → `winget validate` → submit。ProductCode は新しい MSI から読み、UpgradeCode は `{6C3F3B38-…}` のまま（productName を変えると変わる＝触らない）。
- **環境の罠**: Windows PowerShell に渡す `.ps1` は ASCII で書く（日本語のコメントで引数が空になった）・PowerShell 7 の COM の `InvokeMember` は MSI を読めない（Windows PowerShell で読む）・`python -I` は `PYTHONIOENCODING` を無視する（`sys.stdout.reconfigure`）・Bash の heredoc ではバックスラッシュのエスケープが半減しうる（エスケープを含む編集はスクリプトファイルから）・CSP は配布ビルドでだけ効く（dev では Vite が画面を配る）・Red の確認で壊したファイルを戻したら更新時刻を進める（cargo が変更なしと見る）。
- **Memoria**: session は `kataribe`。仕様と経緯はこの台帳が正で、Memoria には蒸留した教訓と Resume Key の索引だけを書く。
- 配布仕様の写しがoutcastのリポジトリにあります。outcast\kataribe\frontend\public\package_spec.md 仕様を変えたときはこちらの修正をしなければならないので報告してください。

## ルーツ

LocalAI（`D:/Github/LocalAI`、廃棄）から摘出: `llm_client` / SSE ストリーミング骨格 / HybridMemory / Tauri UI 殻。
中核（正本・シナリオ脊椎）は新規。詳細な判断経緯は LocalAI のコードと本台帳を参照。
