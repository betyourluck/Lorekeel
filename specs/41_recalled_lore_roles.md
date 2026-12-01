# spec 41 — 想起された伏線の役割を一つにする（プレイヤーに見せた場面を GM が語り直さない）

**Status**: **rev1 確定（2026-12-02 起草 → 同日、Q1〜Q4 をユーザーが推奨どおりに決定 = C・`mode: hint | scene` で既定 hint・継続文脈で K ターン・hint の文言も直す）→ 同日実装**。
実装は末尾「実装の記録」。実 LLM の測り直しは鍵がユーザーの手元なので未実施。

## 動機

spec 35 Phase E の E-2 本走（2026-12-01〜02）で、**5 モデルすべて**（grok-4.7・muse-spark-1.3・gpt-6-luna・gemini-3.8-flash・
claude-opus-5-5）が、トリガーの発火の次のターンに、そのとき画面に出た文章を語り直した。spec 35 の記録はこれを
「発火したビートを次のターンで語り直す（#27 の型）」と書いている。

| 盤面 | 発火（ターン） | 次のターンの語り |
|---|---|---|
| `station_of_sand_girl_en` | T8 `discover_loop`（`recall: circular_time`） | T9: Borges・環状線・駅長・見えない列車の段落を Sayo の台詞として繰り返す（5 モデルとも。grok・muse はほぼ逐語、gemini・gpt-6-luna は日本語に訳して） |
| `ui_and_ruka` | T4 帰宅（`recall: 01_memoria`） | T5: 「昨日の出来事」（リストラを打ち明けた回想）を回想として要約する（4 モデル。gpt-6-luna は「昨日…交わした秘密の約束」の 1 文のほのめかし） |
| `ui_and_ruka` | T9 `ruka_astro`（`recall: 02_memoria`） | T10: るかの内心の独白（姉の真似・劣等感・オリオン座の写真）を地の文で語り直す。muse・opus は独白の中の「今日、ありがと」もるかの台詞で繰り返す（grok は T9 が失敗、ほか 4 モデルとも） |

**読み直すと、語り直されたのは ✦ のビート本文ではなく、その下の ┊（Memoria から想起された伏線）だった。**
✦ の本文は 3 件とも短い（`I should have walked straight, …` 88 字・`昨日から、ういの妹のるかが居候していた。…` 46 字・`るか「…」`）。
繰り返された長い文章（846〜1,235 字）はどれも `memoria/*.yaml` の `text` で、GM は次のターンに**それを語れと指示されている**。

## 接地（2026-12-02 コード実読）

### 2 つの文章は別の経路で GM に届く

| 文章 | 発火ターンの表示 | 次のターンの GM への渡り方 | 場所 |
|---|---|---|---|
| ✦ ビート（`Trigger.narration`） | CLI = `✦` で表示。アプリ = 常に表示 | ① 継続文脈: GM の語りの後に「（直後に筋書きの出来事が起きた）」+ 本文を連結 → `recent_narrations_note` の「以下は直前のターンであなたが語った内容です。…**再び描写しないこと**」の中に入る（直前 K=3 ターン）。② 経緯ログ: summary に「／出来事: …」 | `turn.rs` `carryover_narration` / `prompt.rs` `recent_narrations_note` / `turn.rs` `chronicle_entry` |
| ┊ 伏線（`Trigger.recall` → `MemoryFragment.text`） | CLI = `┊` で**全文を表示**。アプリ = **◈ に畳む**（クリックで展開）。ログの書き出しには全文 | **指示としてだけ**: `recalled_lore_note` =「# いま思い出された記憶（語りに織り込むこと）… 登場人物が次の記憶を想起しています。**今回の narration に、自然に思い出す様子として織り込んでください**」。継続文脈にも経緯ログにも入らない。持ち越しは 1 受理ターンだけ（`pending_lore`） | `main.rs` 857〜865 行 / `play.rs` 368 行 / `dice.rs` 99・229 行 / `prompt.rs` `recalled_lore_note` / `ConversationLog.vue` 199 行 |

- ✦ は「あなたが語った内容（繰り返すな）」の側に入るので、反復禁止の規律が効く。実測でも ✦ の本文はほぼ写されていない（下の基準値）。
- ┊ は反復禁止の規律の**外**にあり、逆に「今回の語りに織り込め」と命じられている。**モデルは指示に従っている**。
  #27 の規律（`recent_narrations_note`）の取りこぼしではない。
- 伏線の指示は、(a) プレイヤーがその文章をもう読んだか、(b) 誰の記憶か、(c) 主人公がその中身を知っているか、のどれも言わない。

### 設計の経緯 — 伏線は「GM が語るための素材」として作られた

- 2026-06-24 `01e344a`: memoria_bridge の輪を閉じる。それまで伏線は CLI に出るだけで GM は見ていなかったので、
  次のターンに「語りに織り込め」と渡すようにした。
- 2026-07-15 `565bcf5`: アプリで伏線を ◈ に畳む。理由は「**想起伏線は次ターンに GM が語りへ織り込むため、生表示はメタ/ネタバレ気味**」。
- 作者向け仕様（`docs/package_spec/61_memoria.md`）も `text: # 語りに注入される伏線本文`。data_contract の `memoria_bridge` も「伏線を語りに注入する」。

つまり設計上、伏線は「プレイヤーには見せず、GM が次のターンに語る」もの。**アプリで ◈ を開かない限り**二度出しにはならない。
CLI は全文を出すので、E-2 の読み物（CLI の標準出力から作る）では常に二度出しに見える。

### 実際のパッケージでは、伏線が 2 つの役割で書かれている

| 役割 | 例 | 書き方 |
|---|---|---|
| (a) GM 向けの背景（設計どおり） | `friday_lemmon/memoria/lemon_pie.yaml`（Meta AI 生成）| 「夕凪のレモンパイは、メニュー表には載っていない。…源蔵は覚えている」— 人物の過去。GM が少しずつ明かす素材 |
| (b) プレイヤーに読ませる場面 | `yuminaristars/memoria/yellow_izumi_2.yaml` | 冒頭が「**====ここからは裏側であったエピソードです====**」 |
| 〃 | `sun_girl_ntr/memoria/koji_episode_1.yaml` | 冒頭が「**その頃、ヒナのバイト先のコンビニでは・・**」（主人公の居ない場面） |
| 〃 | `ui_and_ruka/memoria/01_memoria.yaml` / `02_memoria.yaml` | 台詞つきの回想の場面 / るかの視点の内心の独白 |

`D:\語り部\` と `%APPDATA%\jp.lorekeel.app\packages\` の伏線は 500〜2,100 字で、ユーザーのパッケージの多くは (b)。
(b) の伏線を「語りに織り込め」と渡すと、二度出しに加えて**視点の漏れ**が起きる — 主人公が居合わせなかった場面や他人の内心を、
主人公の側の地の文で語る（ui T10 のるかの独白）。「裏側のエピソード」の盤面では、主人公が知らないことが筋の要なので、
これは「矛盾しない GM」に正面から反する。

### 実測の基準値（E-2 の出力、2026-12-02 に集計）

数え方: 発火ターンの ┊ 全文に対し、地の文と台詞の文字 4-gram（空白を除き小文字化）のうち伏線にも現れる割合を数える。
**発火ターン自身の語り**（GM が伏線をまだ見ていない）を対照にし、次のターンとの差を「上積み」とする。
語りは `*.stdout.txt` のターンの塊から、行頭が空白 2 つの行（✦・┊・ダイスなど）を除いて取る（`report.py` の `turn_blocks` と同じ割り方）。

| モデル | station T8→T9 | ui T4→T5 | ui T9→T10 |
|---|---|---|---|
| grok-4.7 | 20.3% → 41.0%（**+20.7**） | 3.4% → 9.1%（+5.6） | （T9 失敗） |
| muse-spark-1.3 | 13.9% → 45.1%（**+31.2**） | 7.2% → 12.3%（+5.1） | 3.5% → 22.9%（**+19.4**） |
| claude-opus-5-5 | 14.1% → 22.6%（+8.6） | 4.3% → 6.9%（+2.5） | 1.7% → 27.5%（**+25.8**） |
| gemini-3.8-flash | 16.0% → 0.2%（対象外※） | 5.0% → 6.7%（+1.7） | 2.6% → 9.1%（+6.5） |
| gpt-6-luna | 0.8% → 0.3%（対象外※） | 10.5% → 5.1%（−5.4） | 4.3% → 9.0%（+4.7） |

- ※ 英語の伏線に対して語りが日本語（gpt-6-luna は全ターン、gemini は T9）なので、文字の一致では測れない（spec 40 の領分）。
- ✦ の本文の写しは、同じ数え方の 8-gram で全モデル・全発火とも次のターンの語りの 1% 未満。
- ※ の 2 件も手で読むと語り直している（gemini は Borges を「ある作家」と訳して Sayo に言わせた）。
- 文字の一致は「ほぼ逐語」を捉え、言い換えの要約（ui T5 の回想）は捉えない。要約は手で数える。
- 上積みは丸める前の差（`report.py` の「伏線の写し」と同じ値）。

## 選択肢

### A. 指示の文言だけ直す（prompt 層のみ）

`recalled_lore_note` を「プレイヤーがこの文章を読んでいる場合がある。引用・朗読しない。主人公が知り得ることだけを、
ほのめかし程度に」と書き換える。

- 長所: 1 関数の変更。契約・アプリ・作者仕様は不変。
- 短所: 1 つの文章に「見せた」と「語れ」の 2 役が残ったまま。(b) では「織り込め」と「繰り返すな」が衝突し、(a) では
  織り込みが弱まる。アプリで ◈ を開いたかどうかで、正しい指示が変わる。

### B. 伏線をすべて「見せた場面」に変える

アプリでも ✦ と同じく展開して表示し、GM には「プレイヤーは読んだ。語り直さない。主人公は居合わせなかった中身を知らない」と渡す。

- 長所: 1 役になる。(b) のパッケージがそのまま直る。
- 短所: 2026-07-15 の判断（◈ に畳む）を全面的に戻す。(a) の背景（`lemon_pie` など）が発火のたびに生で出てネタバレになり、
  GM が背景を語りに織り込む経路が無くなる。

### C. 作者が断片ごとに役割を宣言する（推奨）

`memoria/*.yaml` に欄を 1 つ足し、断片ごとに (a) か (b) かを作者が書く。省略は (a) = 今の挙動（後方互換）。

- 長所: 1 つの文章が 1 つの役割だけを持つ。データ・ファーストの掟どおり、意図を推測でなく宣言で持つ。既存パッケージは何もしなければ今のまま。
- 短所: 契約・作者仕様（outcast の写しも）・アプリの表示・CLI に手が入る。ユーザーの (b) のパッケージは、場面の断片に 1 行ずつ足す必要がある。

### D. 長さなどで自動判定する

- 却下: 暗黙で、外れたときに作者から理由が見えない。

## 推奨案（C）の中身

### D1. 欄: `MemoryFragment.mode: hint | scene`（省略 = `hint`）

```yaml
# memoria/02_memoria.yaml
mode: scene          # プレイヤーに読ませる場面。省略 (hint) = GM にだけ渡す背景
tags: [るか, 劣等感]
text: |
  ——昔から、そうだった。…
```

- `hint`: 今の意味（GM が語りに織り込む素材）。
- `scene`: 発火時にプレイヤーへそのまま見せる場面。GM は**読まれた前提**で続きを語る。

### D2. 表示

| | `hint` | `scene` |
|---|---|---|
| アプリ | 今のまま（◈ に畳む） | ✦ と同じく**展開して**表示（◈ を通さない） |
| CLI | 今のまま（`┊`） | `│` で全文（読み物と `report.py` が印で読み分ける） |
| ログの書き出し | 今のまま | 今のまま |

### D3. GM への渡し方

- `scene`: **「見せた」側の経路に入れ、「語れ」の指示からは外す**。
  - 継続文脈（`carryover_narration`）に、✦ と同じ形で連結する。印は「（直後に作者の場面がプレイヤーに表示された。
    主人公がその場に居なかった出来事や他人の内心を、主人公は知らない）」。`recent_narrations_note` の反復禁止の規律がそのまま効き、
    K ターンのあいだ GM は場面を覚えている（`pending_lore` の 1 ターンより長い）。
  - 経緯ログ（`chronicle_entry`）に「／場面: 〈冒頭 1 文〉」を併記する（全文は入れない — summary は 1 行の層）。
  - `recalled_lore_note` には入れない。
- `hint`: 今の経路（`recalled_lore_note`）のまま、文言だけ直す — 「引用・朗読しない（長い一節を台詞にしない）。
  一度に全部明かさず、いまの場面に要る部分だけをほのめかす。想起した人物が知っていることだけを、その人物の言葉で」。

### D4. 変えないもの

- エンジン（gm_core）・裁定・セーブ形式（`pending_lore` は `MemoryFragment` ごと保存しているので、欄が増えても旧セーブは `hint` で読める）。
- ✦ の経路と印（実測で写されていない）。
- Memoria の不変条件（可変世界状態を持たない）— `mode` は表示と語りの役割で、状態ではない。

### D5. PoC（Red を先に確かめる）

1. `MemoryFragment` の `mode` は省略で `hint`、`scene` を読める、未知の値は読み込みで落ちる（serde）。
2. `scene` の断片は、`run_turn` が組む次のターンの user 発話で「作者の場面」の印の後に入り、「語りに織り込むこと」の節には入らない
   （fake proposer で messages を捕まえて表明）。`hint` は従来どおり「織り込むこと」の節に入る。
3. `carryover_narration` / `chronicle_entry` が `scene` を連結・併記し、`hint` は連結しない。
4. 新しい `hint` の文言（引用しない・知っていることだけ）が載る。
5. アプリ: `BeatView` が `scene` と `hint` を分けて運ぶ（backend）。会話ログで `scene` が展開して出る（mount テスト 1 本、spec 31）。
6. CLI: `scene` / `hint` の印が分かれる（標準出力の書式は `report.py` が読む。`report.py` は E-2 の 5 モデルの出力で上の基準値と同じ値を出すことを確かめた）。

### D6. 台帳と配布

- `data_contract.yaml` の Memoria 節に `mode`、`docs/package_spec/61_memoria.md`（と `play spec-assemble` の再生成）。
  **outcast の `package_spec.md` の写しも直す必要がある（CLAUDE.md の約束どおり報告する）**。
- 未知キー lint は型から導くので追従する（`editor_lint` の `err_of::<MemoryFragment>`）。
- spec 40 の作業ブランチも `docs/package_spec/index.yaml` と `docs/package_spec.md` を変えている。合流の順で再生成が要る。
- ユーザーのパッケージ（repo の外）の (b) の断片に `mode: scene` を足すのはユーザーの判断。候補の一覧は出せる。

## 測り方

計器は既存のまま使う（`play --observe` と `measure/spec35_phase_e/run.ps1 -Package …`）。

1. `report.py` に「伏線の写し」の欄を足す — 上の基準値と同じ数え方（文字 4-gram、発火ターンを対照にした上積み）を、
   ┊ のあるターンごとに `*.read.txt` と集計の行へ出す。`hint` / `scene` は CLI の印で分ける。
2. 台本: `ui_and_ruka`（01・02 を `scene` にしたもの）と `station_of_sand_girl_en`（`circular_time` は `hint` のまま = 新しい文言を測る）。
   パッケージを書き換えるのはユーザーの判断なので、書き換えた写しを `measure/` から指す形でもよい。
3. 順: muse（30 ターン $0.04 で、逐語の写しが最も多い）→ opus（ui T10 の写しが最も多い）。どちらも鍵はユーザーの手元。
4. 手で読む: 発火の次のターンごとに「語り直し（逐語 / 要約）・ほのめかし・触れない」と「視点の漏れ（主人公が知り得ない中身を
   主人公の側の地の文や主人公への台詞で語る）」を分類する。

**判断基準**

| 対象 | 目標 | 届かなければ |
|---|---|---|
| `scene` の次のターン | 上積み +5 pt 以下、手で「語り直し」0 件、視点の漏れ 0 件 | 印の文言を見直す（継続文脈でなく専用の節にする案へ） |
| `hint` の次のターン | 逐語の上積みが +10 pt 以下に下がり、かつ「触れない」が増えない（織り込みは残る） | 文言を戻すか、`hint` は A の範囲で別に詰める |

## 決定（2026-12-02、ユーザーが推奨どおりに決定）

- **Q1. どの案にするか → C**: 推奨は C。A は最小だが 2 役が残る。B は 2026-07-15 の判断を戻す。
- **Q2. 欄の名前と既定値 → `mode: hint | scene`、省略 = `hint`**: 推奨は `mode: hint | scene`、省略 = `hint`（今の作者仕様の意味を保つ）。
  ユーザーのパッケージは (b) が多いので、既定を `scene` にする手もある（そのときは `friday_lemmon` など (a) の断片に `mode: hint` を足す）。
- **Q3. `scene` を GM に何ターン覚えさせるか → 継続文脈 + 経緯ログ**: 推奨は継続文脈（直前 K=3 ターン、字数予算 8,000 字の中）+ 経緯ログに冒頭 1 文。
  長い場面（2,000 字級）が予算を食うのが気になるなら、次のターンだけの専用の節 + 経緯ログにする。
- **Q4. `hint` の文言の書き換えをこの spec に含めるか → 含める**: 推奨は含める（station の逐語の写しは `hint` の側の問題）。
  外すなら `hint` は今の挙動のまま測り直す。

## スコープ外

- ✦ の継続文脈の印（「（直後に筋書きの出来事が起きた）」がプレイヤーに表示済みと言っていない点）— 実測で写されていないので触らない。
- 語りの言語（gpt-6-luna の日本語化）は spec 40。
- 気づいた別件: `yuminaristars/memoria/yellow_izumi_2.yaml` などは `tag:`（`tags:` の綴り違い）で、`play lint` は何も言わない。
  memoria は「読めれば未知キーでも黙る」が spec 28 の v1 の判断（`editor_lint` のテストが固定）なので不具合ではないが、
  別名キーが効いていない。memoria にも未知キー lint を掛けるかは別の判断。

## 接地の限界

- 基準値は 1 回ずつの本走（seed 42）で、発火は station 1 回・ui 2 回だけ。言い換えの要約は文字の一致に出ない。
- アプリで ◈ を開いて読むかどうかはプレイヤー次第で、二度出しがどれだけ見えているかは測っていない（推奨案はそれに依存しない形にした）。

## 実装の記録（2026-12-02）

- **harness**: `memoria::LoreMode`（`hint` 既定 / `scene`、serde は snake_case で未知の値は落ちる）と `MemoryFragment.mode`（`#[serde(default)]`
  = 旧セーブの `pending_lore` も hint で読める）。`FiredBeat::scenes` / `hints` と、発火列の `scene_texts` / `hint_fragments`。
  `carryover_narration` / `extend_last_narration` / `chronicle_entry` に `scenes` を足した（`chronicle_entry` は引数 8 本で
  `too_many_arguments` を許可）。継続文脈の順は GM の語り → ビート → 場面 → 判定の結末。経緯ログは `scene_summary` =
  「／場面: 冒頭の空でない 1 行（60 字まで、続きがあれば…）」。`recalled_lore_note` は hint だけを通し（scene は落とす）、
  文言に「プレイヤーにはまだ語っていない背景」「長い一節をそのまま引用・朗読しない（台詞にして読み上げるのも同じ）」
  「想起した人物が知っていることだけ」「主人公が知り得ない中身を主人公の側の地の文で語らない」を足した（見出しと ops の境界は不変）。
- **CLI**（`main.rs`）: `beat_lines` が `✦` / `│`（scene）/ `┊`（hint）で出す。`pending_lore` に積むのは hint だけ、scene は継続文脈と経緯ログへ。
  対決の交換・決断から連鎖した発火は `carry_fired_lore` で同じ振り分けをする — **従来 CLI はこの 2 経路で伏線を表示も持ち越しも
  していなかった**（アプリは持ち越していた）ので、アプリに揃えた。
- **アプリ**: `views::beat_view` を 1 つ置き、ターン・決断・対決の 3 経路の `BeatView` の組み立てをそこへ寄せた（`scenes` を足し、
  `recalled` は hint だけ）。`pending_lore` は `hint_fragments`、場面は `carryover_narration` / `GameSession::extend_last_narration` /
  経緯ログの最後の行へ。frontend は `BeatView.scenes`・`LogEntry` の beat に `scenes?`（spec 41 より前のログには無い）・
  `beatLogEntry`（3 経路の共通化。本文も場面も背景も無い発火は出さない）。会話ログは ✦ の下に場面を展開して出し（`p.beat-scene`）、
  背景は従来どおり ◈。ログの書き出しは場面を `  │ `、背景を `  ┊ `。
- **計器**: `measure/spec35_phase_e/report.py` に「伏線の写し」— 印で場面と背景を分け、文字 4-gram の一致率を発火ターン自身の語りを
  対照にした上積みで、集計の行と読み物（`伏線の写し (spec 41): …` の行）に出す。
- **PoC**（Red は要所を一時的に戻して確認。下の serde の 1 本だけは型そのものが実装なので最初から緑）:
  harness `lore_mode_defaults_to_hint_and_reads_scene`（serde）/ `fired_beats_split_scenes_and_hints` /
  `scene_lore_goes_to_shown_context_not_weave_note`（fake proposer で次のターンの prompt を捕まえ、場面は継続文脈に 1 回だけ・
  織り込みの節には hint だけ）/ `scene_lore_is_noted_in_chronicle_by_its_head` / `hint_lore_note_forbids_recitation_and_pov_leak`、
  play の bin `beat_lines_mark_scene_and_hint_apart`、app backend `beat_view_splits_scenes_from_hints` /
  `fired_lore_is_routed_by_mode_on_every_path`（GameSession を組めないので形の表明）、frontend mount
  `ConversationLog.scene.mount.test.ts` 3 本。エディタの語彙の fixture を作り直した（`mode` が補完に出る）。
- **台帳**: data_contract の `MemoryFragment`（原文は data_contract_history へ）、作者向け仕様 `61_memoria.md` と `docs/package_spec.md` の再生成、
  failures #123。**outcast の `package_spec.md` の写しは未更新**（ユーザー側）。
- **数**: workspace 538（harness 233・play の bin 10）/ app backend 99 / frontend 270。
- **接地の限界**: 実 LLM では回していない。scene の印・hint の新しい文言がモデルの語り直しと視点の漏れをどれだけ減らすかは、
  ユーザーのパッケージの場面の断片に `mode: scene` を足してから「測り方」の手順で測る。

## ユーザーのパッケージへの適用（2026-12-02）

- ユーザーの決定で 64 断片に `mode: scene` を足した（`text:` の直前に 1 行。原稿の `D:\語り部` と、アプリが遊ぶ
  `%APPDATA%\jp.lorekeel.app\packages` の写し、計 124 ファイル）。repo の `packages/` には該当なし。
- 分け方: 主人公の居ない場面（「その頃、…では」「裏側であったエピソード」・他の人物の内心の独白）と、作者の文章のまま読ませる
  主人公の側の場面・回想 → `scene`。GM に明かし方を任せる背景・手がかり・知識（`friday_lemmon`・`01_claris`・`predatory_circle`・
  無人島の道具と知識）→ `hint` のまま。`station_of_sand_girl(_en)` の `book_of_sand` / `circular_time` は「サヨだけが知っている」
  秘密を含み、「測り方」で `hint` の題材なので `hint` のまま。
- 「測り方」2 の台本はこれで揃った（`ui_and_ruka` は 01〜03 が `scene`、`station_of_sand_girl_en` は `hint` のまま）。
- 確かめ方: エンジンの `load_lore` で両方の置き場の memoria を全部読み直し、`scene` 124・`hint` 47・読めないもの 0。
  `play lint` は memoria を読まないので使えない。旧版のアプリは `MemoryFragment` が未知キーを拒まないので、`mode` を無視して従来どおり扱う。
- 書庫から取った写し（`.lorekeel_source.json` のある `sun_girl_ntr`・`yuminaristars`・`neon_sea`・`cage_of_memories`）は、
  次の更新で「ローカルで編集されています」の確認が出る（spec 17）。書庫の配布物を作り直すまで、更新を通すと `mode` は消える。
