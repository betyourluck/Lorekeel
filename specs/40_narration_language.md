# spec 40 — 語りの言語

**Status**: **rev0 草案（2026-12-02 起草）**。下の Q1〜Q4 をユーザーの決定待ち。実装は決定の後。

## 動機

GM は**どの言語で語るかを一度も告げられていない**。spec 35 Phase E の E-2 本走（2026-12-01〜02、台本は 3 本とも同じ）で、
英語のパッケージ `station_of_sand_girl_en`（`D:\語り部\`、repo の外）の語りがモデルによって割れた。

| モデル | 10 ターンの語りの段（地の文と台詞。ビートは除く） | うち日本語の段 |
|---|---|---|
| gpt-6-luna | 22 | **22** |
| grok-4.7 | 43 | 0 |
| muse-spark-1.3 | 40 | 0 |

- gpt-6-luna は地の文も Sayo の台詞も全部日本語で書いた（`Sayo「こんにちは、旅の人。ここは砂の駅です。…」`）。
  パッケージの本文・ビート（`✦ Hello. Did you also get lost …`）・プレイヤーの行動文はどれも英語なので、**画面で 2 言語が混ざる**。
- 経緯ログの summary も日本語になった（`主人公は列車を降り、…／出来事: Hello. Did you also get lost …`）。summary はあらすじとエピローグの素材なので、混ざりは後段へも流れる。
- 出典: `measure/spec35_phase_e/out/gpt6-20261202-031957/`（git の外）。数え方 = `*.read.txt` の `  | ` の行からビートを除き、かな・漢字を含む行を数えた。

語りの言語をモデルの推測に任せている。6,000 字ほどの日本語の GM_SYSTEM と英語の盤面のどちらに寄るかはモデルが決めている。
「LLM に状態の真実を持たせない」の北極星から見ると、語りの言語もパッケージ（作者）か設定（プレイヤー）が決めるもので、モデルが推測するものではない。

## 接地（2026-12-02 コード実読）

| 事実 | 場所 |
|---|---|
| `GM_SYSTEM` は日本語で、語りの言語の指示が無い | `crates/harness/src/prompt.rs` `GM_SYSTEM` |
| 1 本目の system = （dev なら `DEV_META`）+ `GM_SYSTEM` + `scenario_brief`。多人数なら `run_turn` が末尾に `party_note` を足す。セッション中は byte 不変 = 安定プレフィックス（キャッシュの第一段）| `prompt::gm_system_prompt` / `turn.rs` `run_turn` |
| user 発話は `state_brief` から始まり、毎ターン byte 0 から変わる（キャッシュに乗らない）| `turn.rs` `run_turn` |
| `Lang` = `Ja` / `En`（serde は `ja` / `en`）。使い道は却下理由の `localize` だけ | `crates/gm_core/src/reason.rs` |
| `run_turn` は既に `lang: Lang` を受けている。使うのは LLM へ戻す却下理由（`rejection_feedback`）だけ | `turn.rs` |
| アプリ: UI の言語（localStorage `kataribe.lang`）→ `new_game` / `resume_game` / `load_slot` の `lang` 引数 → `session.lang`。引数が無ければ `LOREKEEL_LANG`、それも無ければ日本語。CLI は `LOREKEEL_LANG` だけ | `app/src/stores/game.ts` / `app/src-tauri/src/commands/game.rs` / `crates/harness/src/main.rs` `lang_from_env` |
| `PackageManifest` にも `Scenario` にも言語の欄は無い。`docs/package_spec/` にも記述が無い（grep 0 件）| `crates/harness/src/package.rs` / `crates/gm_core/src/spine.rs` |
| 先例: `facts_policy` / `image_style` は scenario の欄 + package.yaml の宣言が全モジュールを上書き（セッション単位）| `package::inject_package` |
| 未知キー lint は型から既知キーを導くので、欄を足せば自動で追従する | `package::manifest_lints` / `gm_core::unknown_key_lints` |
| あらすじ（`SynopsisRequest::system_prompt`）とエピローグ（`EpilogueRequest::system_prompt`）の指示も日本語固定で、言語の指示が無い。どちらもプレイヤーが読む | `crates/harness/src/synopsis.rs` / `epilogue.rs` |
| spec 23 は「卓の言語 = ホストの言語（GM の語り・却下理由・システム文）」と書いたが、語りの分は実装が無い（「卓の言語」の表示も無い）| `specs/23_multiplayer.md`「言語」 |
| 作者が書いた文字列（ビート・場所と出口の名前・アイテム・ゴールの題・人物名）はパッケージの言語のまま画面に出る。エンジンは訳さない | — |

最後の行が判断の軸になる。**パッケージと違う言語で語らせると、ビートや名前との混ざりは必ず起きる。**

## 決めること

### Q1. 語りの言語はどこから来るか

| 案 | 内容 | 英語のパッケージ・UI は日本語 | 日本語のパッケージ・UI は英語 |
|---|---|---|---|
| A | パッケージの欄（`language: en`）だけ。無宣言なら今と同じ（指示しない）| 宣言すれば英語。無宣言なら今と同じくモデル次第 | 無宣言ならモデル次第 |
| B | UI（ホスト）の言語だけ（spec 23 の字面どおり）| **日本語**（今回の混ざりがそのまま残る）| 英語（ビートは日本語で混ざる）|
| **C（推奨）** | パッケージの欄。無宣言なら UI の言語 | 宣言すれば英語。無宣言なら日本語 | 宣言（`ja`）すれば日本語。無宣言なら英語 |
| D | 無宣言ならパッケージの本文の文字種から推し量る | 英語 | 日本語 |

- **C を推す理由**: パッケージの言語が分かっているなら、それで語るのが混ざらない唯一の道（上の接地の最後の行）。
  分からない（無宣言）なら、プレイヤーが読める言語として UI の言語がいちばん確か。無宣言の卓では spec 23 の「卓の言語 = ホストの言語」と一致する。
  A と違い、どの卓でも語りの言語が決まる（モデルの推測が残らない）。
- **どの案でも、今回のパッケージは `language: en` の 1 行が要る**（D を除く）。`station_of_sand_girl_en` は repo の外にあるので、書き足すかどうかはユーザーが決める。
- D は推奨しない: 推測で、データ・ファーストに反する。日本語の本文に英語の id が混ざる普通のパッケージで迷う。
- 同梱の 4 本（`packages/` の dice_trial / escape / friday_lemmon / lakeside_manor）は本文が日本語なので、C を採るなら `language: ja` を書き足す（UI を英語にした人にも、ビートと揃った日本語で出す）。書き足さなければ、英語の UI では英語の語りに日本語のビートが混ざる。

### Q2. GM への伝え方

| 案 | 置き場 | キャッシュ | 効き |
|---|---|---|---|
| **(i)（推奨）** | 1 本目の system の**末尾**（`scenario_brief` と `party_note` の後）に 1 行 | 解決した言語はセッション中に変わらない（パッケージは固定、`lang` も `new_game` / 再開で決まる）ので byte 不変。前方の `GM_SYSTEM` の共有部分も動かない。導入した版の最初の 1 回だけ外れる | system の中ではいちばん後ろ |
| (ii) | 毎ターンの user（「# プレイヤーの行動」の直前）に 1 行 | user はもともと byte 0 から変わるので外れない。毎ターン 30 トークンほど増える | 生成にいちばん近い |
| (iii) | (i) と (ii) の両方 | (ii) と同じ | いちばん強い |

- **推奨は (i) から入り、実測で足りなければ (ii) を足す**（下の Phase C の判断基準）。どちらもキャッシュは壊さない。
  (ii) の毎ターンの増分は小さいが、まず 1 箇所で効くかを確かめる。
- 1 行は**その言語で**書く（英語なら英語）。日本語の規律の中に英語の 1 行があると、出力の言語の指示として際立つ。中身は 3 点:
  地の文・台詞・summary をその言語で書く / 規律が日本語でも従う / id（speaker・ops）は書き換えない。
  - ja: `- **語りの言語: 日本語。** 地の文・台詞・summary はすべて日本語で書く。`
  - en: `- **Narration language: English.** Write every narration segment, every line of dialogue and the summary in English, even though these instructions are in Japanese. Keep ids (speaker, ops) exactly as given.`
- **日本語でも 1 行を出す**（推奨）。仕組みを 1 つにし、日本語のパッケージが英語に寄るモデルにも同じ形で効かせる。
  代わりに日本語の卓の system も 1 行ぶん変わる。既存のテスト 1 本（単騎の system が多人数の機構で 1 バイトも変わらない）は、比べる相手に同じ 1 行を足して直す（テストの狙いは変わらない）。

### Q3. 欄の型

- **閉じた `ja | en`（推奨）** = `gm_core::Lang` をそのまま使う（serde は既に `ja` / `en`）。閉世界の流儀どおりで、UI と却下理由の言語の組と同じ。
  綴りの誤り（`language: english`）は読み込みエラーになり、serde が取りうる値を名指しする（`facts_policy` と同じ扱い）。
  3 つ目の言語は `Lang` に 1 値足す（`localize` の ja() / en() と同型の一手）。語りだけを先に広げたくなったら、そのとき語りの言語を別の型に分ける。
- 自由な言語タグ（`fr`・`zh-Hant` など）: LLM はたいていの言語で語れるが、エンジンが検められず、UI と却下理由は ja / en のままなので、語り以外は混ざる。今は採らない。

### Q4. 範囲 — ほかにプレイヤーが読む LLM の出力

- **含める（推奨）**: あらすじ（`SynopsisRequest`）とエピローグ（`EpilogueRequest`）の system にも同じ言語の 1 行を足す。
  素材の summary は Q2 で揃うが、指示が日本語のままだと英語の記録から日本語のあらすじを書きうる。
- 含めない: 一貫性検査（Jev、開発者だけ・プレイヤーに出ない）/ 挿絵のプロンプト（英語で固定の設計、spec 24）/ AI 編集の返答（作者との会話で、語りではない）。

## やらないこと（後続の候補）

- **平らな文字列の「」**（spec 35「手で読んで分かったこと」）: `plain` は言語によらず `Sayo「…」` と書く。直前 K ターンの逐語（`recent_narrations_note`）もこの形で GM に戻るので、英語の卓で日本語へ引く力が少しある。
  語りの言語が決まれば `Sayo: “…”` に分けられるが、セーブ・ログの書き出し・スロットの抜粋に及ぶ提示の変更なので別に扱う。
- **summary の結合子「／出来事:」**（`turn.rs`）: ハーネスが日本語で付ける。同じく別に扱う。
- **「卓の言語」の表示**（spec 23）: 参加時の表示は未実装のまま。spec 23 の「言語」の節は「GM の語り = パッケージの言語（無宣言ならホストの言語）」に書き直す。
- **新規作成と AI の組み立て（spec 38）が `language:` を書く**: 作るときの UI の言語を既定に書けば、無宣言のパッケージが増えない。
- **書庫（spec 05）の言語での絞り込み**: 欄ができれば使える。今回はやらない。

## 実装の段（決定の後。推奨どおりに決まった場合）

- **Phase 0（Red）**: fake の proposer で次を固定する。どれも実装の前に落ちるのを確かめる。
  1. `language: en` のパッケージ → `run_turn` が送る 1 本目の system が英語の 1 行で終わる。
  2. 無宣言 + `Lang::En` → 英語の 1 行。無宣言 + `Lang::Ja` → 日本語の 1 行。
  3. `language: ja` + `Lang::En` → 日本語の 1 行（パッケージが勝つ）。
  4. 2 ターン続けて 1 本目の system が byte 一致（キャッシュ）。多人数の `party_note` より後ろに来る。
  5. `inject_package` が package の宣言で scenario の宣言を上書きする。`manifest_lints` が `language` を未知と言わない。`language: english` は値を名指しした読み込みエラー。
  6. あらすじとエピローグの system に同じ 1 行が入る（Q4）。
- **Phase A**: `Scenario.language: Option<Lang>`（gm_core）/ `PackageManifest.language: Option<Lang>` と `inject_package`（harness）/
  `prompt::narration_language_line(Lang)` と `gm_system_prompt` が受け取る言語 / `run_turn` の中で `scenario.language.unwrap_or(lang)` を解決（`run_turn` の引数は変えない）。
- **Phase B**: あらすじとエピローグへ解決した言語を渡す（app の `GameSession` は scenario と `lang` を両方持つ。CLI も同じ）。同梱 4 本に `language: ja`。
- **Phase C（実測）**: `run.ps1` の同じ台本で gpt-6-luna × station_en（`language: en` を足して）を 1 回。
  **判断基準: 語りの段に日本語が 0 件**。残れば (ii) を足して測り直す。grok-4.7 か muse で friday_lemmon（日本語）を 1 回流し、日本語のままであること（後退が無いこと）。
- **台帳**: `data_contract.yaml`（PackageManifest / Scenario / inject_package）/ `docs/package_spec/10_manifest.md` と `play spec-assemble` での作り直し（鮮度のテストは `UPDATE_PACKAGE_SPEC=1`）/
  spec 23 の「言語」/ CLAUDE.md の索引 1 行 / `docs/ledger/status.md` / テスト数。
  **作者向け仕様が変わるので、outcast の写し（`outcast\kataribe\frontend\public\package_spec.md`）の更新が要る**。
