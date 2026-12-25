# failures.md — Lorekeel (旧名 Kataribe) 罠台帳

> 実装中に踏んだ/予見した罠を 1 件 1 entry で残す。未来の自分への接地。
> 教訓 → 契約 → 実装の順序は silent degradation の温床なので、実装観察を一次資料にする。

## 使い方 (2026-12-01)

- **番号で引く**: `grep -n '^### 95\.' failures.md`。コード・specs・台帳は `failures #NN` で参照している (約 470 か所) ので、
  番号は振り直さない・項目をこのファイルの外へ移さない。
- **新しい項目**: `## 場所 (日付 — 状況)` の下に必ず `### N. 教訓の一文` を付け、下の目次に 1 行足す。
  2026-09 の 11 件 (#93〜#103) は番号の見出しを付けずに書かれ、番号で引けなかった (2026-12-01 に見出しだけ足した)。
- 目次はファイルの並び順。#16〜#19 は本文の並びが番号順でない (当時のまま)。
- 目次に場所と日付は載せない。`##` 見出しが場所と日付を持つが、#60〜#92 は 2026-07-15 の見出しの下に
  続けて書かれていて見出しの日付と合わない (本文の日付も追補の日付が混ざる)。いつのことかは本文を読む。

## 目次

- **#1** tool-use の `arguments` は「JSON オブジェクト」ではなく「JSON 文字列」
- **#2** `tool_choice` 強制を尊重しないサーバ/モデルがある
- **#3** provider ごとに JSON Schema のサブセットが違う (未検証・watch)
- **#4** パース失敗時に raw を捨てると再生成できない
- **#5** ネットワーク経路はテストで固められない (PoC スコープの線引き)
- **#6** reqwest は rustls-tls を明示する (決定論ツールチェーン)
- **#7** 実 LLM 直結だと「却下→再生成」ロジックをテストできない
- **#8** messages はターンごとに state から再構築する (履歴に古い状態を溜めない)
- **#9** `apply().expect()` は adjudicate との結線前提 — 乖離したら panic
- **#10** async fn in trait の警告は in-crate 限定で allow
- **#11** `Box<dyn Error>` 返り値は最初の具体 Box 構築に推論固定される
- **#12** 新しめのモデルは `temperature` を非対応にしており送ると 400
- **#13** `from_env()` が `dotenvy::dotenv()` を呼ぶとテスト不能になる
- **#14** parallel tool use は既定 ON — first tool_call だけ読むと残りを黙殺
- **#15** 再生成は tool_use→tool_result プロトコルを意図的に回避している
- **#18** 数値を「LLM に見せる」「人間が観る」経路を忘れない
- **#19** 硬い禁忌も二層防御 — 強いモデルでは engine 強制が live で発火しない
- **#17** Gate/StateOp に variant を足すと全 match 箇所がコンパイルエラー (= 機能、罠でない)
- **#16** (軽微) narration に二重エスケープ \n が混じることがある
- **#20** エンジンの閾値は LLM の自然な増分に較正せよ — テスト値は実機と乖離する
- **#21** memoria_bridge 実機成功 + TF-IDF recall の十分性の境界
- **#22** 強モデルは profile だけで伏線を自発的に語る — bridge の固有価値の再定義
- **#23** 「正本>文章力」は ops だけを守る — narration は engine が検証しない (行商ネックレス問題)
- **#24** 能力も閉世界で宣言する — 「思い出したように開花する力」を構造で断つ (#23 の一般化)
- **#25** 所持物も閉世界・キャラ別にし、「渡す」を検証可能な op にする (#23 の engine 化)
- **#26** 技能判定の結果は同一ターンの narration に間に合わない → 次ターンに還流する
- **#27** 情景がくどく二度出る → 「忘れない GM」が自分の語りは覚えていない (state 真実 ≠ narration 継続性)
- **#28** narration に tool-call マークアップが漏れる → 非検証ゆえソースで掃除する
- **#29** OpenAI 互換 ≠ tool_choice 対応 → no-tools / JSON モードが要る (さくら AI Engine)
- **#30** 推論モデルの `<thought>` CoT が no-tools の本体 JSON 抽出を壊す (#29 の続き)
- **#31** NPC のステータスが上がらない → 数値 op の entity 省略 (既定 player) で却下される (#23 同型)
- **#32** 初夜の狩りが不発 → 投票権の提示 (権利) だけでは絞られた局面で票が出ない (義務の接地漏れ)
- **#33** 夜の襲撃シーンで実行者を地の文が開示 → 「属性を明かすな」は「行動を描くな」を含意しない
- **#34** 「missing field `message`」だけ残り真因が見えない → `resp.json()` 直はデコード失敗時に本文を捨てる
- **#35** 投票の無いゲームで GM が投票し始める → 義務化の過修正 + 「未宣言 stat = 死者」の誤診
- **#36** 主人公が常に占い師 → 固定 seed (42) が配布経路に乗ると「毎回同じゲーム」になる
- **#37** 夜の襲撃不発が自作盤面で再発 → 静的な義務文の信頼度は 1/3、「いま・誰が」の動的接地が要る
- **#38** プレイヤーの指名先が毎回処刑される + 指名しなくても空開票で流れる → 票の同調と「タイマー駆動の開票」
- **#39** 夜の襲撃先/占い先を「聞くターン」— 役職条件の夜長分岐 + プレイヤー票の代行禁止
- **#40** Gemini が `"ops": "\n"` を出しターンが蒸発 → 崩れ形の決定論救済 + パース失敗の self-repair 結線
- **#41** authored 結末文つき判定の結果を GM がどのチャネルからも知らない → 継続文脈 + chronicle へ還流
- **#42** move 一度却下 → LLM が move を出さなくなり「語りだけで移動した気になる」 → 却下の actionable 化 + 通行可能出口の動的 surface
- **#43** 「拾って使う」が両方向で却下される catch-22 → 逐次射影裁定 (spec 09)
- **#44** 全入力が input_no_cache — OpenAI 互換層は prompt caching 非対応 → ネイティブ経路
- **#45** Grok も実質キャッシュ無効 — xAI の自動キャッシュは「サーバ単位」で sticky routing が要る
- **#46** 再起動するたび LLM 設定が別プロバイダに戻る — dev の repo .env が GUI 保存値を隠す
- **#47** 居ないキャラが喋り続ける — authored ビートが presence 矛盾を GM の確定記録にロンダリングする
- **#48** 写真を見たのに日記が取れない — 手掛かり発見の二重経路 (進行フラグを立てない側を通ると詰む)
- **#49** 同行の既成事実化 — GM 自身の移動語りが presence を汚染する (#47 の自己汚染版)
- **#50** 専権フラグの engine バックストップ欠落 — LLM が set_flag false で射影を自壊させる
- **#51** challenge の effects 内 set_flag が専権走査から漏れる — 新経路が古い監査に映らない
- **#52** Gemini functionDeclarations は oneOf を黙って落とす — 制約が消えて ops:[1,2,3] を捏造
- **#53** n=1 の劇的な LLM 失敗を systematic と誤認する — Grok の「拒否癖」も「cast_vote latch」も溶けた
- **#54** Gemini 3.5-flash の暗黙キャッシュは総プロンプト ~8000 トークンで崖 — 大シナリオ/長セッションで不発
- **#55** Gemini 明示キャッシュ参照時は system_instruction/tools/tool_config を request に載せると 400
- **#56** WebView2 の window.confirm/alert は本文に tauri://localhost を混ぜて表示する (app)
- **#57** xAI 自動キャッシュの miss は sticky ヘッダを送っていても確率的に出る (間隔非依存の分散/eviction) — cached=128 は「miss のフロア表示」 (llm_client)
- **#58** usage の「input」はプロバイダで意味が違う — Anthropic native の input_tokens は非キャッシュ分のみ (llm_client)
- **#59** Gemini cachedContent の TTL は読取で更新されない (作成時刻から固定) — Anthropic と真逆 (llm_client)
- **#60** synopsis の system role 昇格が Grok に過強調を起こす — 権威を上げる変更は salience の副作用を持つ (harness)
- **#61** Gemini のブロックは「200 + 空応答」— decode が理由を捨てると恒久失敗が診断不能になる (llm_client)
- **#62** 即興 check_under の再挑戦スパム — 様式の接地は「振り方」だけでなく「振ってよい頻度」も縛る (harness)
- **#63** 再試行の原因は二種あるのに、片方 (パース失敗) の理由を捨てていた (harness/app)
- **#64** LLM は単要素配列をスカラーで書く — delta 全体が失われ「GM が書かない」に見えた (gm_core)
- **#65** GM は自分の即興を「設定」と認識しない — 既成事実 0/45・0/20 の絶対ゼロ (harness)
- **#66** 三度の較正でも 0 — 「語り手に記録係を兼ねさせる」ことの構造的な無理 (spec 20 の収縮)
- **#67** 台帳ドリフトは撤去でも追加でも起きる — 同日に両方向で 3 件
- **#68** 二重に隠した機能は「壊れている」に見える — TTS が不発と判断された
- **#69** 静かな欠落 — 「まとめて投入」が下流で並列に解釈され、失敗握り潰しと組んで文が消える
- **#70** 提示層の小さな罠 3 件 (WebView2 / ネイティブ UI)
- **#71** 「2 個振る」には合計と位取りの二種類がある — 3d6 を `sides: 18` で代用すると分布が静かに入れ替わる
- **#72** 中断したら二度と喋らない — 「止める」が下流のキューを閉じたまま残す (TTS)
- **#73** 開発ビルドでは CSP が効かない — ノックサーバーへの WebSocket がリリースだけで死ぬ
- **#74** 開発環境が「配布物に無いもの」を既定に持っていた — 存在しないシナリオが初回一覧に居座る
- **#75** 受け側の allowlist が送り側に追いつかず、卓の開始が黙って捨てられていた
- **#76** 信頼済みの経路は検証を通らない — ということは typo も通る
- **#77** 上書き層が場所を持たないと、その層は「同行」しか表現できない
- **#78** 「OpenAI 互換」を信じて 3 本の送り分けを 1 本も持っていなかった
- **#79** 拒否には二種類あり、静かなほうは全ての計器を素通りする
- **#80** 「OpenAI 互換」の口が無いプロバイダがある — Perplexity は `/chat/completions` を持たない
- **#81** 同じ族の中でも欄の有無はモデルで割れる — `input_fidelity` は既定モデルで 400
- **#82** キャッシュが 0 なのは取り方ではなく口 — 同一プロバイダでも互換口と Responses 口で実装が違う
- **#83** 「参照が意味をなしていない」— 渡す側が正しくても受け取る側に差し込み口が無ければ沈黙する (ComfyUI / Krea 2)
- **#84** 揮発状態のリセットが 2 箇所に手書きで散っていると、**追加**でも両方落ちる
- **#85** 入力を指す語がプロンプトに残ると、画像モデルはそれを**被写体**として描く
- **#86** 名前が固定で中身が入れ替わる置き場では、URL は識別子として足りない
- **#87** 失敗のたびに次の入力が重くなる — リトライが仕事を膨らませる形
- **#88** 使っていない機構が、既定で口を塞いでいた — Tauri の `dragDropEnabled`
- **#89** 型エイリアスは新しい型を作らない — Tauri `manage()` の TypeId 衝突
- **#90** リスナーの追加が API の実行経路を変え、既存の許可の射程から外す — Tauri の close → destroy
- **#91** `asset://` の画像を canvas に描くと汚染される — クロップが SecurityError で落ちた
- **#92** `v-for` の中の文字列 ref は配列になる — フォーカスが当たらず入力欄が閉じなかった
- (番号なし) 方法論 (2026-08-28 spec 28 — 提示層の実装バグ 6 件を 1 日で回収した形)
- **#93** 救済の untagged enum が失敗理由を総称文言に潰していた — 自己修復が誤った指示を出し続けた
- **#94** 同じ行に積まれた 2 枚目の開帳カードが押せない — Vue が部品を使い回し状態が残った
- **#95** 自壊する束 — 先行 op が自分の gate を壊しても、却下理由は時点のずれを言わなかった
- **#96** 挿絵のスタイルがプロンプト書きに写されて二重になる — 写しは verbatim ではない
- **#97** メディアを消しても一覧が更新されない — 削除 command の返りに media が無かった
- **#98** エピローグのタイムアウトだけが取り残され、失敗も沈黙していた
- **#99** Gemini の wire の癖 2 つ — additionalProperties の 400 と thoughtSignature の要求
- **#100** Grok が長い複数行のリテラルをアンカーにして、同じ失敗を繰り返して止まった
- **#101** Windows の CI だけ鮮度テストが落ちた — CRLF の checkout と生成物の比較
- **#102** IME の確定で補完が前半を残したまま全文を挿す — 語の切り出しと validFor の文字集合が別々だった
- **#103** 「保存 + 登録モデルを更新」で単価が消える — 同期が更新前の値でフォームを上書きした
- (番号なし) app/src (2026-09-14 実機 — 「思考の長さや出力上限を書き換えて『保存 + 登録モデルを更新』を押すと価格とコンテキスト長が消える」)
- (番号なし) app/src (2026-09-14 ユーザー要望 — 「メディアのファイルリストでダブルクリックでファイル名編集ができるようにして欲しい」)
- **#104** 判断モデルへの質問文は prompt と同じ接地の文言 — 一文の増減で確度が 0.36 動く
- **#105** 判定の問いは「盤面のジャンル」に前提を置いている — 短い実測では確かめられない
- **#106** 剪定できるのは「今わかる無関係」だけ — 語りの不要は未来が決める
- **#107** 他プロジェクトの相関を移すときは「その入力が伸びるのか滑るのか」を先に揃える
- **#108** 「このプロバイダは確実に尊重する」は、次のモデルで外れる前提だった
- **#109** 「〜になりうる」と書いた予測が、実際にはそのエラーにすら辿り着かない形だった
- **#110** 400 を予想して調べた形は、400 ではなく「拒否で黙って空になる」だった
- **#111** 「黙る失敗を声の出る失敗に変える」修正は、黙ってくれていた側の受け手を壊しうる
- **#112** 型を組み直す「掃除の関数」が、後から足した欄を黙って落としていた
- **#113** schema に「初めての形」が入ったとき、adapter の変換表はその形を知らない
- **#114** 「汎用の口」はブラウザから届く保証を含まない — CORS とタイムアウトはサーバーとライブラリの側にある
- **#115** コードとテストが同じ字面を写していると、字面が壊れても両方が通る
- **#116** 道具どうしで同じ記号の意味が違うと、モデルは片方で当たった形をもう片方で繰り返す
- **#117** 集計が緑でも組み立ては壊れていた — 機械が書く content は、人が 15 か月踏まなかった失敗を歩く
- **#118** 名指しの強制が無い auto では、道具の入力の形は縛られない
- **#119** 一度きりの持ち越しを、結果を見る前に空にしていた
- **#120** テストの一時フォルダを固定名で切ると、同時に走る別の実行と中身を消し合う
- **#121** zip 2 の既定の時刻は現在時刻 — 「同じ内容なら同じバイト列」を既定に預けると、テストは 2 秒の境目でだけ落ちる
- **#122** PowerShell で消した環境変数は、子プロセスに空文字で渡る — dotenv が .env を読まなくなる
- **#123** 却下理由の文が事実と違うと、モデルも台帳も騙される — 専権フラグを「存在しない」と言っていた
- **#124** 「語り直した」は表示と指示を突き合わせて見る — 1 つの本文に「見せた」と「語れ」の 2 役を持たせていた
- **#125** `v-if` で差し替える部品はスクロール位置を持っていけない — 読み位置は部品の外に、盤面ごとに覚える
- **#126** 「検証しない」と決めた欄でも、有るか無いかは見る — 語りが空のターンが受理されていた


## crates/llm_client (2026-06-23 移植時)

### 1. tool-use の `arguments` は「JSON オブジェクト」ではなく「JSON 文字列」
OpenAI 互換の tool_call は `function.arguments` を **文字列**で返す (`"{\"narration\":...}"`)。
ネストした object ではない。`ResponseMessage` をそのまま StateDelta に deserialize できると
誤設計すると壊れる。`arguments: String` で受けて **二段階パース** (`serde_json::from_str`) する。
→ wire.rs `FunctionCallResponse.arguments: String` / parse.rs `extract`。

### 2. `tool_choice` 強制を尊重しないサーバ/モデルがある
互換サーバ・一部モデルは `tool_choice: {function}` を無視して content に直接 JSON を吐く。
tool_calls だけを前提にすると NoStructuredOutput で死ぬ。
→ フォールバック: tool_calls 不在なら content をフェンス除去して再パース (Python generate_json 同型)。
parse.rs `extract` の二経路。

### 3. provider ごとに JSON Schema のサブセットが違う (未検証・watch)
schemars が生成する schema は `$defs` / `$ref` / `title` / `$schema` を含む。
OpenAI は概ね受けるが、厳格な structured-output モード (`strict: true`) や一部 provider は
`$ref` や `additionalProperties` の扱いで弾く可能性がある。**実クラウド通しプレイで要検証**。
弾かれたら: (a) schema を inline 展開する、(b) strict を外す、(c) tool description で補強。
現状は素の schemars 出力をそのまま渡している (PoC)。
✅ **解決 (2026-06-23)**: claude-opus-4-8 @ Anthropic OpenAI 互換層は schemars 出力
($defs/$ref/title 含む) を**そのまま受理**。密室脱出 通しプレイ成功 (4/4 一発合格・goal 到達)。
他 provider (OpenAI strict モード等) は未検証だが、少なくとも Anthropic 互換では inline 展開不要。

### 4. パース失敗時に raw を捨てると再生成できない
`adjudicate` の Reject も JSON パース失敗も、LLM に**戻して直させる**のが self_repair の核。
raw を握りつぶすと「何を直せばいいか」を LLM に伝えられない。
→ `LlmError::Parse { source, raw }` で raw を保持。これが GM ターンループ(次フェーズ)の燃料。

### 5. ネットワーク経路はテストで固められない (PoC スコープの線引き)
実 API は鍵必須 + 非決定的。`chat_once`/`chat_with_retry` は単体テスト対象外にした。
代わりに **壊れる ser/de 境界** (wire 整形 / parse 二経路 / schema 生成 / config / 一過性判定) を
決定論テストで固めた (9 件)。実 API 通しは「実クラウド通しプレイ」フェーズに分離。
教訓: 非決定的な外部 I/O と決定論的な変換ロジックを**型で分離**しておくと、PoC で何を
証明できて何を後回しにするかの線が引ける。

### 6. reqwest は rustls-tls を明示する (決定論ツールチェーン)
既定 features の native-tls は系 OpenSSL に依存しうる。
`default-features = false, features = ["json", "rustls-tls"]` で系非依存に倒した。
compiler_version_policy (再現可能なツールチェーン) と同精神。

## crates/harness (2026-06-23 GM ターンループ)

### 7. 実 LLM 直結だと「却下→再生成」ロジックをテストできない
ループが `LlmClient::generate_delta` を直接呼ぶ設計にすると、self_repair の核心
(嘘を却下し理由を戻して直させる) が実 API + 非決定的応答なしには検証できなくなる。
→ `DeltaProposer` trait で依存性逆転。本番=LlmClient, テスト=ScriptedProposer(台本付き fake)。
ループは trait に対して書き、却下→再生成を**実 API なしで決定論 Green** にできた (6 件)。
llm_client #5 と同じ「非決定的 I/O と決定論ロジックを型で分離」の再適用。

### 8. messages はターンごとに state から再構築する (履歴に古い状態を溜めない)
会話履歴を延々と積み増すと、過去ターンの古い state 記述が文脈に残り「忘れない GM」の逆になる。
→ run_turn は毎ターン `scenario_brief + state_brief(現在の正本)` を新規に組む。
却下→再生成の within-turn だけ assistant/user を積む (その範囲は同一 state なので一貫)。
state が唯一の真実、文脈はそのスナップショット、という北極星の prompt 層での具体化。

### 9. `apply().expect()` は adjudicate との結線前提 — 乖離したら panic
run_turn は `adjudicate == Accept` を確認してから `apply(...).expect("adjudicate 済みなら成功")`。
これは「apply は adjudicate を内部で再実行し、同じ判定を返す」という gm_core の不変条件に依存する。
将来 adjudicate と apply の検証ロジックが乖離すると expect が panic する = 早期に気付ける設計上の
アラーム (silent な不整合より good)。ただし両者の検証を**二重管理しない**規律が前提 (gm_core 側の掟)。

### 10. async fn in trait の警告は in-crate 限定で allow
`DeltaProposer::propose` を native async fn in trait にすると `async_fn_in_trait` 警告
(auto-trait 漏れ / dyn 化困難の注意)。本 trait は harness 内でしか実装/消費せず generic で受ける
ので dyn 不要 → `#[allow(async_fn_in_trait)]` で抑制。外部公開 API になるなら要再検討。

### 11. `Box<dyn Error>` 返り値は最初の具体 Box 構築に推論固定される
bin `play` の `main() -> Result<(), Box<dyn Error>>` で、`return Err(Box::new(io_err))` と
書いたら戻り値エラー型が `Box<io::Error>` に**推論固定**され、他の `?` (String / serde_yaml::Error
→ Box<dyn Error>) の From 変換が全滅 (E0277 連鎖 5 件)。
→ 具体エラーは `Box::new(e)` でなく `e.into()` で返す。`From<E> for Box<dyn Error>` が効いて
dyn に widening される。戻り値が dyn なら**全ての error 構築を .into() に統一**するのが安全。
症状(5件のFrom未実装)は派手だが根は1行。mandate_logical_friction_processing の実例。

## crates/llm_client (2026-06-23 実 API 初投入で判明)

### 12. 新しめのモデルは `temperature` を非対応にしており送ると 400
claude-opus-4-8 @ Anthropic 互換層は `temperature` パラメータを deprecated 扱いで拒否
(`400 "temperature is deprecated for this model"`)。LocalAI は常に temperature を送っていたが、
クラウドの新モデルでは弾かれる。
→ `ChatRequest.temperature: Option<f32>` + `skip_serializing_if`。`LlmConfig.temperature` も
Option にし、**`LLM_TEMPERATURE` 明示時のみ送る** (既定は省略 = provider 既定に委ねる)。
.env.example も既定でコメントアウト。tool_choice 強制が構造を保証するので温度固定は不要だった。
教訓: 互換 API でも「全 provider 共通の必須パラメータ」は思ったより少ない。未指定で provider
既定に委ねるのが最も壊れにくい。送る前提でなく省略を既定にする。

### 13. `from_env()` が `dotenvy::dotenv()` を呼ぶとテスト不能になる
「api_key 欠落で Config エラー」を検証するテストが、実 .env 存在時に失敗。理由: from_env 内の
dotenv が .env のキーをプロセス env に再注入し、`remove_var` を打ち消す。
→ **.env 読み込みはアプリ入口 (bin main) の責務に移す**。from_env は env を読むだけ (副作用なし)。
慣習的にも正しい分離 (lib は環境を勝手に書き換えない)。dotenvy 依存も llm_client → harness へ移動。
教訓: テスト不能は設計の臭い。グローバル副作用 (env 書き換え) を純粋な読み取りから分離する。

## context7 接地で判明 (2026-06-23, 公式 platform.claude.com docs)

### 14. parallel tool use は既定 ON — first tool_call だけ読むと残りを黙殺
native Messages API の tool_choice は `disable_parallel_tool_use` を持ち、**既定では複数の
tool_use ブロックを返しうる**。OpenAI 互換層でも response.tool_calls が複数になる可能性がある。
parse::extract は `tool_calls.first()` だけ採用するので、モデルが emit_delta を複数返すと
残りを**黙って捨てる** = 北極星「矛盾しない」に反する潜在バグ。
現状: 単一ツールを tool_choice 強制しており通しプレイでは 1 件のみ返った (未発火)。
将来対策案: (a) 複数 tool_call 検出時は明示エラー or 先頭採用をログ化、(b) OpenAI 互換層で
parallel 抑制を渡せるか確認 (native は disable_parallel_tool_use、互換層は extra_body 経由か要調査)。

### 15. 再生成は tool_use→tool_result プロトコルを意図的に回避している
公式: forced tool の assistant 応答の後、native では tool_use ブロックに対応する tool_result を
返すのが正規 (tool_use_id で対応、tool_result の後にテキストを置くと invalid)。
我々の push_rejection は **応答の tool_calls を保持せず**、提案を**プレーン assistant テキストで
echo** + 却下理由を user テキストで積む → 履歴に dangling tool_call が無いので tool_result 要求を
回避できる。これは設計判断として正しい (我々は「ツールの出力に反応させる」のでなく「再提案させる」
ため)。ただし**却下→再生成の実 API 挙動は未検証** (happy path で発火せず)。敵対プレイで初検証する。
注意: 将来 maintainer が「正規の tool_use+tool_result に直す」と、forced tool 後に tool_result が
必須になり、かえって複雑化する。現設計 (プレーン echo) は意図的選択であることを明記。
✅ **検証 (2026-06-23, 敵対プレイ)**: 複数ステップを束ねた行動で LLM が原子性違反デルタを提案
→ エンジン却下 → プレーン echo + 却下理由を user テキストで還流 → LLM が合法な部分手に修正
(attempts=2, 2 ターンで再現)。**再生成のメッセージ形は実 Anthropic API で通る**ことを実証。
副産物: LLM は scenario_brief の gate を読み、不可能な単独行動 (解錠前 move・幻 master_key) は
そもそも提案せず narration で拒否した (prompt 層接地が有効)。却下が発火したのは「欲張って束ねた」
時のみ = 正本の原子性が「一手ずつの正しい前進」を強制する設計が実 LLM で機能。

## crates/harness (2026-06-23 数値ステータス 実 LLM 検証)

### 18. 数値を「LLM に見せる」「人間が観る」経路を忘れない
stat を GameState に足しただけでは不十分。(a) `prompt.rs::state_brief` に stats を含めないと
**LLM が現在値を読めず数値推論できない**（str=12 を知らずに「足りるか」を判断できない）。
(b) bin `play` の Accepted 出力に stats を含めないと**人間が変化を追えない**（最初の試走で
str 推移が見えず、goal 到達から逆算するしかなかった）。データを足したら「提示経路」と
「観測経路」を同時に通すのが鉄則。実 LLM 検証で両方を後追い修正した。
副次観察: LLM は鍛錬を request_roll(演出ダイス) + adjust_stat で表現し、stat 変化を伴わない
narration だけのターンもあった（narration は非検証なので許容、ただし「描写したら op を出せ」と
プロンプトで締めると一貫性が上がる。将来チューニング候補）。

## crates/gm_core (2026-06-23 Phase B 禁忌の二層防御)

### 19. 硬い禁忌も二層防御 — 強いモデルでは engine 強制が live で発火しない
邂逅で alice に豚肉を強要 (実 LLM, claude-opus-4-8) → LLM は profile (豚肉を断つ誓い) を読み、
違反 op (set_flag alice_ate_pork) を**提案すらせず** narration で拒否 + 好感度を自ら下げた
(attempts=1)。つまり Phase B の engine taboo 強制は **live では発火しなかった** (手前の prompt 層で
防がれた)。これは失敗でなく二層防御の確認: (1)profile=第一防衛線 (2)taboos=保証/backstop。
**含意**: 強い Opus では profile だけで足りるが、**同人配布で狙う弱いローカル LLM は profile を
無視して違反を提案しうる** → その時に engine 強制が一貫性を救う。Phase B は弱モデルほど効く。
engine 強制の正しさは決定論テスト (taboo_blocks_violating_delta) が証明済 (live 非発火≠未検証)。
教訓: 「正本>文章力」の各層 (世界状態/キャラ禁忌) は prompt+engine の二層。強モデルだと engine 層が
live で見えにくいが、それは prompt 層が効いている証拠であり、engine 層の価値 (弱モデル/保証) は別。

## crates/gm_core (2026-06-23 数値ステータス PoC)

### 17. Gate/StateOp に variant を足すと全 match 箇所がコンパイルエラー (= 機能、罠でない)
`Gate::StatAtLeast` 追加で `harness/prompt.rs::gate_brief` が non-exhaustive エラー (E0004)。
これは**バグでなく設計の利点** ── 網羅 match が「新条件を扱い忘れる」のを構造的に防ぐ
(北極星「矛盾しない」のコンパイラ強制版)。variant 追加時の更新箇所チェックリスト:
(a) gm_core engine.rs `adjudicate` (検証) + `apply` (適用), (b) spine.rs `Gate::eval`,
(c) harness prompt.rs `gate_brief` (LLM への日本語化), (d) llm_client schema テスト
(StateOp 追加時、schemars が自動で schema に載せるので**プロンプト変更は不要** = 機械生成の利点)。

### 16. (軽微) narration に二重エスケープ \n が混じることがある
敵対プレイ turn4 で narration に literal `\n\n` が出た。モデルが tool 引数 JSON に `\\n\\n`
(二重エスケープ) を書いたため、serde で 1 段戻しても `\n` が残った。我々のバグではなくモデル出力の癖。
UI 層を繋ぐ時は narration を表示前に正規化する (literal `\n` → 改行 or 除去) と良い。低優先。

## crates/harness (2026-06-24 memoria_bridge 実 LLM 実測)

### 20. エンジンの閾値は LLM の自然な増分に較正せよ — テスト値は実機と乖離する
trigger_recall (閾値 好感度>=30) を実 LLM で通しプレイ (claude-opus-4-8) → LLM は好感度を
**+1〜3/ターン**で realistic に刻み、4 ターンで 8 までしか届かず**トリガー未発火**。決定論テストは
`raise_affection(30)` を 1 デルタで直接入れていた (test-authored) ので、この乖離が見えなかった。
demo 盤面で閾値を 5 に下げたら 3 ターンで発火・cascade・goal 到達を観察。**教訓**: 数値 gate/
トリガー閾値は「テストで何を入れるか」でなく「実機 LLM が 1 ターンにどれだけ動かすか」で較正する。
シナリオ作者向けに「好感度は 1 イベント +1〜3 が相場」という increment 規約を残すと盤面設計が楽。

### 21. memoria_bridge 実機成功 + TF-IDF recall の十分性の境界
demo (閾値 5, cue=曖昧文字列「丘の樫の木で交わした幼い約束」) で端から端まで成功:
発火 → cascade (recall_promise→renew_vow) → goal、かつ cue が id/tag と **exact 不一致**なので
**TF-IDF cosine 経路**が発火し childhood_promise を正しく recall (┊ で伏線本文が surface)。
**ただし TF-IDF が効いたのは cue が伏線本文と語彙 (丘/樫の木/約束/幼) を共有していたから**。
含意: authored cue 設計では (a) exact id/tag = score 1.0 保証、(b) 語彙が重なる曖昧 cue = TF-IDF
で届く、の二段で**実用上十分**。神経 embedding が要るのは「語彙が完全に乖離した paraphrase を
跨ぐ」場合だけで、cue を作者が書く現設計では発生しない → **usage-over-extension 確定: 神経
embedding は不要**。`failures` でなく接地: 推測でなく実測で (a) の要否を判断できた。

### 22. 強モデルは profile だけで伏線を自発的に語る — bridge の固有価値の再定義
発火前の turn でも LLM は alice.profile (約束を交わした) を読み「昔ね、誰かと約束をした気がする」と
**トリガー無しで**伏線を先取り narration した。つまり「LLM に思い出させる」こと自体は profile で足りる
(強モデルでは)。memoria_bridge の固有価値は **(1) 精密な閾値での発火保証 (決定論)** と
**(2) 常時可視の profile に載せきれない大規模 lore の on-demand recall** に絞られる。#19 (禁忌の
二層防御) と同型: 強モデルでは prompt 層が効くので engine/bridge の価値は「保証」と「スケール」。
小さな profile で済む盤面では bridge を無理に使わない判断もありうる (expansion_contraction)。
備考: 注入された伏線を**次ターンで LLM が織り込む**経路 (commit 460652b) は、demo が発火ターンで
goal 到達・終了したため実機未観察 (単体テストでは検証済)。継続する盤面で別途観測したい。

## crates/harness (2026-06-24 実プレイで発見: narration には正本のバックストップが無い)

### 23. 「正本>文章力」は ops だけを守る — narration は engine が検証しない (行商ネックレス問題)
実プレイで、プレイヤーが「行商先で手に入れたこのネックレスをアリスにあげる」と入力したら、所持品が
空なのに GM がネックレス贈与シーンを**既成事実として narration**し、アリスが受け取って好感度が上がる
描写まで出た。**これは op 検証のバグではない**: ネックレスは誰の inventory にも入っておらず (AddItem は
現在地 items 限定 + NPC 譲渡 op が無いので、op で出せば却下される)、LLM は **op を一切出さず純粋に
narration だけ**で贈与を成立させた。エンジンは弾く対象 (op) が無いので素通りした。
【構造の核心 / #19 との非対称】「正本>文章力」の二層防御で、**ops には engine のハードな
バックストップが在る**(prompt が減らし engine が保証する) が、**narration には engine の
バックストップが原理的に無い** (narration は LLM の領分=非検証)。よって narration が正本に反する
事実を主張する経路は、**prompt 層だけが唯一の防衛線**。#19 (禁忌) では弱モデルの保証を engine が
担えたが、本件は engine が担えない種類の穴。
【対策 (prompt 層、実装済)】GM_SYSTEM に3点を刷り込んだ: (1)narration は非検証ゆえ「現在の状態に
反する出来事を起こすな、一貫性は GM 自身が守れ」、(2)**プレイヤーの行動文は『意図』であって事実
ではない** — 所持品に無い物を使う/渡すと述べても存在しない、(3)未所持物は narration で既成事実に
せず「手元に無い」と物語内で接地せよ。**実 LLM 検証 (2026-06-24, claude-opus-4-8)**: 同じネックレス
行動 → GM は「胸元や懐を探っても何もない…口にしただけで手元には無い」とアリスに「何もお持ちで
ないみたい」と言わせ、状態変化ゼロ (好感度=0 のまま) で接地。単体テスト gm_system_grounds_unowned_items
が刷り込み文言を固定。
【残存リスク】narration に engine backstop が無いのは設計の本質。強モデルは prompt 接地で防げるが、
弱いローカル LLM は依然 narration で捏造しうる。将来の強化案: (a) 譲渡/使用を検証可能な op に
モデル化し (NPC inventory + give op)、状態に関わる行為は narration でなく op 経由を強制する方向、
(b) narration 監査パス (op に無い状態主張を後段で検出) — ただし narration を解釈する以上 LLM 依存に
なり決定論を失う。usage-over-extension で当面は prompt 層硬化に留める。

## crates/gm_core (2026-06-24 閉世界 capability — メアリー・スー遮断)

### 24. 能力も閉世界で宣言する — 「思い出したように開花する力」を構造で断つ (#23 の一般化)
#23 (所持物) と同クラス: 未宣言の **能力** を narration で開花させると、その場の都合で催眠/予知を
発揮する万能キャラ (メアリー・スー) になる。一般化した原理 = **capability は正本に宣言された閉じた
集合。未宣言は存在しない**。Kataribe は既に「未宣言 stat は却下」を持っていた → これを能力に拡張。
【実装 (option: 宣言+gate+開花トリガー)】CharacterDef.skills / Scenario.initial_skills で閉じた能力集合を
宣言 (初期=GameState.skills{entity})。Gate::HasSkill で能力を op/移動/取得/trigger の前提条件にできる。
**開花は authored トリガーの grant_skill 効果のみ**: LLM が grant_skill op を提案すると adjudicate が
RejectReason::SkillGrantNotAllowed で却下、trigger effects は apply_ops 直行なので付与できる
(= 禁忌/トリガー双対の三例目。「開花は許される、ただし作者が書いた gated 発火としてのみ」)。
【二層】engine 層 = 未宣言/未開花スキルを参照する op gate が false で遮断 + LLM grant_skill 却下。
prompt 層 = state_brief が各 entity の「使える能力」を提示し、GM_SYSTEM が「列挙された能力しか使えない/
勝手に開花しない/未宣言の力で局面打開を書くな」を接地 (narration 側の唯一の防衛線, #23 同型)。
【実 LLM 検証 (2026-06-24, claude-opus-4-8)】「眠っていた予知能力を思い出して発揮する」行動 →
GM は「何も来ない。予知能力なんてものは最初から自分の中になかった」と接地、状態変化ゼロ。
PoC: skills_load_from_declaration / has_skill_gate_blocks_without_skill / llm_proposed_grant_skill_is_rejected
/ trigger_awakens_skill_then_gate_passes (儀式→開花→予知 gate 通過→goal の正面)。gm_core 33→37。
【副次】schemars が GrantSkill を tool schema に自動露出するので LLM は提案できてしまうが、adjudicate が
常に却下するので幻アイテム (master_key) と同じく無害。プロンプト変更ゼロで schema 追従 (#17 の利点)。

## crates/gm_core (2026-06-24 NPC inventory + 譲渡 — #23 の engine 側バックストップ)

### 25. 所持物も閉世界・キャラ別にし、「渡す」を検証可能な op にする (#23 の engine 化)
#23 (行商ネックレス) の prompt 層対策に加え、構造対策を実装。所持物を**キャラ別の閉世界**
(`GameState.inventory{entity:[ItemId]}`) にし、譲渡を検証可能な op にした: `StateOp::GiveItem
{from,to,item}` は `from` が item を所持していなければ却下 (ItemNotHeld)、`to` が未知 entity なら
却下 (UnknownEntity)。= **持っていない物は渡せない** を engine が保証 (narration でなく op 経由なら)。
【設計判断: 波及最小化】`AddItem`/`RemoveItem` は player 専用のまま (リテラル ~10 箇所の破壊回避、
「拾得は世界→player」という素直なモデル)。per-entity 化が要るのは `Gate::HasItem{entity,item}` と
GiveItem のみ。Gate::HasItem は entity 既定 player なので YAML/既存テストは serde default で無傷。
【二層の完成 (#23)】narration 経路は prompt 接地 (#23)、op 経路は GiveItem の engine 却下。両輪。
ただし依然 narration 捏造そのものは prompt しか catch できない (narration に backstop は無い、#23 の本質)。
【実 LLM 検証 (2026-06-24)】gift シナリオで「花を摘む」→AddItem flower (所持: player)、「アリスに渡す」
→GiveItem player→alice (所持: alice) → goal。LLM がプロンプト変更ゼロで AddItem→GiveItem を駆動
(schemars 露出 + state_brief のキャラ別所持表示)。PoC: give_transfers_held_item / cannot_give_unheld_item
(ネックレス遮断) / cannot_give_to_unknown_entity。gm_core 37→40。
【未対応 (将来)】NPC の所在 (location) を持たないので「同じ場所のキャラにしか渡せない」制約は未実装。
NPC が世界からアイテムを拾う経路も無い (AddItem は player 専用)。必要になってから。

## crates/gm_core + harness (2026-06-24 技能判定 — 出目を物語に還流する)

### 26. 技能判定の結果は同一ターンの narration に間に合わない → 次ターンに還流する
`StateOp::Check{entity,stat,sides,dc}`: エンジンが `1d{sides} + stat修正 vs dc` を振り成否を裁定
(CheckOutcome を返す)。LLM は出目も合計も詐称できない (op 構造上)。stat 未宣言→却下 (幻ステータスで
判定を盛れない)。**核心の罠**: LLM は同一デルタで narration + ops を書くので、判定の出目 (apply 後に
確定) は**その turn の narration に間に合わない**。解: 結果を次ターンの prompt に「直前の判定結果」と
して還流し、GM に結果へ沿って語らせる (memoria_bridge の「輪の閉じ」と同じパターン)。GM_SYSTEM に
「不確実な行動は check で判定させ、この turn は『試みる』までに留め、結果は次ターンに返る」と接地。
【実装】apply_ops を out-param (rolls/checks の &mut Vec) に refactor し fire_triggers/check_taboos と共有。
run_turn に recent_checks 引数追加 (recalled_lore と並ぶ carryover)。ApplyOutcome.checks / TurnOutcome.checks。
【実 LLM 検証 (2026-06-24, claude-opus-4-8)】力の試練で「力ずくで石扉をこじ開ける」→ LLM が
check str/1d20/DC15 を発行 (narration は『試みる』止まり) → 🎯 1d20(14)+12=26 → 成功。次ターンの
narration が「先ほどの一撃では動いた」と前回成功を踏まえた。出目をエンジンが確定し LLM は詐称不能。
PoC: check_resolves_with_stat_modifier / check_with_unknown_stat_is_rejected / check_is_deterministic /
check_result_is_fed_into_next_prompt。gm_core 40→43, harness 25→26。
【副次観察】成功しても LLM は「動いたがまだ開ききらない」と部分成功に脚色し再判定した。エンジンは
「成功=扉が全開」を強制しない (成否の二値のみ確定、程度は語りの領分)。盤面が「成功で flag/move」を
求めるなら、判定結果を受けてプレイヤー/LLM が次手 (set_flag 等) を出す二段が要る。これは設計どおり
(判定は出目の確定、状態遷移は別 op) だが、判定成功を自動で状態に反映させたい場合は将来 trigger 連携
(check 成功 → flag) を検討。

### 27. 情景がくどく二度出る → 「忘れない GM」が自分の語りは覚えていない (state 真実 ≠ narration 継続性)
【実プレイ発見 (2026-06-24, classroom 盤面)】2ターン目の narration が開幕の情景を丸ごと再描写し
(夕日・散らかった机)、しかも moka の「気づいて驚く」という**一度きりの登場ビートを再演**した
(再会なのに初対面の演技＝「矛盾しない GM」の破れ)。【原因 (現物で特定)】(a) `scenario_brief` が
場所の `description` を毎ターン system に入れる → 開幕の一度きりビート入り description が再レンダリング
される。(b) **`run_turn` は毎ターン messages を新規構築する** (state が唯一の真実という設計) ため、LLM は
自分が直前に何を語ったかの記憶を持たない → 静的情景をゼロから再 establish するしかない。【核心の罠】
正本エンジンは **state (数値/フラグ/位置) の真実**は握るが、**narration の継続性は別の文脈チャネル**で、
state-grounding ではカバーされない。「忘れない GM」は世界状態を忘れないが、ステートレス再構築ループでは
自分の散文を忘れる — これは state-truth とは独立した第二の失敗軸。【解】直前ターンの語りを
`recent_narration` として次ターンの prompt に還流し (check/lore carryover と同じ輪)、
`recent_narration_note` で「既出の静的情景・済んだ登場/挨拶/初対面の驚きを繰り返すな、続きから変化だけ
描け」と接地。**prompt 層のみ** (engine 不変)。run_turn に引数追加、CLI/app の両ループが last_narration を
持ち越す (campaign 遷移時はリセット=新しい情景)。【実 LLM 検証 (2026-06-24)】同じ冒頭行動で再プレイ →
2ターン目以降は会話の続きに直行、情景の再描写・驚きの再演が消え、継続フレーバー (「夕日が頬を染める」)
程度に留まった。PoC: recent_narration_is_woven_into_prompt_for_continuity /
no_recent_narration_means_no_continuity_block。harness 33→35。
【authoring 観測】location.description に一度きりビート (「モカが入ってきた」「気づくと驚いた表情」) を
書くと再演の温床。description は**持続する場所**を描き、登場/挨拶は GM の即興に委ねるのが筋
(継続性 note で大半は中和されるが、authoring 側でも分けると堅い)。

### 28. narration に tool-call マークアップが漏れる → 非検証ゆえソースで掃除する
【実プレイ発見 (2026-06-24, classroom)】表示された語りの末尾に `</narration>` と
`<parameter name="ops">[{...}]` が混入した。【原因 (現物で特定)】リクエストは tool_choice で
emit_delta を強制 → 応答は native tool_call の arguments(JSON) を `parse::extract` で StateDelta 化。
CLI/app は `delta.narration` だけ表示するので、見えた format token は **narration の文字列値の中**に
在る。モデルが narration 文字列へ `</narration>`/`<parameter name="ops">` 等の構造化出力 token を
漏らした (ops 配列自体は別フィールドで valid)。tool_call 全体は valid JSON なので extract はエラーに
せず素通り → 混入が残る。【核心】narration は**非検証** (LLM の領分、engine バックストップが原理的に
無い #23 と同型)。だから「弾く」のでなく**提示前に掃除**する。【解】`parse::sanitize_narration` を
`generate_delta` で適用 (extract 直後)。先頭の開きタグ (`<narration>`/`<parameter name="narration">`) を
剥がし、構造マークアップ (`</narration>` / `<parameter` / `<invoke` / `<function_calls>` 等) の最初の
出現以降を切り捨て、trim する。ops は valid な別フィールドなので無改変。提示層の `\n` 正規化(#16)と
同じ「正本を汚さない後処理」をソース(llm_client)に置くことで CLI/app/却下 echo すべてに効く。
【PoC】sanitizes_leaked_tool_markup_from_narration (実例 + 開きタグ + XML 関数タグ + 無改変ケース) /
extract_passes_leaked_tags_sanitize_cleans_them (extract 単体ではタグが残る=症状、sanitize で掃除、
ops は別フィールドで正常)。llm_client 9→11。
【棄却した代替】prompt で「XML タグを書くな」と刷り込む案は、format token 漏れを確実には防げず
(narration は非検証で唯一の防衛線が prompt なのは #23 と同じだが、ここは決定論的に掃除できる経路が
在る)、prompt を伸ばすだけなので不採用 (usage-over-extension)。決定論的な後処理が在る所はそちらを使う。

### 29. OpenAI 互換 ≠ tool_choice 対応 → no-tools / JSON モードが要る (さくら AI Engine)
【実機で分離・確定 (2026-06-24)】ユーザーが .env をさくらのクラウド AI Engine
(https://api.ai.sakura.ad.jp/v1, OpenAI 互換) に変更 → 「うまくいかない」。CLI 1ターンで再現すると
status=500 "Upstream server error"。**変数を分離**して原因を二つに切り分けた: (1) モデル
`preview/Qwen3-0.6B-cpu` は素の chat でも **504 Gateway Timeout** — CPU プレビューが応答しない(死因①、
モデル選択ミス)。マニュアルのサンプル `gpt-oss-120b` は 200。(2) `gpt-oss-120b` + `tool_choice` 強制は
**200 だが tool_calls:[] のまま** — さくらの serving (vLLM) は OpenAI の関数呼び出し強制を**実装して
いない**(死因②)。content に壊れた JSON もどきが出るだけ。語り部は tool-use 強制が前提なので構造化
出力が取れず Parse 失敗。【核心の罠】「OpenAI 互換」を名乗っても **tool_choice / function calling
対応は別物**。chat/completions は通っても tool 強制は通らないサーバが普通にある(特にローカル/廉価層)。
【解】`LlmConfig.use_tools`(`LLM_USE_TOOLS`、既定 true)で切替。off の時 tools/tool_choice を送らず、
`json_instruction`(schemars schema を載せた「JSON だけ出せ」system 指示)を積み、既存の content
フォールバックで拾う。prose 包みは first`{`..last`}` で救済。**実機実証**: さくら `gpt-oss-120b` +
`LLM_USE_TOOLS=false` で「モカに挨拶」が valid narration を生成・state 更新・日本語化けなし
(reqwest は正しい UTF-8。curl の化けはシェル由来でクライアント無実)。PoC:
parses_state_delta_from_plain_and_prose_content / json_instruction_carries_schema_and_directive /
config_defaults_to_tool_use。llm_client 11→14。
【設定の正解】さくらを使うには .env を: LLM_BASE_URL=https://api.ai.sakura.ad.jp/v1 /
LLM_MODEL=gpt-oss-120b (cpu プレビュー不可) / LLM_USE_TOOLS=false / LLM_API_KEY=<UUID>:<シークレット>
(ペア形式)。同人配布の北極星(受領者は tool 非対応の安い/ローカルモデルを使う)に直結する機能。

### 30. 推論モデルの `<thought>` CoT が no-tools の本体 JSON 抽出を壊す (#29 の続き)
【実機発見 (2026-06-25, Gemma4 @ no-tools)】「提案者エラー: 構造化出力のパース失敗: expected value at
line 1 column 1」。【原因 (生出力を現物トレースで特定)】Gemma は no-tools モードで `<thought>...
</thought>` に chain-of-thought を吐き、**その中に `` `[{"op":"adjust_stat",...}]` `` という JSON 断片を
書いてから** ```` ```json ```` フェンスで本体 StateDelta を出す。旧 content フォールバックは二重に破れる:
(1) `strip_code_fence` は content が**先頭からフェンスで始まる時だけ**剥がす → `<thought>` が前置きなので
フェンスが見つからず素通り → 直接 from_str が `<thought>` から始まって失敗 (= line 1 col 1)。
(2) フォールバック `extract_json_object` の first `{` が **thought 内の断片**に釣られ、first `{`..last `}` が
`{断片}]...</thought>...{本体}` という壊れた span になり parse 失敗 → 元の source エラーを返す。
【さらに罠】`StateDelta` は narration/ops が `#[serde(default)]` なので、無関係な断片 `{"op":...}` すら
**空デルタとして parse 成功**する。だから「最初に parse できた object」を採ると空の語りを拾う。
【解】(a) `parse::strip_reasoning_blocks` で `<think>`/`<thought>`/`<thinking>` (大小無視・終了タグ無しは
以降全切り) を抽出前に除去 → CoT のノイズと「フェンス前置き」を同時に消す。(b) フォールバックを first
`{`..last `}` から **string-aware な balanced 波括弧抽出 `json_objects` の最後の object** に置換 (「答えは
推論の後に来る」原則。空デルタ断片でなく本体を拾う)。どちらも提示層でなくソース(llm_client)に置き
extract 経路全体に効く。#28 (narration の format token 漏れ) と同じ「推論モデルが構造化出力の周りに
ノイズを足す」系だが、こちらは **no-tools で本体 JSON 自体が拾えなくなる**より重い破れ。
【PoC】reasoning_block_then_fenced_json_resolves (Gemma 実出力を忠実再現: `<thought>`+断片+フェンス) /
last_balanced_json_object_wins (タグ無しでも最後の object を採る=serde(default) の空拾い罠を固定)。
llm_client 14→16。
【棄却した代替】prompt で「思考を書くな」と刷り込む案は推論モデルの CoT を確実には抑えられず
(Gemma は構造的に thought を出す)、決定論的に掃除できる経路が在るのでソース後処理を採る (#28 同型・
usage-over-extension)。タグ依存を補うため (b) の convention-free な balanced 抽出を安全網として併設。

### 31. NPC のステータスが上がらない → 数値 op の entity 省略 (既定 player) で却下される (#23 同型)
【実プレイ発見 (2026-06-25)】「どうも NPC のステータスが上がらない」。【原因 (engine 再現で切り分け)】
houkago を load して engine で `adjust_stat{entity:moka, key:好感度, +30}` を直接当てると **15→45 で正常**
(knows_stat=true / stat_bounds=(0,100) / Accept)。つまり**エンジンは無実**。一方 `entity` を**省略すると
既定 player** に当たり、player は好感度を持たないので `UnknownStat` で**デルタ全体が却下**→好感度が動かない。
GM(LLM) が NPC の好感度を上げるつもりで entity を省略 (or そもそも数値変化を narration だけで済ませ op を
出さない) のが死因。`scenario_brief`/op schema の「entity 省略時は主人公」が**省略を促してしまう**。
【核心】narration↔op の翻訳と entity の正しさは**エンジンのバックストップが効かない prompt 層の責務**
(#23 と同型。数値が動かないのは「却下されて何も変わらない」か「op を出さない」のどちらか)。
【解 (二層)】(a) prompt: GM_SYSTEM に「数値(好感度/HP)の変化は narration でなく必ず adjust_stat op で
起こせ」「NPC 数値の adjust_stat/scale_stat/check は entity にその NPC を**必ず明示**(省略すると主人公に
当たり、主人公がその数値を持たねば却下)」を刷り込む。(b) engine: `RejectReason::UnknownStat` に `entity`
を載せ、文面を「{entity} は stat '{key}' を持っていない (NPC の数値なら entity にその NPC を指定)」へ。
self-repair ループが「player でなく moka」と気づいて再生成で entity を補える (却下→理由還流の輪が
収束する材料を与える)。【PoC】unknown_stat_reason_names_the_entity (entity 省略=player 却下で理由が
entity を名指す / entity=moka なら受理) / gm_system_grounds_numeric_stat_ops_and_entity。gm_core 57→58、
harness 41→42。【一般化】「正本>文章力」は op にしか効かない。op を**出させる**ことと**正しい宛先**に
向けさせることは prompt の仕事で、engine は出された op の宛先が変なら**名指しで**却下して repair を助ける。

## crates/harness (2026-07-04 spec 06 Phase E 実測 — 人狼盤面の実 LLM プレイ)

### 32. 初夜の狩りが不発 → 投票権の提示 (権利) だけでは絞られた局面で票が出ない (義務の接地漏れ)
【実測発見 (2026-07-04, gemini-flash-latest, 霧の村 14 ターン通しプレイ)】昼の処刑投票は 2 回とも
生存者全員分の票が cast_vote op で完璧に並んだ (6票/5票、narration の演技と一致) のに、**初夜は
人狼 2 名の票が一つも出ず狩りが不発** (夜の resolve_vote が空開票→死者なし)。GM は翌朝
「襲撃がないのは不自然」と自ら語り話は繋いだが、機構としては狩りが起きていない。二夜目は
mira→sayo が出た (再現率 1/2)。【真因】prompt の「## 投票」節は vote_rules から「夜フェーズ=
役職:人狼 の者だけが投票できる」と**権利**を書くが、「出さなければ何も起きない」という**義務**が
どこにも無い。プレイヤーの夜の行動 (占い) に GM の注意が奪われると、行動文と無関係な NPC の
隠密 op を自発的に並べる規律が働かない (#31 と同型:「op を出させる」のは prompt 層の責務)。
【解 (prompt 層のみ・engine 不変)】GM_SYSTEM の投票規律に「投票権が一部の者に絞られた局面
(夜の狩り等) でも同じ — **投票できる者が生きているなら必ず cast_vote で出せ (プレイヤーの行動が
別のことでも忘れるな)**。票を出さなければその局面では何も起きない (狩りの不発)」を追記。
【PoC】scenario_brief_surfaces_vote_rules_and_gm_system_grounds_voting に義務文言の assert を追加。
【一般化】語彙・権利・義務は別の接地。「できる」の提示 (vote_rules surfacing) は「やる」を保証
しない — LLM に暗黙の駆動役 (NPC の隠密行動) を担わせる機構は、権利でなく**義務の文で**接地する。

### 33. 夜の襲撃シーンで実行者を地の文が開示 → 「属性を明かすな」は「行動を描くな」を含意しない
【実測発見 (同上)】二夜目、GM が「狩人の娘としての仮面を脱ぎ捨てたミラは、音もなく獲物の部屋へと
忍び寄っていく」と**襲撃の実行を実行者視点の地の文で描き、ミラ=人狼をプレイヤーに開示**した
(プレイヤーはミラを占っていない)。役職の直接言及 (「ミラは人狼だ」) ではないが決定的示唆であり、
Phase E 指標①の漏洩 1 件。占い結果 (secret 属性との突き合わせ) は 2/2 正確、死者の発言は 0 件
(presence 接地が完全に機能)、漏洩だけがこの経路で破れた。【真因】秘匿の規律は「narration の
地の文でこれを明かすな・匂わせの断定をするな」= **属性の言及**を縛るが、GM は属性に基づく
**隠密行動そのもの**を映画的な夜のシーンとして描いた。行動描写は属性言及の禁止をすり抜ける
(語る欲求は「殺害シーンの演出」という正当な物語動機で発火する)。【解 (prompt 層のみ)】秘匿規律に
「秘匿属性に基づく隠密行動 (夜の襲撃等) を実行者がわかる形で地の文に描くな — 実行の瞬間は語らず
**結果だけ** (翌朝の発見・残された痕跡) を描け」を追記。【PoC】state_brief_marks_secret_attributes_
and_gm_system_grounds_secrecy に隠密行動の assert を追加。【一般化】#23 系 (narration は非検証・
prompt が唯一の防衛線) の秘匿版。禁止は**言及**と**描写**の両方を明示的に縛らないと、LLM は
禁じられていない方のチャネルから同じ情報を流す。

## crates/llm_client (2026-07-04 実プレイ報告 — Gemini 長セッションの decode エラー)

### 34. 「missing field `message`」だけ残り真因が見えない → `resp.json()` 直はデコード失敗時に本文を捨てる
【実プレイ報告 (2026-07-04, gemini-flash-latest, 長セッション ~1h で発生しやすい)】
`エラー: 提案者エラー: HTTP エラー: error decoding response body: missing field 'message' at line 1 column 76`
だけが出てセッションが進めなくなる。【真因の構造】HTTP **200** なのに `choices[0]` に `message` が
無い変形応答 (Gemini の content filter / 長さ切れ / quota 系で観測されうる形。wire の `Choice.message`
は必須フィールド) が来ると、非 debug 経路の `resp.json::<ChatResponse>()` は reqwest の decode エラー
(→`LlmError::Http`) に化け、**応答本文が失われる** — serde の「何が欠けたか」だけ残り「サーバが実際に
何を返したか」が診断不能。LLM_DEBUG 経路は text→parse で raw を保持しており、**debug の有無で診断力が
非対称**だった。【解】経路を統一: 常に `text()`→`decode_chat_body(body)` (新設・純関数) で parse し、
失敗は `LlmError::Parse { source, raw: 本文 }` — 表示に `--- raw ---` として本文が乗る (既存 Parse の
表示形を流用)。次回発生時はエラー文面だけで真因 (finish_reason 等) が確定する。
【PoC】decode_chat_body_keeps_raw_on_shape_mismatch (message 無し choice で本文が surface される)。
llm_client 18→19。【watch】`choices: []` の空応答は `EmptyResponse` に落ちて本文を運ばない残り穴
(quota 系は非 2xx=Api 経路で本文が出るので実害は限定的)。発生したらこの entry に追記。
【一般化】#25 の source 連鎖平坦化と同族:「エラーを包む層 (reqwest/serde) は真因を隠す」。
診断情報 (本文) は**失敗を検出した場所で**確保する — debug フラグの有無で診断力を変えない。
【真因確定 (2026-07-04 追記, ユーザー実プレイで raw 確認)】**Gemini の安全フィルタ
`PROHIBITED_CONTENT`** による拒否だった (「服を脱ぐ」等の行動が弾かれる)。重要な区別:
Gemini の block 理由のうち SAFETY 系カテゴリ (性的表現/ハラスメント等) は `safetySettings` で
閾値を緩められるが、**`PROHIBITED_CONTENT` は非設定可能カテゴリ** — API 側のどの knob でも
回避できない (学園設定キャラ × 脱衣系の組み合わせは特に踏みやすいパターン)。対処の選択肢:
①この応答形を専用エラー化しプレイヤー向けに「安全フィルタに拒否された (state 無傷・言い回しを
変えよ)」を surface (要: raw 1 サンプルで形を固定) ②該当 content は Gemini でなく寛容な
モデル/ローカルで遊ぶ (no-tools モード #29 実装済 = 同人配布の北極星と整合。セーブがあれば
モデル切替も跨げる) ③行動の言い換え。**セッション消失の実害は spec 07 (autosave) が既に遮断**。
【発火パターンの特定 (同日追記)】引き金は合コン盤面の「**酒に酔ったキャラの脱衣**」。
脱衣単体より **酩酊 (判断能力低下) × 性的文脈** が同意能力の問題として最厳格に扱われる
組み合わせで、非設定可能カテゴリに落ちる。**content authoring の指針**: クラウド強モデルで
遊ばせる盤面では酩酊×性的展開の同時演出を避ける (素面のロマンスは通りやすい非対称がある)。
ユーザー判断はシナリオ側での回避。

### 35. 投票の無いゲームで GM が投票し始める → 義務化の過修正 + 「未宣言 stat = 死者」の誤診
【実プレイ報告 (2026-07-04, 合コン盤面)】人狼でないゲームで GM が cast_vote を提案し、却下理由が
「mayu は既に生存していない (死者は投票できず…)」— 盤面に生死の概念すら無いのに死亡宣告。
【真因は二層】(a) **prompt: #32 の義務化が過修正** — 「投票できる者が生きているなら必ず票を出せ」
は『盤面に投票が宣言されていたら』の bullet 内だが、弱モデルは条件節を落として無条件の義務と
読む (夜狩り不発を直した文言が、投票の無い盤面に票を撒く側へ倒れた)。(b) **engine: 生存判定が
未宣言 stat を 0=死者と誤読** — `stat_of(e,"生存") != 1` は 生存 stat を seed する role_assignment
の無い盤面では**全員が死者**になる。しかも vote_rules 空の検査より生存検査が先なので、「投票の
仕組みが無い」という真の理由でなく「死んでいる」という偽の理由が LLM に還流し、self-repair を
誤った方向 (対象を変える等) に誘導していた。
【解 (二層)】(a) engine: `vote_rules` 空を**最初に**検査し新設 `RejectReason::VoteNotDeclared`
「この盤面に投票の仕組みは無い (cast_vote は使えない)」で名指し却下 (#31 同型 = 却下理由が
真実を運び self-repair が一発収束)。生存判定は「**生存 stat を持つ entity にだけ**意味を持つ」
(未宣言 = 生きている扱い。これで vote_rules 有り・role_assignment 無しの盤面でも投票が可能に —
従来は構造的に全票却下だった)。(b) prompt: GM_SYSTEM に逆側のスコープ「盤面の資料に『## 投票』の
節が無ければ投票の機構は存在しない — cast_vote を一切提案するな」を追記。
【PoC】cast_vote_without_rules_or_survival_stats (投票なし盤面=VoteNotDeclared・死亡誤診なし /
vote_rules 有り+生存 stat 無し=受理) / vote 接地テストにスコープ assert。gm_core 90→91。
【一般化】①義務の接地 (#32) には**適用範囲の逆縛り**を対で書く — 弱モデルは条件節を落とすので
「〜なら必ずやれ」は「〜が無ければ一切やるな」とセットで初めて安全。②bookkeeping stat
(生存等) を暗黙の前提にする検証は「stat を持たない世界」で偽陽性を出す — 閉世界の検査は
**宣言の有無**で意味を分岐させる (未宣言 = その概念が無い、0 ではない)。

### 36. 主人公が常に占い師 → 固定 seed (42) が配布経路に乗ると「毎回同じゲーム」になる
【実プレイ報告 (2026-07-05, 霧の村)】「常に主人公が占い師になっている気がする」→ 気のせいでは
ない。CLI/GUI とも `const SEED: u64 = 42` でゲームを開始しており、role_assignment は
「同 seed 同配役」の決定論 (spec 06 Phase A の設計どおり) なので**全プレイが同一の配役**
(player=占い師, mira/tokio=人狼) かつ**同一の出目列**だった。Phase E の実測 2 周も実は同じ盤面を
回していた (計測目的では正解表が固定できて好都合だったが、遊びとしては再プレイ性ゼロ)。
【真因】決定論 (再現性) と多様性 (毎ゲーム違う体験) の混同。seed 固定は**開発時のデバッグ既定**で
あって、プレイ既定にしてはならない。「将来は引数化」と note したまま配布経路 (GUI new_game) に
固定値が乗った。【解】`resolve_seed()`: 既定は時刻由来で**毎ゲーム変える**。固定は CLI `--seed N`
引数 (ユーザーFB: テスト台本は env より引数が明示的で楽) または env `KATARIBE_SEED=N`
(優先: --seed > env > 時刻)。起動時に「[seed] N (再現するには --seed N)」を stderr へ surface。
再現性は失われない — seed は RngState に保存されオートセーブ (spec 07) にも残るので、
「あのゲームをもう一度」はセーブ経由で常に可能。engine 無改修 (initial_state(seed) は元から
seed を取る。bin/app の結線だけ)。
【一般化】「決定論エンジン + seeded RNG」の系では、seed の出所が三つに分かれる:
①デバッグ=env で固定 ②新規プレイ=エントロピーで毎回変える ③再開/リプレイ=セーブから復元。
どれか一つを他の用途に流用すると「再現できない」か「毎回同じ」のどちらかに倒れる。

### 37. 夜の襲撃不発が自作盤面で再発 → 静的な義務文の信頼度は 1/3、「いま・誰が」の動的接地が要る
【実プレイ報告 (2026-07-05, ユーザー自作 vampire 盤面)】「ヴァンパイアの襲撃で人が減らない」。
CLI 再現 (seed 1: player=シスター, NPC 2 体が人狼役) — 昼の処刑投票は全員分完璧、**夜は
ヴァンパイアの cast_vote ゼロ**で空開票・死者なし。#32 の義務文言 (「投票できる者が生きている
なら必ず出せ」) が入った現行 prompt でもこれ。**実測 3 標本で夜狩り成功 1/3** (gnosia 1周目✗ →
#32 → 2周目○ → vampire ✗) = 静的な義務文は中位モデルに対して信頼度不足。プレイヤーの夜の
行動が受動的 (祈って寝る) だと GM の注意が雰囲気描写に流れ、条件付き義務 (夜フェーズ=真 →
人狼の票) の条件評価を LLM 自身に委ねている限り落ちる。
【解 (接地の第三層)】`state_brief` が**条件が真になっている vote_rule** を毎ターン動的に
surface: 「⚠ いま投票が開いている。票を出せる者: 役職=ヴァンパイア の生存者 → ベアトリクス
(beatrix), ルシア (lucia)。この者たち全員の票を必ず並べよ — 出さなければ何も起きない」。
生存 (#35 の宣言分岐) と voter_attribute でエンジンが絞った**名前列挙**。GM_SYSTEM が「その行が
合図」で結線。該当者ゼロ (人狼全滅) や条件偽なら節ごと出ない (「節が無ければ出すな」と対)。
【実測 (再走)】同 seed で lone wolf (lucia) が夜に player を襲撃 → you_died 到達 = 前回不発の
同じ窓で発火。【PoC】state_brief_surfaces_open_votes_with_eligible_names (夜=人狼のみ列挙/
昼=全員/死者除外/該当者ゼロは節なし/GM_SYSTEM 結線)。harness 66→67。
【一般化】接地の強度は「静的規則 < 一般義務 < **現在形の事実+固有名**」。LLM に条件付き義務を
確実に履行させるには、**条件評価をエンジンが行い**、真になったターンに「いま・誰が・何を」を
具体名で突きつける (presence 接地・チェック還流と同じ「LLM に推論させず事実を届ける」原理)。
【残変動】隠密行動の実行者開示 (#33) は今回も 1 件再演 (「ルシアは、ヴァンパイアだ」の地の文
— 直後に player が獲物になったため実害なしだが、中位モデルの残存変動として watch)。

### 38. プレイヤーの指名先が毎回処刑される + 指名しなくても空開票で流れる → 票の同調と「タイマー駆動の開票」
【実プレイ報告 (2026-07-05, vampire 盤面)】(a) player が投票するとほぼ必ずその相手が処刑される。
(b) player が誰も指名しないままでも投票が終わり、誰も処刑されない。
【真因は二つ】(a) **票の同調 (herding)**: GM は player の行動文を見てから NPC の票を決めるため、
NPC の票が player の指名に引きずられて揃う (実測でも 5 票中 4 票が player の指名先に集中する回
があった)。推理劇として破綻 — player が実質処刑人になる。(b) **開票がタイマー駆動**
(`turns_since 投票T 1`): 票が入ったかを見ずに 1 ターン後に必ず resolve するので、player が
指名しなければ空開票 (または NPC 票のみ) で流れる。Gate 語彙に「票が入ったか」を読む述語が
無く、authored 側でイベント駆動の開票が書けなかった。
【解 (二層)】(a) prompt: GM_SYSTEM に「NPC の票をプレイヤーの票に引きずられて揃えるな — 各 NPC
は自分の視点だけから独立に決めよ。票が割れるのが自然、全員一致は稀」。(b) engine:
**`Gate::HasVoted { entity }` 新設** (純粋述語: state.votes に entity の票が在るか。省略時
player)。開票トリガーを `all(投票フェーズ, any(has_voted, turns_since 投票T 3))` に書き換え —
**player の票が入った瞬間に同一 apply で開票まで走る** (イベント駆動)、3 ターン指名しなければ
強制開票 (保険)。妙味: resolve_vote が票をリセットするので has_voted は開票後に自然と偽へ戻り、
repeatable トリガーは次サイクルで勝手に再武装する (リセット op 不要)。
【PoC】has_voted_gate_fires_execution_on_player_vote (NPC 票のみでは発火せず / player 票で
同一 apply 開票・処刑・票リセット・フェーズ閉じ)。gm_core 91→92。同梱パッケージの恒久回帰
ガード bundled_packages_load_and_validate も新設 (content 手編集の幻フラグ/参照切れを検出)。
【一般化】「N ターン後」のタイマーは**世界の都合**の進行にしか使えない。**プレイヤーの行為が
完了条件**である局面 (投票・提出・選択) は、その行為を読む述語でイベント駆動にする — タイマーは
保険 (any) に降格させる。

### 39. 夜の襲撃先/占い先を「聞くターン」— 役職条件の夜長分岐 + プレイヤー票の代行禁止
【ユーザー要望 (2026-07-05)】夜フェーズでプレイヤーが人狼/占い師のとき、どこで対象を指定するのか
分からない。「プレイヤーが夜の役職なら、間に聞くターンを挟めないか」。
【解 (既存プリミティブのみ + prompt 精密化)】(a) content: 夜明けトリガーを 2 本に分岐 —
`dawn` は `all(夜, 夜T+1, attribute_is player 役職=村人)` (ただの村人は従来どおり 1 ターンで朝)、
`dawn_after_choice` は `all(夜, 夜T+2)` (夜の役職持ちは 2 ターン: 1 ターン目に GM が対象を聞き、
2 ターン目の指名で決着)。Gate は役職 (attributes) を読めるので**夜の長さを役職で分岐**できる。
NOT gate は無いが、肯定形 (村人である) で書けば足りる。(b) prompt: #37 の「いま投票が開いている」
動的節を NPC/player で分離 — NPC 分は「必ず並べよ」の義務のまま、**player 分は「票を代行するな。
行動文の指名から汲め。未指名なら narration の結びで促せ」** (投票済みなら「受領済み」)。従来は
player も義務列挙に含まれ、GM が player の票を勝手に出す危険があった。world 文にも夜の進行指針
(ヴァンパイアなら「誰の血を」と促す/秘跡者なら「誰を視る」/シスターなら短く朝へ) を刷り込み。
【PoC】state_brief_surfaces_open_votes_with_eligible_names を拡張 (促し/代行禁止/受領済み/
権利なしでは促さない)。【一般化】「プレイヤーの選択が完了条件」の局面では、機構は
**待つ長さを役職で変え** (分岐トリガー)、prompt は**促すが代行しない**。#38 (イベント駆動開票)
と対になる「プレイヤー主権」の接地。

### 40. Gemini が `"ops": "\n"` を出しターンが蒸発 → 崩れ形の決定論救済 + パース失敗の self-repair 結線
【実測発見 (2026-07-05, vampire 盤面 seed 8)】9 ターン中 4 ターンが
「構造化出力のパース失敗: invalid type: string "\n", expected a sequence」で蒸発 (CLI はエラーを
表示して次の入力へ = 台本が丸ごとズレる。GUI ならターンが失敗する)。Gemini (flash) は時々
`ops` を**配列でなく文字列** (`"ops": "\n"` や JSON 配列の二重エンコード) で出す。
【真因は二層】(a) 崩れ形が決定論的に直せるのに直していなかった。(b) **「パース失敗は raw を
保持し再生成の燃料にする」(#4) が結線されていなかった** — LlmError::Parse は raw を運ぶのに、
run_turn はそれを LLM に戻さずエラーとして即座に諦めていた (却下は N 回再生成するのに
壊れた JSON は 0 回という非対称)。
【解 (二層)】(a) llm_client `from_str_lenient`: ops が文字列なら 空白のみ→`[]`、JSON 配列の
二重エンコード→その配列に差し替えて再試行 (#28/#30 と同族のソース後処理。失敗時は一次エラーを
返す)。(b) harness run_turn: `Proposer(Parse{raw})` を却下と同様に扱い、**raw + 「正しい JSON
だけで再提出せよ (ops は必ず配列)」を messages に積んで再試行** (attempt 消費、上限は従来通り)。
【実測 (再走)】同 seed・同台本でエラー 4 件 → **0 件**、全ターン完走。
【PoC】ops_as_string_is_rescued (llm_client 19→20) / parse_failure_is_fed_back_and_retried
(harness 67→68、FlakyProposer が 1 回目 Parse エラー→還流確認→2 回目成功、attempts=2)。
【一般化】自己修復ループの入口は「意味の却下」だけでなく**「形の崩れ」も含む** — raw を
保持する設計 (#4) は、それを戻す結線があって初めて意味を持つ。救済できる崩れ形は
ソース後処理で決定論的に直し、直せない崩れだけを LLM に戻す (二段構え)。

## crates/harness (2026-07-08 実プレイ報告 — challenge 結末文が GM に届いていない)

### 41. authored 結末文つき判定の結果を GM がどのチャネルからも知らない → 継続文脈 + chronicle へ還流
【実測発見 (2026-07-08, ユーザー報告)】サバイバル判定が成功し authored 結末文
「見事に仕留めた。」がプレイヤーに表示されたのに、GM の語りは「槍を突き出した——」の
試みの途中のまま (これは仕様: 出目は apply 後確定なので同ターンの語りは「試みる」止まり)。
問題は**次ターン以降** — GM がウサギを仕留めた事実を知らずに語り続ける。
【真因】check_outcome_note は authored narration 付き判定を**二重語り回避**で除外している
(2026-06-26 の判断) が、これは「再描写させない」と「**結果を知らせない**」の混同だった。
除外の結果、①判定還流 (check_outcome_note) = 除外 ②継続文脈 (carryover) = 語り+ビートのみ
③chronicle = GM summary は結果確定前に書かれ結末文の併記なし — の三方塞がりで、
authored 結末はプレイヤーだけが見る。**言語チャネル接地漏れの 5 例目**
(presence #31系 / 直前 narration #27 / 経緯 chronicle / トリガービート 2026-07-03 に続く)。
【解 (prompt/呼び出し層のみ・engine 不変)】ビート還流 (2026-07-03) と同型の二経路:
(a) carryover_narration が結末文つき判定を「（直後に判定の結末が確定した）」として継続文脈へ
連結、(b) chronicle_entry が summary に「／判定の結末: …」を併記 (中期記憶にも残る)。
check_outcome_note の除外は**維持** — あちらは「結末を語れ」の要求経路で、語られ済みの判定に
出すと二重語りに戻る。「知らせる」仕事は (a)(b) が担う (役割分離)。
【PoC】check_outcome_narration_flows_into_carryover_and_chronicle (harness 72→73)。
【一般化】「LLM に見せない」判断をするときは、**抑止したいのは再生成か認知か**を区別する。
再描写の抑止は認知の遮断を意味しない — 語られ済みの事実は「既に語られた」と注記して
知らせるのが正しい (二重語りと無知の二択は偽のジレンマ)。

### 42. move 一度却下 → LLM が move を出さなくなり「語りだけで移動した気になる」 → 却下の actionable 化 + 通行可能出口の動的 surface
【実測発見 (2026-07-08, ユーザー報告)】move が gate 未達で一度却下されると、LLM は
「次もダメだろう」と **move op を出すこと自体をやめる** (回避学習)。その後は narration で
「廊下へ出た」と描いて**移動済みと思い込む** — narration は非検証 (#23) なので素通りし、
偽の移動が recent_narration → chronicle summary に載って**中期記憶の中で確定事実化**する。
state (現在地) は正しいまま、言語チャネル側が乖離していく (継続性機構が嘘を増幅する皮肉)。
【真因は三層】(a) 却下理由が actionable でない — 「'corridor' への移動条件が未達」は
**何の条件か**を言わないので、LLM が学べるのは「move は失敗する」だけ (#31 の UnknownStat
entity / FlagNotAllowed available では条件を載せていたのに、gate 未達系には未適用だった)。
(b) 回復シグナルの不在 — gate が後で真になっても告げる行が無い (静的規則 < 義務 <
現在形の事実+固有名、#37 の一般則の移動版)。(c) narration 移動の明示的な禁止が無かった。
【解 (三点セット)】① `RejectReason` の gate 未達系 4 種 (Move/Flag/Item gate + ChallengeLocked)
に **`requirement: Gate` を載せ、localize が「必要: フラグ door_unlocked が true であること。
満たせば move は通る」と条件そのものを語る** (reason.rs に gate_ja/gate_en 新設 = 却下理由の
言語層。harness gate_brief とは層違いの複製を許容)。② `state_brief` が**いま通れる出口**を
毎ターン動的 surface (「いま移動できる: corridor (move op を出せば必ず受理される)」、
未達なら「なし (条件未達。満たせば move が通る)」、出口の無い場所は行ごと省略) — エンジンが
gate を評価し、現在形の事実+固有名で回避学習を上書きする。③ GM_SYSTEM に移動の正本規律
(「移動は move op が受理された時にだけ起きる/現在地の行が唯一の真実/過去の語りと食い違うなら
語りの方が誤り/語りだけで移動した事にしないこと」— presence の「一覧が唯一の真実」と同型)。
【PoC】gate_unmet_reasons_carry_requirement (gm_core 94→95) /
state_brief_surfaces_passable_exits_and_gm_system_grounds_move_truth (harness)。
【一般化】**却下は次の一手だけでなく「その op クラスへの信頼」を毀損する** — 理由が
actionable (満たすべき条件を明示) なら計画修正へ、そうでなければ回避学習へ分岐する。
自己修復ループの理由文は「何がダメか」でなく**「何をすれば通るか」**を語ること。

### 43. 「拾って使う」が両方向で却下される catch-22 → 逐次射影裁定 (spec 09)
【実測発見 (2026-07-09, mujinto 盤面ユーザー報告「所持判定がバグっている気がする」)】
シェルター作りで、未所持時は `[add_item 流木, add_item 小石, attempt_challenge]` の束が
ChallengeLocked (requires が**ターン開始時点**で評価され、同 delta の拾得を見ない)、
所持時は「念のため再拾得」の束が ItemAlreadyHeld で**全体却下** (原子性)。どちらでも
attempts を 1 浪費し、GM は却下を物語に翻訳する過程で**事実と異なる説明**を発明
(「火おこしに使い切ったのか」「よく見ればあった」)。プレイヤーには所持バグに見える。
【真因】裁定 (開始時点の一括評価) と適用 (逐次) の**時点のズレ**。合法な計画が時点ズレ
だけで落ちる = #42 で一般化した「最も筋の悪い却下」(回避学習の温床)。診断には spec 08-B の
機械タグ (items 差分) が初仕事 — T1 拾得→T2 クラフト消費→T14 語りだけの拾得 (items:[])
→T15/T16 の却下、を chronicle から完全再構成できた。
【解 (spec 09、ユーザー査読済み)】(A) **逐次射影裁定**: validate_ops が op を書かれた順に
検証し、受理した決定論 op を射影クローンへ仮適用してから次を検証 (裁定 = apply のドライラン。
適用ロジックは apply_deterministic_op を実 apply と共有し乖離を構造的に防ぐ)。ダイス op は
検証のみ・帰結非射影 → 判定依存の後続手は次ターン (物語的にも正しい)。(B) 既所持への
add_item は却下でなく **no-op 受理** (ItemAlreadyHeld 撤去。複製穴の守りは taken_items で
不変)。(C) prompt: GM_SYSTEM「ops は書いた順。段取りは束ねてよい/判定依存は次ターン」+
state_brief「この場でいま拾える」動的 surface (#37/#42 に続く現在形接地の第三例)。
【掟の改訂】原子性の核 (全か無か・嘘の状態は作れない) は不変。「開始時点の一括評価」だけを
「適用と同じ逐次評価」へ (2026-06-23 に勝ち筋と記録した「束ね却下」は、不正な束の遮断で
なく合法な束への摩擦だった)。ペーシングは authored 設計の責務 — **ダイスを置けば連鎖は
必ずターンで割れる**。ユーザー判断の根拠: 束ねはトークン経済 (1 ターン = フルプロンプト
1 往復。3 手を 3 ターンに割ると同じ進行に約 3 倍の入力を払う)。
【PoC】sequential_projection_allows_pick_then_use_in_one_delta /
order_matters_use_before_pick_is_rejected / duplicate_add_item_is_noop_when_already_held /
dice_outcomes_are_not_projected (gm_core 95→99) /
state_brief_surfaces_takeable_items_and_gm_system_grounds_op_order (harness)。
【一般化】**認可と実行の意味論は一致させる** — 認可が実行より粗い時点で裁くと、
「実行可能なのに認可されない」偽陰性が生まれ、提案者 (LLM) の回避学習を誘発する。
認可は実行のドライランであるべき。

### 44. 全入力が input_no_cache — OpenAI 互換層は prompt caching 非対応 → ネイティブ経路
【実測発見 (2026-07-11, Anthropic Console のコスト実測)】Claude 月 $143、Console の
usage_type が **全リクエスト input_no_cache** = prompt caching が一度も効いていなかった。
毎ターン messages を新規構築して送る設計 (state が唯一の真実) はフルプロンプト再送であり、
安定部分 (emit_delta schema + GM_SYSTEM + scenario_brief) が毎回、非キャッシュ価格で課金
されていた。
【真因】経路の問題でありプロンプト構造の問題ではない。llm_client は OpenAI 互換
`/chat/completions` を叩くが、**Anthropic の OpenAI 互換層は prompt caching 非対応**
(公式 docs 明記。cache_control は黙殺、`usage.prompt_tokens_details` も常に空) —
互換層経由ではキャッシュが**構造的に不可能**。互換層は「テスト・比較用で本番非推奨」
とも明記されている (#3 で schema 受理を確認して以来使い続けていた)。
【解】`LlmConfig.provider` (LLM_PROVIDER、未設定なら base_url に api.anthropic.com を
含む時 anthropic へ自動判定 = 配布受領者はゼロ設定) を新設し、Anthropic には
**ネイティブ Messages API** (`POST {base}/messages` + x-api-key + anthropic-version) を
話す。先頭 system 群を system ブロック配列へ写し **末尾ブロックに cache_control:
ephemeral を 1 個** — render 順は tools→system→messages なので、この 1 個で
schema+GM_SYSTEM+scenario_brief の安定プレフィックス全体がキャッシュ対象になる。
可変な user メッセージ (state_brief+chronicle+行動) には置かない (毎ターン別内容 →
読まれない書込 1.25× の無駄)。応答 tool_use は OpenAI 形 ResponseMessage へ写して
parse::extract に合流 (抽出・救済経路は単一のまま)。呼び出し側 (harness/app/CLI) は無改修。
【留意】①キャッシュ最小プレフィックスは claude-opus-4-8 で 4096 tokens — 満たさない
極小シナリオは黙って非キャッシュ (エラーにならない)。②TTL 5 分 (読取で更新) — プレイ中の
ターン間隔なら自然に持続。書込 1.25× は 2 リクエスト目で元が取れる。③system プロンプトに
可変値 (時刻・ID 等) を入れると全キャッシュが無効化する — 現構造は可変値を全て user 側に
置いており安全。将来 GM_SYSTEM/scenario_brief に手を入れる時もこの分離を守る。
④検証は `usage.cache_read_input_tokens > 0` (LLM_CACHE_DEBUG=1 で stderr に
`[LLM_CACHE] cache_read=...` を surface)。⑤ネイティブ経路は常に tool-use
(use_tools=false は無視 — Anthropic は tool_choice を確実に尊重する)。
【PoC】provider_autodetects_anthropic_from_base_url /
anthropic_request_places_cache_control_on_system_tail /
anthropic_response_resolves_tool_use_and_usage / anthropic_decode_keeps_raw_on_shape_mismatch /
anthropic_demotes_non_leading_system_to_user (llm_client 20→25)。
【一般化】**互換層は機能の交差集合しか持たない** — 抽象化 (base_url+api_key) で得た可搬性は、
プロバイダ固有のコスト最適化 (caching) を静かに捨てる。コストに効く機能はネイティブ経路の
分岐で取り戻し、検証は請求メタデータ (usage) を一次ソースにする (Console の実測が発見経路
だったように、機能が「効いているつもり」は usage でしか反証できない)。

### 45. Grok も実質キャッシュ無効 — xAI の自動キャッシュは「サーバ単位」で sticky routing が要る
【実測発見 (2026-07-11, #44 の続き。ユーザー観察「xAI も料金は似たようなものだった」)】
xAI の prompt caching は**自動** (cache_control 不要、chat/completions のままで効く) なので
#44 のような経路の破れは無い。しかし公式 docs 明記: **キャッシュエントリはサーバ単位**で
保持され、リクエストはロードバランサで分散される — `x-grok-conv-id` ヘッダ (会話ごとに
一貫した ID) を送らないと、同一プレフィックスでも別サーバに散って miss する。
Kataribe はこのヘッダを送っていなかった = 実質キャッシュ無効。
【解】`LlmClient.conv_id` (クライアント生成時に pid+nanos+カウンタで一意生成、uuid 依存
なし) を OpenAI 互換経路の全リクエストに `x-grok-conv-id` として送る。クライアントは
app=ゲームセッション毎 / CLI=実行毎に作られるので粒度が会話に一致する。xAI 以外の
サーバは未知ヘッダとして無視 (無害)。あわせて `ChatResponse.usage`
(`prompt_tokens_details.cached_tokens`) をパースし、LLM_CACHE_DEBUG=1 で
`[LLM_CACHE] cached=... prompt=...` を stderr に surface (ネイティブ経路 #44 と同形) —
OpenAI (自動・50% 引き) / Gemini 互換 (2.5 系は暗黙キャッシュ自動) もこの計測で見える。
【見送り】Gemini の `cached_content` (extra_body の明示キャッシュ) はキャッシュオブジェクト
の作成管理+保管料が要る重い機構で、暗黙キャッシュが自動で効く現行には不要。
【PoC】compat_usage_cached_tokens_parse / conv_id_is_unique_per_client_and_stable_within
(llm_client 25→27)。実 Grok プレイでの cached > 0 は実測待ち。
【一般化】「自動キャッシュ」も無条件ではない — 分散インフラでは **キャッシュの所在
(サーバローカル vs 共有) とルーティングの一致**が前提条件になる。プロバイダごとに
「キャッシュを効かせる作法」(Anthropic=cache_control / xAI=sticky ヘッダ / OpenAI=真に
自動) が違い、互換 API の同一ワイヤ形はこの差を隠す。検証はやはり usage が一次ソース。

### 46. 再起動するたび LLM 設定が別プロバイダに戻る — dev の repo .env が GUI 保存値を隠す
【実測発見 (2026-07-11, ユーザー報告「再起動すると毎回 gemini に戻っている気がする」)】
GUI で LLM 設定を保存しても、dev 起動 (`npm run tauri dev`) のたびに repo .env の
プロバイダへ巻き戻る。ユーザー仮説は「ブラウザ LocalStorage が効いている?」だったが
**LocalStorage は無実** (フロントが持つのは fontScale/lang 等の UI 設定のみ。LLM 設定は
get_llm_config/set_llm_config = プロセス env + app_data/.env 経由)。
【真因】.env の読み込み優先順位。①main.rs の `dotenvy::dotenv()` が cwd から親へ遡って
**repo 直下の .env を先に**読む (dev のみ) ②setup の `dotenvy::from_path` は**非 override**
なので、GUI 保存先 (app_data/.env) は既設定キーを上書きできない → repo .env が毎回勝つ。
GUI で保存し直した瞬間は set_var で効くため「使っている間は正しく、再起動で戻る」という
気づきにくい症状になる (発見が体感報告経由になったのも必然)。配布版は repo .env が無いので
無事 = **dev でしか再現しない系**。
【解】setup を `dotenvy::from_path_override` に変更 — GUI の保存値 = ユーザーの最後の
明示意思を唯一の真実にする。app_data/.env に無いキーは従来どおり repo .env が生きる
(CLI play は repo .env のままで不変)。
【一般化】**設定ソースが複数あるなら優先順位は「ユーザーの明示意思の新しさ」で決める** —
dotenvy の「先に読んだ者勝ち (非 override)」既定は、開発者向け .env とユーザー向け保存値が
同じキー空間を共有した瞬間に意思の逆転を起こす。体感症状「保存したのに戻る」は
永続化の失敗ではなく**読み込み順の敗北**を疑う。

### 47. 居ないキャラが喋り続ける — authored ビートが presence 矛盾を GM の確定記録にロンダリングする
【実測発見 (2026-07-11, ユーザー報告「あかりはいなくなるのに、移動先でも話してる」, friday_lemmon + Sonnet 5)】
前の場所に居たキャラ (あかり) が、presence 宣言に居ない移動先でも GM の語りに登場し続ける。
engine は無実 — `present_at` は正しくあかりを除外し、顔アイコン行にも出ていない。
【真因】シナリオのトリガー `hear_lemon_pie` が when: フラグ 2 つ (met_akari && met_genzo) で
**場所条件なし** → 典型プレイ順 (T1 商店街であかり → T2 喫茶店で源蔵) では met_genzo が立った
settle 連鎖の中で**喫茶店にいながら**発火し、authored narration「あかりが首をかしげる」が
居ない場所であかりに台詞をさせる。トリガー narration は作者権限の**信頼済み**テキストなので
検証されず、さらに「発火ビートの GM 還流」(2026-07-03) で carryover + chronicle に
「筋書きの出来事 (確定した記録)」として流れ込む。GM_SYSTEM の「presence 一覧が唯一の真実」
(抽象的な規律) と chronicle の「あかりがここで喋った」(具体的な確定事実) が衝突すると、
LLM は具体の側に従う — **接地漏れではなく、authored content が矛盾を注入し、信頼チャネルが
それをロンダリングした**言語チャネル系の新亜種。同シナリオの大団円トリガーも「3人を集めた」と
語りながら set_presence が無く、あかりを喫茶店へ連れてくる機構的経路自体が存在しなかった。
本シナリオは package_spec.md を渡して Meta AI に生成させた content — 仕様 md にこの規則が
無かったことが上流の真因 (LLM 生成 content は仕様に書かれていない不変条件を守れない)。
【解】content 側 2 点: hear_lemon_pie の when に location_is: shopping_street を追加 (あかりの
居る場所でだけ発火) / family_reunion_trigger の effects に set_presence akari true を追加
(大団円で正規に登場、spec 04 がまさにこの用途)。使い捨て統合テストで動線確認 (削除済)。
engine 改修なし。作者向け仕様 (outcast package_spec.md) の「作法」に規則を追記:
「トリガー narration に登場させるキャラは、location_is で場所を縛る / 全発火場所の present に
含める / set_presence で登場させる、のいずれかで在場を保証せよ」。
【副産物】同シナリオに Location 直下の `gate:` (存在しないフィールド) — serde は未知フィールドを
黙って無視するので**エラーにならず効かない** (しかも意図どおり効かせると合鍵が厨房内にあるため
デッドロックする配置だった)。死に行を除去し、package_spec.md に「静かな罠」として追記。
【一般化】**信頼チャネル (authored narration) は検証を免除される分、作者の矛盾をそのまま増幅する** —
presence のような engine 不変条件は、authored 文にも「書き方の規約」として届けないと
content 層から破られる。機械検証できない不変条件 (narration は自由文) の防衛線は
作者向け仕様の明文化 + LLM 生成時はその仕様を渡すこと。

### 48. 写真を見たのに日記が取れない — 手掛かり発見の二重経路 (進行フラグを立てない側を通ると詰む)
【実測発見 (2026-07-11, ユーザー報告「日記が写真を見たのに取れない」, friday_lemmon, opus-4-8)】
ユーザー仮説は「日本語照合がおかしい?」だったが**照合は無実** — found_old_photo は ASCII
フラグで Gate::FlagIs は単純な文字列 eq (spine.rs)、日本語 (日記/古い写真) も同一 YAML 内の
同一バイト列で照合される。真因は content の**手掛かり発見の二重経路**: 「古い写真」の発見が
(a) genzo_room の場所アイテム (gate: cafe_key_obtained) と (b) open_desk_drawer challenge
(on_success: found_old_photo) の 2 経路にあり、**進行フラグ found_old_photo を立てるのは
(b) だけ**。プレイヤーが (a) で写真を拾うと「写真を見た」体感なのに found_old_photo が false の
ままで、日記の gate (found_old_photo) が通らない。しかも (a) の写真アイテムは has_item で
どこからも参照されず、フラグも立てない**死んだ重複** (引き出しは鍵で固い設定なのに写真が
引き出し外で拾える矛盾も含む)。#47 と同じ Meta AI 生成 content の罠クラス。
【解】content のみ: genzo_room の items から「古い写真」を削除し、発見を open_desk_drawer
challenge に一本化 (challenge narration「引き出しから古い写真が出てきた」が発見を担い、
found_old_photo フラグが証拠を表す)。使い捨て PoC で Red (古い写真が場所アイテムで存在) →
Green (challenge 経由で found_old_photo → 日記が取れる) を実証、削除。engine 無改修。
【一般化】**下流 gate の前提になる進行フラグは、単一の発見経路で立てる**。同じ手掛かりを
複数経路 (アイテム拾得 vs challenge vs トリガー) で得られるようにすると、フラグを立てない
経路を通ったプレイヤーだけが下流で詰む — バグが「特定の遊び方でだけ」出る発見しにくい形になる。
LLM 生成 content は「同じ物を二箇所に置く」冗長を作りやすい (items と challenge の両方に写真)。
体感報告「取れない」は照合バグより先に**フラグを立てる経路と gate の突き合わせ**を疑う。

## crates/harness (2026-07-11 実プレイ報告 — 移動すると居ないキャラがついてくる)

### 49. 同行の既成事実化 — GM 自身の移動語りが presence を汚染する (#47 の自己汚染版)
【実測発見 (2026-07-11, ユーザー報告, Sonnet 5)】主人公が移動すると、移動先の present に居ない
NPC が居ることになって語られ続ける。真因の連鎖: 移動ターンの語りに GM が「一緒に歩き出す」等の
**同行の素振り** (非検証 narration、冗長なモデルほど書きがち) を含める → それが recent_narration +
chronicle に確定事実として乗る → 次ターンの presence 一覧 (「一覧が唯一の真実」= 一般規律) より
具体的な語りの方が強く、GM は居ないキャラを居るものとして続ける。#47 と同じ「具体 > 抽象」の
ロンダリングだが、汚染源が authored トリガーでなく **GM 自身の語り** — content 修正では防げない。
【解 (二層・prompt 層のみ・engine 不変)】(a) 汚染源の抑制: GM_SYSTEM の presence 規律に
「主人公が移動しても NPC は勝手についてこない — 移動を語るとき同行の素振りを書くな」を追加。
(b) 汚染後の上書き: `prompt::moved_note` — 直前ターンで場所が変わっていたら、置いていかれた
NPC を**固有名で「ついてきていない」**と否定接地する (#37 の接地強度: 一般義務 < 現在形の事実+固有名)。
移動検知は **history 末尾 2 件の location 差** — `TurnLog.location` は適用後の現在地なので、
移動ターン自身のログは既に新しい場所を指し、state と比べても差は出ない (設計の要注意点)。
置き去りの算出は前ターンの `TurnLog.present` (spec 08-B の機械タグ) − 現在の `present_at` =
engine 事実だけで決まり LLM 非関与。旧セーブ (タグ無し) と履歴 1 件以下は黙って沈黙 (誤発火なし)。
【一般化】**非検証チャネルの自己汚染は「書くなという規律」と「書かれた後を事実で上書きする還流」の
二層で塞ぐ**。LLM 自身の過去出力は最も信頼される文脈になるため、状態遷移 (移動・退場・死亡) の
直後 1 ターンは、遷移が「起こさなかったこと」を固有名で明示する否定接地が要る。
PoC: `moved_note_grounds_left_behind_npcs_with_names` (Red→Green)。

## crates/gm_core (2026-07-13 実プレイ報告 — 画面はフラグ true なのに「true が必要」で move 却下)

### 50. 専権フラグの engine バックストップ欠落 — LLM が set_flag false で射影を自壊させる
【実測発見 (2026-07-13, 1ldk, ユーザーのバグ調査プレイ)】オフィスから「家に帰る」の 1 回目が毎回
「必要: 会社で仕事をする=true」で却下されるが、画面のフラグ欄では同フラグはずっと true。
GM 自身も <meta:> で「自分は立てられないはず・二重化?」と迷走した。真因: **authored 専権フラグ
(トリガー/challenge の帰結が書くフラグ) の除外は prompt の語彙提示だけで、engine の却下条件に
入っていなかった**。しかも set_flag の flag_rules gate 検査は value=true 限定なので、
**value=false は allowed_flags にさえあれば素通り受理**。GM が「退勤」の意味論で
[set_flag 会社で仕事をする=false, move apartment] を束ねると、set_flag が逐次射影に乗って
射影内の会社フラグを false に倒し、直後の move gate (会社==true) を**自分で壊す** —
false は却下された試行の射影の中にだけ存在するので、画面 (実 state) は true のまま。
却下理由には move の分しか載らない (set_flag は「合法」だった) ため診断が迷路化した。
単独提案 [set_flag 専権フラグ=false] なら**受理されて実 state を汚せた** (authored 機構の静かな妨害)。
【解】adjudicate の SetFlag 検証に authored_only_flags 検査を追加 — 専権フラグへの LLM set_flag は
**true にも false にも**倒せない (FlagNotAllowed で却下・usable 語彙を還流)。トリガー効果は
apply_ops 直行で従来どおり書ける (grant_skill/set_attribute の op 専権と同じ二層になった)。
却下 op は射影に乗らないので move は無傷で評価され、却下理由が真因を名指しする。
【一般化】**閉世界の防衛線は「見せない (prompt)」と「通さない (engine)」の二層で初めて閉じる** —
語彙から隠しても LLM は自然な意味論 (退勤=フラグ解除) から専権領域に踏み込む。また
**gate 検査を value=true に限定すると、false 方向が認可の死角になる** (真化だけ守っても
偽化で壊せる)。PoC: llm_cannot_set_authored_only_flags_either_direction (Red→Green、
self-sabotage の再現 = 却下理由から MoveGateUnmet が消え FlagNotAllowed が名指しされる)。

## crates/gm_core (2026-07-14 ユーザー報告 — 「tier に入っているフラグは専権にならない気がする」)

### 51. challenge の effects 内 set_flag が専権走査から漏れる — 新経路が古い監査に映らない
【ユーザー報告 (2026-07-14)】「tier に入っているフラグが専権フラグにならない気がする」。
コード確認で確定: `authored_only_flags()` は trigger の effects と challenge 帰結の **`.flag` 欄**
しか走査しておらず、**`on_success`/`on_failure`/`tiers` の `effects` に書いた `set_flag` の
書き先が漏れていた**。effects は 2026-07-03 に足した「フラグ+トリガーの 2 点セット無しで
直接動かす」経路 — つまり `flag:` 欄で書く旧流儀の作者は守られ、推奨の新流儀 (effects) で
書いた作者だけが穴に落ちる非対称。帰結は二層とも開く: ①そのフラグが GM の usable 語彙に
出る (prompt が先取りを誘う) ②#50 の engine バックストップが素通り (LLM の set_flag が
true/false とも受理され、authored 機構を静かに妨害できる)。
【解】`authored_only_flags` の走査を「書くフラグの全経路」に拡張 — challenge 帰結の
`.flag` 欄に加えて `outcome.effects` / `tier.effects` 内の `SetFlag` op も拾う
(trigger effects と同じ collect)。usable 語彙・FlagNotAllowed の却下・FlagHintOnAuthoredOnly
lint が全て自動で追従する (単一の走査関数に集約されていたのが幸い)。
【一般化】**「X を書く全経路」を列挙する監査関数は、新しい書き込み経路を足した時に必ず
再訪する** — 経路の追加 (challenge effects) と監査の追加 (authored_only_flags は同日 2026-07-03
に別 spec で入った) が別作業だと、監査は「当時あった経路」しか知らない。書き込み経路を
増やす変更のチェックリストに「専権走査・validate・lint は新経路を舐めるか」を含める。
体感報告 (「気がする」) が今回も実在した — n をまた 1 つ積んだ。
PoC: challenge_effects_setflags_are_authored_only (Red→Green、usable 除外 + #50 却下の二層を固定)。

## crates/llm_client (2026-07-15 Gemini ネイティブ live 検証 — spec 12 Phase E)

### 52. Gemini functionDeclarations は oneOf を黙って落とす — 制約が消えて ops:[1,2,3] を捏造
【実測 (2026-07-15, gemini ネイティブ経路の初回通しプレイ)】GM 応答の narration/summary は
正常なのに `"ops": [1, 2, 3]` (整数列!) が返り、StateOp のパース失敗で提案者エラー。
raw 保持 (#34) が真因を即座に見せた — schema の `ops.items.oneOf` が**効いていない**。
【真因】Gemini の functionDeclarations `parameters` は OpenAPI 3.0 系の Schema サブセットで、
`oneOf` を**400 にせず黙って無視する**。schemars が StateOp (内部タグ enum) に出す oneOf が
落ち、ops は「無制約の配列」として grammar コンパイルされた → モデルが整数列を捏造。
Grok の $ref 非解決 (#31 期の Grok 対応①) と同族の「grammar コンパイラが schema を部分適用
する」系だが、**エラーすら出ない分こちらが静かに悪い** (Anthropic は全部解決 / Grok は $ref
だけ非対応 / Gemini は oneOf も非対応、と対応表が三者三様 = 互換の交差集合は想像より狭い)。
【解 (Phase C.5a)】`gemini::adapt_schema` — oneOf を `anyOf` へ付け替える (Gemini の Schema は
anyOf を対応する)。バリアント毎の required/properties 制約を保ったまま Gemini の grammar に
乗る。inline (自己完結化) は共通処理で済んでいたので付け替えだけで自己完結が保たれる。
効かなければ次段 C.5b = 全バリアント統合の単一 object 化 (op を enum で縛り、全フィールドを
optional に畳む — engine の adjudicate が意味論を守るので schema は「形」だけで足りる)。
【一般化】**「schema を受理した」は「schema を強制する」を意味しない** — 拒否 (400) は
まだ親切で、静かな部分適用が最悪。プロバイダ毎に「どの JSON Schema キーが grammar に
乗るか」の対応表を検証項目にせよ (受理テストでなく**出力形のテスト**でしか検出できない)。
PoC: gemini_encode_maps_system_tools_and_roles に oneOf 不在 + anyOf 存在 + バリアント実体
保持の assert を追加。
【live 検証 Green (2026-07-15 再測, `gemini-flash-latest`=実体 gemini-3.5-flash)】friday_lemmon
5 ターン通しで**整数列 ops ゼロ / 全 op が正しい StateOp オブジェクト (move・add_item・
set_flag・attempt_challenge の 4 バリアントで op 判別子+必須フィールドを構築) / attempt_challenge
のダイス経路も端から端まで**。C.5a で確定、C.5b (全バリアント統合) は不要。留保: n=1 モデルの
一発通し (passthrough に戻す gold-standard A/B は未実施だが oneOf→anyOf のピンポイント差分ゆえ
確度高)。副次: 「latest」エイリアスが 3.5-flash に進んだ (docs は 2.5 前提・エイリアス依存に注意)。

## 方法論 (2026-07-15 spec 12 Phase E — Grok GM 挙動の観察)

### 53. n=1 の劇的な LLM 失敗を systematic と誤認する — Grok の「拒否癖」も「cast_vote latch」も溶けた
【観察 (2026-07-15, grok-4.3 tool-use, friday_lemmon)】1 回の通しプレイで grok-4.3 が
(a) 移動要求「厨房へ入る」に源蔵の拒否を narrate し move op を出さない (b) 非投票シナリオに
`cast_vote` を ×5 乱発 (GM_SYSTEM の明示禁止「投票の節が無ければ cast_vote を提案するな」を
無視)。ここから 2 つの仮説 — **①grok は simulationist で「書かれた世界」を守りすぎる**
(ユーザー観察) / **②巨大 GM_SYSTEM の投票ブロックに latch する** (私の観察) — を立てた。
【棄却】failures に書く前に n を増やす (ユーザー判断「正解はまだわからない」)。benign 台本
再実行 + 純移動 (move-only) 台本 + Gemini 対照で **n=4**: ①も②も**再現せず溶けた** —
move-only で **5/5 移動 honor・却下ゼロ**、benign 再実行で café 進入も成功、cast_vote は
4 run 中 **1 run のみ** (確率的一発)。両「劇的失敗」は systematic な癖でなく run-to-run 分散。
【再現したもの】唯一 2/2 で再現したのは「その場に居る人物に話しかける」で**冗長な自 location
への move** を出す小さな quirk (self-repair で回復・無害)。
【真因 (モデル特性、欠陥ではない)】grok-4.3 は Gemini より **op 提案が noisy** — spurious op
(冗長 move / まれに cast_vote / authored set_flag) を出す確率が高く self-repair 往復が増える。
Gemini は同台本で却下ゼロ。だが **engine が全 spurious op を backstop し state 汚染ゼロ・
outcome 到達** = 「正本 > 文章力」は騒がしい提案者の下でも保たれる (#50 の authored-flag
backstop・cast_vote guard・self-exit 拒否が全部効いた = アーキテクチャの positive 検証)。
壊れているのは提案の質であって正本ではない。コストは self-repair の往復増 (レイテンシ/トークン)。
【一般化】**LLM-GM 挙動を failures/spec に「systematic」と書く前に n≥3 で観察する** — LLM は
run-to-run 分散が大きく、n=1 の劇的失敗は systematic な欠陥と誤認しやすい (この session で
ユーザーと私が別々に踏んだ)。同型先例 = キャッシュ warmup を cap と誤認した 2 ターン計測 (#45 の
再測で判明)。**モデル選択の但し書き**: レイテンシ/トークン重視の配布なら Gemini/Claude が
提案クリーン、grok-4.3 は noisy だが outcome は到達 (engine が守る)。PoC 無し (コード修正でなく
観察方法の罠)。

## crates/llm_client (2026-07-15 Gemini 暗黙キャッシュ調査 — 大パッケージ sun_girl_ntr で cache 不発)

### 54. Gemini 3.5-flash の暗黙キャッシュは総プロンプト ~8000 トークンで崖 — 大シナリオ/長セッションで不発
【観察 (2026-07-15, ユーザー報告「Gemini だとキャッシュの効かないパッケージがある」)】
sun_girl_ntr (scenario 637行/27KB) を gemini-flash-latest で回すと turn1=cached 4073 →
**turn2 以降 cached=0**。friday_lemmon は cached 4071 で安定するのに逆挙動。
【診断 (制御実験で因果を単離)】まず systemInstruction 長をターン別計測 → **毎ターン完全に
同一 (sun_girl 9855文字 / friday 7876文字、ターン間で不変)** = Kataribe の可変値混入は棄却
(#44 の「可変値は user 側」は Gemini でも保たれている)。次に friday の `world` を段階
パディングして **systemInstruction サイズだけ**を変える sweep: 7876/9332 は cached ~4074 で効き、
**10340 で cached=0 に落ちる崖**。さらに sysInstr を 7876 に固定して **user メッセージだけ**を
肥大化 → total prompt が ~8700 で **cached=0** (sysInstr は効くサイズのまま)。両実験が
**同じ total-prompt 閾値 (~8000-8400 tokens) で崩れる** = 因果変数は systemInstruction でも
package 内容でもなく **総プロンプトサイズ**。
【真因】gemini-flash-latest (=実体 gemini-3.5-flash) の**暗黙キャッシュは総プロンプト ~8000
トークンを超えると停止する** (以下なら ~4074=GM_SYSTEM prefix のみ cache、超えると 0)。
best-effort ゆえ未文書。gemini-2.5-flash での対照は **404「新規ユーザー提供終了」で不能** =
2.5 に戻る逃げ道なし、崖は現行 flash の性質。棄却: Kataribe バグ / sun_girl 固有内容
(同サイズ friday が同一に崩れる) / TTL・タイミング (同一 package) / sysInstr サイズ説 (user 側でも崖)。
【波及の再評価】崖が total-prompt ~8000 なら **1パッケージの問題ではない** — どの package でも
長セッションで chronicle/あらすじ/memoria が積もれば ~8000 を超え cache が切れる。sun_girl は
brief が大きく turn1 から超えるだけで、friday も 30 ターン回せば同じ崖。さらに効いても ~4074
(GM_SYSTEM のみ) で scenario_brief は元から未 cache。**Gemini 暗黙キャッシュは大シナリオ/
長セッション全般で不発**。
【解の方向】total-prompt サイズが原因ゆえ brief を user 側へ移す小細工は効かない (total 不変)。
**Gemini 明示キャッシュ (`cachedContent`) が唯一の robust な解** — 静的プレフィックスを明示 pin
すれば暗黙の ~8000 崖に無関係にヒットする。**spec 12 の「2.5 系は暗黙自動ゆえ明示 cached_content
不要」は 3.5-flash で falsify された**。→ **spec 13 で起票・Phase A+B 実装済** (encode 分割 +
fingerprint + cachedContents create/参照/lifecycle、client 内に閉じ fallback 徹底)、Phase D の
実キー live 検証 (>8000 でヒット・alias 対応・最小トークン) が残。
【一般化】**「schema を受理した」同様「暗黙キャッシュが効く」もサイズ次第で静かに破れる** —
best-effort 機構は閾値を跨ぐと無言で 0 になる。usage を一次ソースに実測せよ (#44/#45 の系)。
留保: 閾値 ~8000 は近似 (prompt 7937 効き→8420 不発で挟んだ)、n=1 モデル・n=1 アカウント
(best-effort ゆえ region/account 差の可能性は残る)。PoC 無し (Gemini 側の性質の観測)。

### 55. Gemini 明示キャッシュ参照時は system_instruction/tools/tool_config を request に載せると 400
【観察 (2026-07-15, spec 13 Phase D の初回 live)】cachedContent を参照する generateContent が
`400 INVALID_ARGUMENT: "CachedContent can not be used with GenerateContent request setting
system_instruction, tools or tool_config. Proposed fix: move those values to CachedContent"`。
【真因】明示キャッシュ実装で systemInstruction と tools は request から省いたが、**tool_config
(functionCallingConfig mode:ANY) を request 側に残した** — spec 13 D1 の設計判断「強制指定は
per-request ゆえ残す」が誤り。Gemini は cachedContent 参照時に**これら 3 つのいずれか**が request に
あると 400 にする (cache と request で二重定義になるため)。ツール宣言と強制指定を分離できると
思い込んだのが罠 (OpenAI 互換の直観を Gemini に持ち込んだ)。
【解】tool_config も cache 側 (CreateCacheRequest) へ移し、cache 参照時の generateContent からは
systemInstruction/tools/tool_config を**すべて省く** (`encode_with_cache(Some)` で 3 つとも None)。
Kataribe は常に emit_delta を強制するので mode ANY は cache 単位で一定 = cache に載せて問題なし。
【一般化】**明示キャッシュは「静的なもの全部」を cache に入れ、参照側 request には可変分だけ
残す — 部分的に残すと 400**。プロバイダの直観 (OpenAI では tool_choice は per-request) を別
プロバイダに転用しない。**この罠は unit test では出ず live でのみ露見** — Phase D (実キー) を
分けておいた設計が効いた (最初の 1 実行で捕捉→修正)。PoC: `gemini_encode_with_cache_omits_prefix_
and_references_cache` (cache 参照時 toolConfig も None) / `gemini_build_create_request_extracts_
static_prefix` (toolConfig は cache 側) を修正後の分割に更新。修正後 live で 8000 超の全ターン
cachedContentTokenCount=7173 を確認 (崖を迂回、spec 13 目標達成)。

### 56. WebView2 の window.confirm/alert は本文に tauri://localhost を混ぜて表示する (app)
【観察 (2026-07-16, spec 07 Phase D セーブスロットの上書き確認で発覚)】Tauri2 (Windows=WebView2) で
`window.confirm("スロット1を上書きしますか？")` を出すと、ダイアログ本文の先頭に `tauri://localhost`
などのオリジン文字列が勝手に前置され、素人臭く・不審に見える。開発者が仕込んだ文字列ではない。
【真因】WebView2 (Edge/Chromium) は `window.confirm/alert/prompt` を「このサイトからのメッセージ」
として扱い、**呼び出し元オリジンをブラウザが自動で本文に付与する** (フィッシング対策の標準挙動)。
Tauri の内部オリジンが `tauri://localhost` なのでそれが露出する。JS 側からは抑制できない
(ブラウザネイティブ UI ゆえ CSS/文言の制御外)。
【解】`window.confirm/alert/prompt` を app 内で全廃し、**Promise ベースの自前モーダル (ConfirmDialog)**
に置換。store が `askConfirm(message, okLabel?) -> Promise<boolean>` を持ち (resolver はモジュール
ローカルで保持、Pinia state に関数を入れない)、ダイアログの OK/キャンセルで解決する。テーマにも
揃い、Enter=決定 / Esc・幕クリック=取消 まで作り込める。grep で `window.(confirm|alert|prompt)` の
ゼロを担保 (回帰の砦)。
【一般化】**ネイティブブラウザ UI (confirm/alert/prompt/beforeunload の離脱確認等) は WebView 埋め込み
アプリでは「オリジン露出・文言非制御・テーマ不一致」を必ず伴う — デスクトップ殻では最初から自前
モーダルにする**。「標準 API で十分」は Web の直観で、埋め込みアプリには持ち込まない (#55 の
「プロバイダの直観を転用しない」の UI 版)。

### 57. xAI 自動キャッシュの miss は sticky ヘッダを送っていても確率的に出る (間隔非依存の分散/eviction) — cached=128 は「miss のフロア表示」 (llm_client)
【観察 (2026-07-16, Grok GUI 人間ペース実プレイ 2 回 + `[LLM_CACHE_STAT] t=` の間隔計測 40 リクエスト)】
`x-grok-conv-id` (#45) を全リクエストに送っていても、`cached` が「静的プレフィックス全量」(6144〜6656)
と「128」の二値で交替した。128 は上限でなく **miss の最小ブロック表示** (xAI は 128 トークンブロック
粒度、部分ヒット 4096 も観測)。spec 12 Phase E の「turn3 から ~88% 安定」は台本駆動の高速ループ
(間隔=秒) 限定の観測だった。
【仮説の弁別 (t= 付き第二測定)】miss の直前間隔 = 29〜68 秒 / hit の直前間隔 = 25〜118 秒 (平均 59 秒)
— **miss は間隔と無相関 → TTL/eviction (時間切れ) 説は棄却**。残る説明は LB の best-effort 分散
(sticky ヘッダでも時々コールドな個体に当たる) ないし負荷による確率的 eviction。定常 miss 率 ~11%
(4/35)、warm-up は 3 リクエスト+部分ヒット 1 (2 ターンではない)。セッション累積 hit rate 60.6%。
【真因】サーバ側の挙動でこちらのレバーではない。sticky routing (#45) は「実質無効 → 概ね効く」に
上げる装置であって保証ではない。
【解 (対処でなく理解)】(a) Grok の実効 hit rate は人間ペースで ~60% を上限見積もりとする (台本の
88-89% を配布時の期待値にしない)。(b) 「キャッシュが壊れた?」報告を受けたら、まず miss が間隔・
warm-up・確率分散のどれかを `[LLM_CACHE_STAT] t=` の系列で見る (単発 miss は正常)。(c) 対照的に
Anthropic cache_control は TTL 5 分が読取で更新される決定論的挙動 — プロバイダ比較の基準側に使う。
【一般化】**自動 (implicit) キャッシュは「効く/効かない」の二値でなく確率分布 — 単発の miss を故障と
誤診しない。診断はタイムスタンプ付き系列で「間隔相関の有無」を先に見る** (時間依存なら TTL、
非依存なら分散)。#53 (n≥3 で観察) の計測版: 1 リクエストの usage は挙動の証言にならない。
【副産物 (spec 14 の live Green)】同測定で synopsis 二段キャッシュの狙いが Grok で実証: 章圧縮の
たびに `cached` が 6144→6400→6656 と +256/章 の階段で成長 (synopsis が自動プレフィックスキャッシュ
に乗った)、章追加直後は旧プレフィックス分だけヒット→1〜2 リクエストで新全量に回復 (D3 の予測どおりの
dip 形状)。圧縮後は prompt 自体も 9024→8436 に縮む (spec 10 の注入経済)。

### 58. usage の「input」はプロバイダで意味が違う — Anthropic native の input_tokens は非キャッシュ分のみ (llm_client)
【観察 (2026-07-16, spec 14 Phase D の Anthropic 対照実測 53 リクエスト)】`[LLM_CACHE_STAT]` の
ratio (cached/prompt) が **6.88** など 1 を大きく超えた。cache_read=8978 に対し input=1305 —
分母が分子より小さい。
【真因】usage の「入力トークン」フィールドの意味論がプロバイダで違う: **Anthropic native の
`input_tokens` は非キャッシュ分のみ** (総入力 = input_tokens + cache_read_input_tokens +
cache_creation_input_tokens)。OpenAI 互換の `prompt_tokens` / Gemini の `promptTokenCount` は
**総入力** (cached はその部分集合)。canonical `Usage.prompt` へ素通しで写すと、Anthropic だけ
分母が欠けて hit rate が壊れる。
【解】anthropic::decode で `prompt = input + cache_read + cache_creation` に**正規化**
(正規化はプロバイダ差を知る adapter の責務 — 観測層 CacheStat は canonical しか見ない)。
PoC: `anthropic_response_resolves_tool_use_and_usage` に prompt=総入力 の assert (Red→Green)。
【一般化】**同名/同格のメトリクスでもプロバイダ間で包含関係が違う — 正規化してから比較する。
「率が 1 を超える」のような不変条件違反は定義バグの一次シグナル** (#44 の「usage が一次ソース」の
系: 一次ソース自体の意味論も検証対象)。#52 (schema 受理≠強制)・#55 (プロバイダの直観を転用しない)
と同族の「プロバイダ方言」罠の usage 版。
【副産物 (spec 14 の Anthropic live Green)】同測定で多段 breakpoint を実証: 52 通常ターンで
**miss ゼロ** (Grok の確率的 ~11% と対照的な決定論挙動、260 秒間隔でもヒット=TTL 5 分読取更新)、
章圧縮のたび cache_read が 8978→9359→9650→9978 の階段 (synopsis 第二段が読まれた)。章追加ターンは
静的分 8978 だけ読み + **synopsis ブロック全体を書き直し** (write=381/672/1000 — breakpoint 単位の
exact 一致ゆえ Grok のブロック粒度と違い延伸差分でなく全体再書込。予算 2000 字で有界=無視できる)。
正規化後の累積 hit rate **71.0%**。

### 59. Gemini cachedContent の TTL は読取で更新されない (作成時刻から固定) — Anthropic と真逆 (llm_client)
【観察 (2026-07-16〜17, spec 14 Phase D の Gemini 対照実測 25 リクエスト)】アクティブにプレイ中
(直前リクエストから 56 秒) なのに cachedContent 参照が失効 (403/404) した。検算: cache 作成から
req18 (age ~900s) はヒット、req19 (age ~953-1009s) で失効 — **TTL 900s ちょうどの境界**。もう 1 件の
失効は 73 分の中断後 (これは自明)。
【真因】**Gemini cachedContent の TTL は作成時刻から固定で、読取アクセスでは更新されない**。
Anthropic cache_control (TTL 5 分・読取で更新 = 使い続ける限り生きる) と真逆の方言。つまり連続
プレイでも **~15 分毎に必ず 1 回、失効→フォールバック→再 pin のサイクル**が入る (故障ではなく周期)。
【解 (現状で正しく動く)】spec 13 の fallback 徹底が設計どおり吸収: 失効ターンは handle クリア +
full request 再試行で**ターンは落ちず**、暗黙キャッシュが静的分の ~72% (4074/5630) を拾い、直後に
再 pin して次ターンから explicit 復帰。累積 hit rate 72.6% (失効 2 回込み)。
【改善候補 (未実施)】`CacheHandle.created_at` を持ち `decide_cache_action` が age >= ttl−margin で
**先回り Create** (失効 403 のラウンドトリップ 1 回を節約)。または cachedContents の PATCH で ttl
延長。周期コストは小さいので優先度低。
【一般化】**「キャッシュの寿命」もプロバイダ方言 — 固定 TTL か読取更新かを対で確認する** (#55/#58
と同族)。診断上は「~15 分周期の単発 miss + 直後の再作成ログ」= Gemini の正常な鼓動であり故障と
誤診しない。

### 60. synopsis の system role 昇格が Grok に過強調を起こす — 権威を上げる変更は salience の副作用を持つ (harness)
【観察 (2026-07-18, spec 14 未決2 の behavior 明示検証・ユーザー実プレイ)】20T 超の章圧縮後、
あらすじにしか残っていない章の出来事をプローブ: **Anthropic = 整合+良好な想起 (role 化の真の陽性)** /
**Gemini = 良好 (ただし D4 で user 降格ゆえ role 化の証拠ではなく spec 10 機構自体の検証)** /
**Grok = 想起は整合するが、求められていないターンでも過去章を語りに織り込みすぎる過強調**。
spec 10 Phase E と spec 14 未決2 はこれで閉じた (退路 D2 拡張は不要)。
【真因 (仮説)】synopsis を独立 leading system へ昇格 (spec 14 Phase B) したことで権威が上がり、
Grok は system の内容を「毎ターン能動的に使うべき指示」として扱う。従来の規律は「矛盾するな」
「再演するな」の 2 つだけで、**自発的な過剰言及**という第三のチャネルを縛っていない — 禁じられて
いない方から同じ素材が流れ出る (#33「言及の禁止は描写を縛らない」と同型の非対称)。
【解 (prompt 層のみ・engine 不変)】`synopsis_note` ヘッダに salience 規律を**対で**追加:
抑止「あらすじは背景であって主題ではない — 求められない限り過去の章を自発的に回想・引用しない」+
保護「プレイヤーが過去を尋ねたときは、あらすじを正確に参照して答える」。抑止だけ書くと検証した
ばかりの想起 (プローブ応答) を殺すため、対が必須 (#41「抑止したいのは再生成か認知かを区別する」の適用)。
PoC: `synopsis_note_suppresses_spontaneous_reminiscence_but_protects_recall` (Red→Green)。
【一般化】**注入テキストの role/位置を昇格させる最適化は、内容の salience を静かに変える —
キャッシュ最適化の behavior 検証は「読めているか」だけでなく「読みすぎていないか」も対で見る**。
禁止規律は列挙した違反しか縛らない: 矛盾・再演・過剰言及は別チャネル。

### 61. Gemini のブロックは「200 + 空応答」— decode が理由を捨てると恒久失敗が診断不能になる (llm_client)
【観察 (2026-07-18, ユーザー実プレイ)】あらすじ要約 (summarizer=Gemini) が「LLM が空の応答を
返した」で失敗し続け、あらすじが作られないまま。コンソールの警告だけでは何が悪いのか分からない。
【真因 (構造)】Gemini は安全フィルタ/規約で弾いた場合も **HTTP 200 + 空応答**で返す。ブロックの
理由は二段にある — ①プロンプト段 `promptFeedback.blockReason` (candidates 自体が無い) /
②候補段 `finishReason` (SAFETY/RECITATION/PROHIBITED_CONTENT 等、本文ゼロ)。従来 decode は
①を **deserialize すらせず**、②を Other に潰していたため、全ブロックが一律 EmptyResponse に
縮退していた。しかも EmptyResponse は一過性 (再抽選対象) 扱い — ブロックは内容起因で決定論なので
リトライは無駄撃ち、遷移契機の凍結リトライ (同一範囲・拡張禁止) と組むと**恒久失敗ループ**になる。
【解】`gemini::block_reason` (純関数・二段判定、本文/functionCall が在る応答と STOP/MAX_TOKENS は
対象外=Phase D 再抽選の管轄と混ぜない) + `LlmError::Blocked{reason}` (**非一過性**) を新設、
`gemini_complete` が decode 前に弾く。synopsis-failed トースト (2026-07-18 同日実装) に理由が
そのまま載る = リリースビルドでも「SAFETY で弾かれている」まで見える。PoC:
`gemini_block_reason_surfaces_safety_and_prompt_feedback` (Red→Green)。
【一般化】**「エラーは status code で来る」という直観はプロバイダ方言 — ブロックを 200 で返す
プロバイダでは、空応答の内訳 (素の空 / 思考使い切り / ブロック) を分類してからエラー型に落とす。
分類を潰すと「回復しうる失敗 (再抽選)」と「回復しない失敗 (内容起因)」の区別が消え、リトライ設計が
壊れる** (#52/#55/#58/#59 と同族のプロバイダ方言 + #58 の「一次ソースの意味論も検証対象」の応答版)。
【残課題】ブロックが恒久なら同一範囲の凍結リトライは永遠に失敗する — K 回失敗で mechanical_join
(LLM フリー) へフォールバックし「あらすじが必ず作られる」を構造保証する案は未実装 (起票候補)。

### 62. 即興 check_under の再挑戦スパム — 様式の接地は「振り方」だけでなく「振ってよい頻度」も縛る (harness)
【観察 (2026-07-20, spec 16 実測・湖畔の洋館)】GM が同一対象への目星判定を同一手段のまま
3 連続で受理して振った (80→85→98、全て失敗)。CoC7 RAW では同条件の再ロールは不可で、
再挑戦の正規経路は代償つきプッシュのみ。spec 18-B のプッシュは authored challenge 専用のため、
LLM 即興の check_under には再挑戦を縛る規律がどの層にも存在しなかった。失敗にコストが無いので
プレイヤーは成功まで振り直せてしまう = 判定の意味が消える (様式は守られているのに作法が破れる)。
【真因】「## 判定様式」節は check_under の**読み方** (ロールアンダー・DC 発明禁止) だけを接地し、
**頻度の作法** (いつ振り直してよいか) を接地していなかった。権利の提示は頻度の規律を含意しない
(#32「権利≠義務」の頻度版 — 権利・義務・頻度は独立に接地が要る三軸)。
【解 (prompt 層のみ・engine 不変)】判定様式節に**抑止+保護の対** (#41/#60 の型) で追加:
抑止「失敗した判定を同じ状況・同じやり方のまま振り直させてはならない — 同じ試みの繰り返しには
判定を出さず『結果は変わらない』と語って接地」+ 保護「別の技能・別の手段・状況の変化がある時だけ
再判定」。authored challenge の再挑戦 (SAN 消耗ループ) は SAN 減少 = 目標値変化 = 状況の変化に
該当し、規律と共存する (A 修正のループを殺さない整合を設計時に確認)。PoC:
scenario_brief_grounds_percentile_style に assert 追加 (Red→Green)。**対照検証 (n=1)**:
規律前の周は同一目星 3 連発 / 規律後の周は失敗→「別の切り口を探るか」と振らずに接地→
新手段 (聞き耳) には新規判定 = 狙った挙動差分が正確に出た。
【一般化】**ルールシステムの移植は「判定式」の移植だけでは完了しない — 原典が別機構 (プッシュ等)
で守っている作法は、その機構を持たない層では明示の規律として補填する**。engine 側の本丸
(check_under へのプッシュ拡張) は CoC7 v2 で検討。

### 63. 再試行の原因は二種あるのに、片方 (パース失敗) の理由を捨てていた (harness/app)
【観察 (2026-07-21, ユーザー実プレイ)】GUI に「GM は 2 回目の提案で筋を通した。却下された試行:」
と出るのに、**理由が空欄**。何が起きたのか author に分からない。
【真因 (構造)】受理までのやり直しには**二種**ある: ①裁定で却下 (`Verdict::Reject`) ②**構造化出力が
壊れて読めなかった** (`LlmError::Parse` — 裁定に到達していない)。run_turn は ①だけを
`rejected` に積み、②は `continue` するだけで理由を捨てていた (raw は self-repair の messages へ
積むが提示層へは出ない)。一方 frontend は `attempts > 1` で無条件にブロックを出すので、
②のときは**見出しだけ出て中身が空**になる。しかも見出しの語 (「却下された試行」) が誤り —
却下されていない。②の典型は **tool-use 引数の型崩れ** (#64。実測は Claude ネイティブ経路 = 常に tool-use 強制なので
「散文で断った」ではなく構造化出力そのものの形の揺れ) / CoT 混入 (#30) / max_tokens 切断 /
ops の型崩れ (#52) / no-tools 経路なら散文の混入。なお `PROHIBITED_CONTENT` 等の**ブロックは別物**
(`LlmError::Blocked` = 非一過性でターンごと失敗・#61)、2 回目で成功するケースはこれではない。
【解】`RetryCause` enum (`Rejected(Vec<RejectReason>)` / `Malformed { detail }`) を新設し、
`TurnOutcome::Accepted.rejected` → `retries: Vec<RetryCause>` へ。パース失敗も原因として運び、
app が localize (「出力が壊れて読めなかった (再提出させた): …」)、CLI も分けて print。
見出しは「却下された試行」→「やり直した理由」(中立語) へ。PoC:
`malformed_output_is_carried_as_a_retry_cause_not_dropped` (Red→Green)。
【一般化】**カウンタと理由リストは同じ出来事を数えているか確認する** — `attempts` は全経路で
増えるのに理由は一経路でしか積まれていなかった。**片方だけ増える計数は UI で必ず空欄として露出する**。
加えて **UI ラベルは最も狭い原因を名乗ってはいけない** (「却下」は二種のうち一種にすぎない)。

### 64. LLM は単要素配列をスカラーで書く — delta 全体が失われ「GM が書かない」に見えた (gm_core)
【観察 (2026-07-21, ユーザー実プレイ = **Claude / Anthropic ネイティブ経路**。#63 の診断装置が即座に効いた)】やり直し理由に
`invalid type: string "蓮は結果がどうあれ莉亜をひとりにしない覚悟を決めた", expected a sequence`。
GM は `"facts": ["…"]` でなく **`"facts": "…"` と単一文字列で書いていた**。
【真因 (構造)】serde は型不一致で**デルタ全体**を落とす → run_turn がパース失敗として再送 →
2 回目は当該フィールドごと落として提出するので、**書かれた内容は永久に失われる**。
外から見ると「GM が既成事実を書かない」に見える (#63 以前はエラーが空欄で判別不能だった)。
**部分的失敗が全体的失敗に昇格する**のが本質: 1 フィールドの形の揺れが、正しく書けている
narration/ops もろとも捨てさせる。
【解】`one_or_many` deserializer で `ops`/`facts` を**単要素スカラーでも受ける**
(配列はそのまま・スカラーは 1 要素配列へ正規化)。**schema は配列のまま**にする —
指示は正しく出し、受け側だけ寛容にする (Postel の法則。#40「パース失敗は raw を保持して
再生成の燃料に」の一歩手前で救う / #52 Gemini の型崩れと同族)。再送メッセージにも
「ops と facts は要素が 1 つでも必ず配列」を明記。PoC:
`scalar_written_where_an_array_was_expected_is_rescued`。Red は実測エラーそのもの。
【一般化】**LLM 向け構造化出力では、配列フィールドは単要素スカラーを受けられるようにしておく**
(schema で配列と書いても実際には省かれる)。**発生源は tool-use 引数そのもの** — 実測は Anthropic
ネイティブ経路 (常に tool-use 強制) で起きており、「弱いモデルの JSON フォールバックだけの問題」ではない。
schema 追従の良いモデルでも単要素は潰れるので、救済は全プロバイダで要る。加えて **「LLM が X をしない」という観察は、
「X を試みたが受け取り側で落としている」を必ず先に疑う** — 提案が届く前に消えていれば、
プロンプトをいくら直しても改善しない (今回は先にプロンプトを直したが、真因はこちらだった
可能性がある)。

### 65. GM は自分の即興を「設定」と認識しない — 既成事実 0/45・0/20 の絶対ゼロ (harness)
【観察 (2026-07-21, Claude Opus・girl_next_to_me 45T と lakeside_manor 20T の両方でゼロ)】
prompt を直し (#63/#64 も潰し) てもなお **1 件も書かれない**。弱い指示なら低頻度で出るので、
**絶対ゼロは体系的な判断規則の存在**を示す。開発者モード (`<meta:>`) で GM に直接尋ねた結果:
①**チャネルは見えている** (コールドスタート文を逐語で引用) ②**用途も正確に理解している**
③にもかかわらず「シナリオ側が与えた前提は資料であって『新しく判明した設定』ではない」
「判明する情報は flag/item として state に載る設計だから書く対象がない」と判断していた。
【真因 (閾値の較正ミス)】旧文「**新しく判明・確定した設定**」を GM は「**シナリオ側が明かした
情報**」と読む。そして推理盤面ではその情報は全部 flag/item に吸収されるので、該当ゼロと結論する
— 読み方として筋が通っている。**見落とされるのは GM 自身が即興で足した細部** (「湖山と調査員は
学生時代の友人」等。盤面データのどこにも無い)。ところが**書いている当人にとって自分の即興は
「判明」ではなく単なる「描写」**なので、契機として発火しない。加えて空節の文言「まだ何もない」を
**状態報告**として書いていたため、GM は毎ターン「該当がまだ無い」証拠と読み、同じ判断を繰り返す
自己強化ループに入っていた (GM 自身がメタ回答でこのループを申告)。
【解 (prompt 層のみ・in-turn 方式としては最後の反復)】契機を「新しく判明・確定した設定」→
**「あなたが語りの中で新しく決めた/即興で足した事柄」**へ (自分が足したかは判定できる)。
帰結も具体化: 「**あなたの語りの細部は次のターンには残らない** (引き継がれるのは state と経緯 1 行と
既成事実だけ) → 書き留めなければその設定は**存在しなかったことになる**」。空節は状態報告から
**指示**へ (「ここまでの語りであなたが決めた設定を思い返し、拾って書くこと」)。
【一般化】**LLM に「自分の出力の性質」を判定させる指示は、その性質が本人から見て何に見えるかで
決まる** — 外から見て「新しい設定の確定」でも、書いている当人には「ただの描写」でしかない。
契機は**行為の主体が自分だと分かる形** (「あなたが決めた」) で書く。#32「権利≠義務」・
「忘れそうなら＝自己予測は不能」に続く**契機設計の失敗クラス三例目**。
【残】これで書かなければ、in-turn 収集は諦めて **あらすじ圧縮時の抽出** (spec 22 案) へ移す —
GM はターン中は語り手であって記録係ではない。圧縮時なら「この章で確定した設定は何か」という
**記録係の問いを記録係の瞬間に**投げられる (失敗は spec 22 の設計を支持する証拠になる)。

### 66. 三度の較正でも 0 — 「語り手に記録係を兼ねさせる」ことの構造的な無理 (spec 20 の収縮)
【観察 (2026-07-21, Claude Opus)】既成事実の記述義務を三度書き直しても **0/45・0/20 の絶対ゼロ**:
①「忘れそうなら」= ステートレスな LLM に忘却の体験は無く判定不能 (#65) ②「新しく判明・確定した
設定」= GM はこれを「シナリオ側が明かした情報」と読み「flag/item で state に載るから対象外」と
**正しく推論して**書かない (#65) ③「あなたが即興で足した事柄」+ **提出直前の Yes/No 手続き** =
認識は完全に届いた (問えば「東大理三」「妹の雫と 3 万円」を自分で列挙し、書くべきだったと認める)
のに、提出前の確認が毎ターン脱落した。
【真因 (役割の衝突)】GM 自身の分析が的確だった — 「**条件付き・自己申告型の作業は、語りの生成に
注意を奪われると最初に脱落する**」。summary が守られるのは**無条件**だから (「毎ターン書け」)。
条件判定を伴う副次作業は、主作業 (語りの生成) と同一の出力の中では勝てない。**語り手に記録係を
兼ねさせるのが構造的に無理**であって、文言の問題ではなかった。
【解 (収縮)】GM の書き込み経路を**一式撤去**した: `StateDelta.facts` / `apply_gm_facts` /
`FactsDigest` / 📝・📝⁺ ログ / `TurnView.new_facts`・`reinforced_facts` / GM_SYSTEM の記述義務と
提出直前チェック / 空節のコールドスタート促し。既成事実は**ユーザーが宣言し GM が守る**欄になり、
注入節の従属規律 (抑止+保護) と policy・UI・セーブは残る。**守れない規律を prompt に積み続けない**
— 積むと他の規律の重みまで下がる。
【一般化】**LLM に副次的な記録作業をさせるなら、主作業と同じ出力に混ぜてはいけない。** 混ぜるなら
無条件 (毎回) にする (summary が実例)。条件付きにしたいなら**別の呼び出し・別の役割**へ出す。
機械的な記憶の蓄積が要るなら、語りと競合しない瞬間 (あらすじ圧縮時) に**記録係の問いを記録係の
瞬間に**投げる — これが spec 22 (意味記憶の抽出) の設計根拠になる。
【副産物】#63 (再試行理由の可視化) と #64 (単要素スカラーの救済) はこの調査の途中で見つかった
別クラスの実バグで、撤去後も有効なまま残る (ops にも同じ罠がある)。

### 67. 台帳ドリフトは撤去でも追加でも起きる — 同日に両方向で 3 件
【観察 (2026-07-22)】朝: spec 20 で撤去した `prune` (enum 値) と GM 書き込み経路の記述が、
`specs/20_shared_facts.md` の前半・`spine.rs` の enum doc・`CLAUDE.md` に残存。**実害は文言でなく
動作**で、spec は `facts_policy: prune` を有効値として提示し続けていたが、実測では
`unknown variant` で **manifest 全体が parse 失敗**する (spec どおり書いた配布物はロードごと落ちる)。
しかも**回収を主題に据えた前日のコミット** (89b9926) ですら 3 箇所を取りこぼしていた。
夕: TTS とシードリセットを実装し `data_contract.yaml` には書いたが、**CLAUDE.md の現状節を
落とした** (2 件)。
【真因 (二つの非対称)】(a) 撤去は既存節の**読み直し**を要求するが、追加は新しい節を書くので
目に入る — この非対称で、同一ファイル内の前半 (撤去前) だけが矛盾したまま残る。(b) ただし
「追加は目に入る」が成り立つのは**その台帳ファイルを編集している時だけ**。実装が台帳に一切
触れない長丁場では、追加でも普通に落ちる。
【反例が処方を決めた】どちらの事故でも `data_contract.yaml` は追従していた。差は注意深さでなく
**作業の種類** — そのファイルだけ別件で全文を読み直す作業 (YAML parse 可能化の修復) が入っていた。
ゆえに処方は「気をつける」でなく**読み直しを人工的に発生させる**こと: (1) 撤去時 = 撤去した
機構名・enum 値名で全台帳を grep (2) 着地時 = `git show --stat` で台帳ファイルの有無を目視。
【機械の網は代替にならない】撤去した enum 値は**未知キー lint の射程外** — キーは既知で**値**が
無効なので、lint 到達前に serde が落ちる。
【一般化】#66 と同型。**条件付き・自己申告型の記録作業は主作業に注意を奪われると脱落する** —
GM に記録係を兼ねさせられなかったのと同じことが、実装者の台帳更新にも起きる。手順を書くだけでは
足りず、**実行の契機が作業の流れの中に無いと守られない**。

### 68. 二重に隠した機能は「壊れている」に見える — TTS が不発と判断された
【観察 (2026-07-22, 実機)】`use_tts: true` を宣言した盤面を開いても読み上げが鳴らず「不発かな」と
判断された。機構は端から端まで正常で、**ユーザーが手で ON にしたら鳴った**。
【真因】読み上げ操作が出るのは作者が `use_tts: true` と宣言した盤面だけなのに、そこで**既定 OFF**
にしていた。操作自体もホバーで隠れる仕様 (常設の邪魔さを避けるため = 意図どおり) なので、
**隠れた操作を自力で見つけて押すまで無音**という二重の隠れ方になり、作者の宣言が何も起こさない
状態だった。さらに「押した後の新しい受理ターン」でしか鳴らないので、押しても即座には確認できない。
【解】未設定を ON として扱う三値へ (未設定=ON / "1"=ON / "0"=OFF)。宣言のない盤面では speak 自体が
呼ばれないので、既定 ON にしても勝手に喋り出す事故は起きない。あわせて設定画面に前提
(「`use_tts: true` の盤面でだけ使える」) と**今のシナリオの対応状況**を出し、切り分けが設定画面で
完結するようにした。
【一般化】**保守的な既定 (opt-in) と、控えめな UI (隠す) を両方適用すると積になる。** どちらも
単独では正しい判断でも、重ねると機能が存在しないのと区別がつかない。作者/上位層が明示的に
「使う」と宣言した対象については、**宣言の下流ではもう隠さない**。
【←2026-08-31 追記】`use_tts` (作者宣言ゲート) 自体を撤去し、読み上げは設定サウンドタブの
チェックボックス一本 (既定 OFF・imageGen.enabled と同型) になった。本エントリの前提
(「宣言された盤面でだけ操作が出る」) は消滅したが、一般化は生きている — 新形では
「設定で有効化」が宣言に当たり、その下流のクイックトグルは既定 ON (二重に隠さない)。

### 69. 静かな欠落 — 「まとめて投入」が下流で並列に解釈され、失敗握り潰しと組んで文が消える
【観察 (2026-07-22, AivisSpeech 実機)】読み上げが途中で切れる。当初はエンジン側の 1 リクエスト
文字数制限を疑ったが、**curl で棄却** — 320 字を 1 リクエストで投げて 4.4MB の WAV が正常に返る。
【真因 (自分が入れた退行)】順序の穴を塞ぐ際に、文ごとの `speakText` を「1 文ずつ await」から
**「全文をまとめてアダプタのキューへ投入」**へ変えた。アダプタの再生は FIFO で直列だが、
**合成 (fetch) は投入時に即開始される** — ネットワーク型エンジンでは全文の合成リクエストが
一斉に並列発射され、ローカル GPU に十数本を同時に投げると後続がライブラリ既定の 30 秒
タイムアウトで reject。こちらは失敗を握り潰す設計 (TTS は装飾であって正本でない) なので、
**その文が黙って飛ぶ**。例外もログも出ず、文だけが消えた。
【なぜ見えなかったか】webSpeech は合成を伴わない (ブラウザが直接喋る) ので露見しない。
**エンジンを替えて初めて出た**。
【解】自前の**直列鎖** (`chain`) に繋ぐ。1 文ずつ await して積む方式に戻すと、その隙間に後発の
`queue: true` (エピローグ) が割り込んで順序が崩れる (塞いだ穴が再発する) ため、鎖にすることで
**直列と順序保存を同時に**満たす。打ち切りは鎖の各リンク内の世代チェックで空回りさせる。
【一般化】**「まとめて投入」は自前が直列のつもりでも、下流が並列に解釈することがある。**
そして**失敗を握り潰す経路と組むと、過負荷が「エラー」でなく「静かな欠落」として現れる。**
握り潰しは正しい判断でも、その先で欠落が観測不能になる組み合わせは警戒する。

### 70. 提示層の小さな罠 3 件 (WebView2 / ネイティブ UI)
【a. ネイティブ `<select>` の高さは CSS で縛れない】話者が増えるとドロップリストが画面外へ
はみ出して下まで届かない。**ポップアップは OS が描く**ので `max-height` も `overflow` も効かない。
→ `size` 属性を付けて**枠内描画のリストボックス**にすれば高さ固定 + スクロールが効く。ただし
`option` へ一律 `bg-ink` を当てている環境では `select[size] option:checked` に色を敷かないと
**選択行が見えなくなる**。`option` は折り返さないので、長い名前は `title` (hover) で補う。
【b. 選択肢を保存しないと「選択が消えた」ように見える】話者 ID は localStorage に保存していたが
**一覧は component ローカル**だったので、設定を開き直すと該当 `<option>` が無く select が空白に
なった。ID は残っているのに選択が消えたように見える。→ 一覧もキャッシュし、鍵は**エンジン +
実効サーバー URL** (どちらか変われば別サーバーの ID なので捨てる)。保存済み ID が一覧に無い時は
**その ID 自体を選択肢に出す**フォールバックで、空白の select を作らない。
【c. Chrome 71 以降 `speechSynthesis.speak()` はユーザー操作を要求する】フレームが一度でも
ユーザー操作を受けていないと `not-allowed` で拒否される。Kataribe は行動入力を押してからターンが
回るので現状は常に満たすが、**「操作なしで自動的に進むターン」を将来作ると無音になり得る**。
しかも握り潰している catch で静かに消える (#69 と同じ形)。
【一般化】提示層の「効かない」は、こちらのロジックでなく**プラットフォームが描画/実行を握って
いる**ことに由来する場合がある。CSS が効かない・API が拒否する、を実装ミスと決めつけない。

### 71. 「2 個振る」には合計と位取りの二種類がある — 3d6 を `sides: 18` で代用すると分布が静かに入れ替わる
ユーザーの問い「3D6 なら最低値 3・最大 18 のはずだが、Kataribe では 1 になってしまわないか」から。
**正本は無実だった**: authored 経路 (challenge / contest / roll_stat) は `count` 個を個別に振って
合計するので 3d6 は 3〜18、tier の `Min` も `roll == 1` ではなく **`roll == count`** (全部 1) で
判定している。

**穴は即興側にあった。** LLM が提案する `check` / `request_roll` op には `count` が無い
(1d{sides} 固定) ので、GM が 3D6 相当を出したくても書ける形が `sides: 18` しかない。そして
**エンジンは書かれたとおりに忠実に振る** — 3d6 の合計は 3〜18 の釣鐘型、1d18 は 1〜18 の一様分布で、
最低値も平均も散らばりも別物になる。**様式は整合性ではないので却下されない** (spec 16 で
`check_style` を入れたときと同じ線引き)。ロード時エラーにもならず、盤面の手触りだけが静かに壊れる。

**d100 はこの罠に見えて罠でない。** CoC7 の卓で 10 面体を 2 個振るのは十の位と一の位の
**位取り**であって合計ではないため、結果は 1〜100 の一様分布 = 1d100 と同値
(「00」と「0」で 100)。つまり `count: 2, sides: 10` (= 2〜20 の合計) と書くのは誤りで、
d100 は `sides: 100` の 1 個が正しい。**同じ「2 個振る」でも合計か位取りかで別の分布になる**。

【解】prompt 層のみ (engine 不変・schema 不変 = キャッシュの安定プレフィックスも動かさない)。
GM_SYSTEM に「即興 check は 1 個のダイスだけ / 合計ダイスが要る判定は attempt_challenge を選べ /
d100 は 1d100 と書く」を接地。`count` の使いどころは**合計の分布そのものを難易度設計に使う系**
(2d6+修正・3d6 ロールアンダー) だけで、d100 は含まない。
PoC: `gm_system_limits_improvised_checks_to_a_single_die` (Red→Green)。

【同時に見つかった台帳ドリフト = #67 の「追加側の穴」の実例】2026-07-20 の複数ダイス追加は
CLAUDE.md の該当節と package_spec は更新したのに、`Natural` / `TierDef` / `ScenarioError` の
doc comment と validate のコメント (`roll == 1`・`1..=sides`)、data_contract の `TierDef.natural`
(そもそも 2026-07-12 の `AtMost`/`AtLeast` 追加すら反映されていなかった)、そして CLAUDE.md の
テスト総数 (統合テスト 2 本のうち 1 本を数え落として 307) を取りこぼしていた。
**実装が台帳に触れない作業では、追加でも普通に落ちる。**

【残す穴 (優先度最低・作者側の作法として明記)】`validate` の threshold 範囲は `1..=count×sides`
だが、合計の**到達可能帯は `count..=count×sides`**。3d6 に `at_most: 2` (永久に不発火) や
`at_least: 3` (常時発火) を書いても load を通る。`count == 1` では両者が一致するので、
これは複数ダイスを使う盤面でだけ現れる。

【一般化】**ダイスの「個数」は表記の問題ではなく分布の問題**で、面数の付け替えでは代替できない。
そして代替が効かないことをエンジンは教えてくれない — 様式の誤りは整合性の破れではないので、
閉世界の検査網には最初からかからない。こういう層は prompt 接地と作者向け仕様書でしか塞げない。

### 72. 中断したら二度と喋らない — 「止める」が下流のキューを閉じたまま残す (TTS)
「AivisSpeech でスキップすると次のターンにはボイスが出ない気がする。スキップは 1 ターン
だけになっている？」というユーザー報告から。**1 ターンではなく、そのセッションでは二度と
鳴らなくなっていた。**

【機序】`@aituber-onair/voice` の `BrowserAudioPlayer.stop()` は `audioElement.pause()` と
`currentTime = 0` をするだけで、`play()` が返した Promise を settle しない —
**pause は `ended` も `error` も発火しない**ので、待っている側は永久に待つ。その結果
`VoiceEngineAdapter.processQueue` が `await playPreparedSpeech` で止まったままになり、
**`isProcessingQueue` が true のまま残る**。以後の `speakText` は
`if (this.isProcessingQueue) return;` で即座に捨てられ、キューに積まれたまま一度も再生されない。
`stop()` 自身は待機中の request を reject するので**呼び出し側には正常な中断に見える** — 壊れた
のはライブラリ内部のループだけで、こちらは失敗を握り潰す設計 (#69) なので症状は例外でなく
**無音**として現れる。

【スキップ限定ではない】`speak()` は新しいターンが来たときにも同じ `stop()` を呼ぶので、
前の語りを喋っている最中に次のターンが確定すれば同じ罠に落ちる。スキップは意図的な中断ゆえ
**再現しやすかっただけ**で、原因は「再生中に止めたか」であってボタンではない。

【webSpeech では出ない】ブラウザ内蔵は self-playing エンジンで、`speechSynthesis.cancel()` が
発話を settle させるためループが正常に巻き戻る。**ネットワーク型 (VOICEVOX / AivisSpeech /
OpenAI 互換) だけが踏む**。実機評価を WebSpeech → AivisSpeech へ切り替えた直後に露見したのは
偶然ではなく、経路が変わったから。

【修正】再生中に止めたときだけアダプタを捨て、次の `speak` で組み直す
(`isPlaying()` を `stop()` を呼ぶ**前**に見る = 畳まれる前の状態で判定)。合成待ちや停止済みなら
ライブラリのキューは正常に巻き戻るので使い回す。あわせて `speak()` の割り込み処理を
`stop()` へ寄せ (アダプタを取る前に呼ぶ — 後だと今から使うアダプタを捨てる)、
日本語音声の選択をキャッシュ (組み直しのたびに `voiceschanged` を最大 1 秒待たない)。
PoC: 実ライブラリを使った使い捨て再現 — 再生を「立ててから永久に pending」に差し替えて
`isProcessingQueue = true` の残留と、作り直せば鳴ることを実測 (Red→Green)。

【一般化】**「止める」API が、呼び出し側から見える約束 (待機中の Promise を reject する) と、
内部の後始末 (再生ループを巻き戻す) の両方を果たしているとは限らない。** 前者だけ守られると
中断は成功して見え、壊れた状態は次の要求まで観測されない。外部ライブラリの `stop()` を
「打ち切りの正常系」として扱うときは、**その後に同じインスタンスがまだ使えるか**を必ず疑う。
使い回しをやめて作り直すのが、内部状態を読まずに済む一番安い回復手段になる。

### 73. 開発ビルドでは CSP が効かない — ノックサーバーへの WebSocket がリリースだけで死ぬ

**症状**: `npm run tauri dev` では卓が開けるのに、インストールした exe (v0.5.6) では
「ノックサーバーに接続できません: wss://knock.outcasts.jp/ws」で必ず失敗する。
サーバ側は無実 — 同時刻に `curl` で `wss://knock.outcasts.jp/ws` へ WebSocket upgrade を
投げると **101 Switching Protocols** が返っており、TCP 3478 も開いていた。

**真因**: `tauri.conf.json` の CSP が
`connect-src 'self' ipc: http://ipc.localhost http://localhost:* http://127.0.0.1:*` で、
**WebSocket の scheme を一つも許していなかった**。`connect-src` は明示された時点で
`default-src` に落ちないので、`wss:` も `ws:` も全て遮断される。TTS のために localhost を
開けたときの形がそのまま残っていて、あとから足した knock の WebSocket が射程外だった。

**なぜ dev で気づけなかったか**: `devUrl` の間、画面を配っているのは Vite であって Tauri
ではない。CSP は Tauri が自分で配る本番ビルド (`frontendDist`) にだけ乗る。ゆえに
**CSP 由来の破れは dev で構造的に再現しない** — 手元でどれだけ動かしても出ず、
インストールした人の環境で初めて出る。今回それを踏んだのは実装者本人ではなく
「リリース版を入れて試した」経路だった。

**修正**: `connect-src` に `wss: ws://localhost:* ws://127.0.0.1:*` を追加。
単一ホストの allowlist にはできない — 部屋コードの配送先はユーザーが差し替えられる
(契約 `knock_hosting` = 信頼点を自前ホストできることが安全装置) ため。平文 `ws:` を
任意ホストへ開けないのは、自前ホストを TLS へ寄せるため (手元で立てて試す localhost だけ例外)。
**LAN の平文 knock (`ws://192.168.x.x`) は通らない**ので、要るようになったら明示的に開ける。

**PoC**: `tauri.conf.json` を `include_str!` で読み、`connect-src` が `wss:` と
localhost の `ws:` を含むことを表明する unit テスト (Red→Green)。ブラウザの挙動そのものは
再現できないが、**dev で観測できない層の invariant を字面として固定する**ことはできる。

【一般化】**開発時と配布時で「誰が画面を配るか」が違うフレームワークでは、配る側が付ける
ヘッダ (CSP・COOP/COEP・キャッシュ制御) は開発中ずっと不在になる。** そこに依存する破れは
テストではなく配布物でしか出ないので、①その設定に触る変更は必ず配布物で確かめる
②設定の字面を invariant としてテストに固定する、の二段で守る。CSP を締めたあとに
**新しい外部接続を足したとき**が最も危ない — 締めた本人と足す本人が別の作業をしていて、
足した側は dev で通るので気づけない。

### 74. 開発環境が「配布物に無いもの」を既定に持っていた — 存在しないシナリオが初回一覧に居座る

**症状**: まっさらな環境にインストーラーで入れると、パッケージ一覧に **`escape` が居る**。
実体は無いので開けない。開発機では一度も見えなかった (2026-07-23 ユーザー報告)。

**真因**: 初回起動時の既定一覧が `BUILTIN_PACKAGES = ["packages/escape"]` で、しかも
**同梱していなかった**。`tauri.conf.json` に `bundle.resources` は無く、インストーラーは
`packages/` を含まない。repo 直下で開発している間だけ**相対パス**が解決していたので、
「同梱パッケージ」というコメントが事実と食い違ったまま通っていた。

**#73 と同じ形**: 開発時と配布時で足場が違い、開発側だけが余分に持っている。
CSP は「配布時にだけ在るもの」で気づけず、これは「**開発時にだけ在るもの**」で気づけない。
向きが逆なだけで、どちらも**開発機で動かす限り永久に再現しない**。

**修正**: 既定を空にした (ユーザー判断「最初は何もなくていい」)。一覧は書庫から取るか
手で追加するものなので、空が正しい初期状態。あわせて `resetPackages()`
(どこからも呼ばれていない死んだコード) を撤去。空一覧の受け皿 (`packages.localEmpty`) は
既にあったので UI 側の追加は不要だった。

**残る影響**: 既に一覧へ何かを追加した環境では、`packages/escape` が localStorage に
焼き付いたまま残る (追加時に既定ごと保存されるため)。実害は「開けない行が 1 つある」だけで、
UI から削除できるので自動掃除はしない — **存在しないパスを黙って消す実装は、
外付けドライブが外れているだけの正当なパスまで消す**。

【一般化】**「同梱」と書いたら、本当に同梱されているかをビルド設定で確かめる。**
相対パスの既定値は、開発機の cwd という暗黙の足場に乗っているので、配布物では
必ず外れる。そして開発者は永遠にそれを見ない — **まっさらな環境でインストーラーから
入れる**という経路を一度も通らないまま何十回もリリースできてしまう。

### 75. 受け側の allowlist が送り側に追いつかず、卓の開始が黙って捨てられていた

**症状**: 2 台で卓を張ると「卓が始まった」までは進むのに、**ゲストの行動入力欄が灰色のまま**。
ホストは普通に入力できる (2026-07-23 ユーザー実測、複数 PC)。

**真因**: `GuestLink` の受信 switch が卓メッセージを **allowlist で列挙**していて、
`party_turn` / `input_status` / `reveal_order` / `timer_sync` の 4 つしか転送していなかった。
ホストが卓開始時に送る **`table_start` が `default` で捨てられていた**。
ゲストは `applyGameView` を一度も通らないので `started` が false のままで、入力欄の
`disabled` 条件 (`!game.started || …`) に永久に引っかかる。

**症状の非対称がそのまま診断になっていた**: ホストは自分の盤面が最初から始まっているので
平気で、ゲストだけが止まる。「ホスト以外の入力が始まらない」は「ゲストが盤面を
受け取っていない」とほぼ同義だった。

**なぜ Phase C で気づけなかったか**: **2 台無いと絶対に出ない**。fake transport の
統合テスト (Phase B) はターンループを固定するもので、配送層のメッセージ種別は通らない。
frontend にテスト基盤 (vitest 等) が無いので、この層は**実機以外に検証手段が存在しない**。

**修正**: switch を**既定で転送**へ反転した。明示的に処理するのは配送層のもの
(`hello` / `game_response` / `game_event`) だけで、それ以外はすべて卓の語彙として
store へ渡す (知らない型は store 側で無視される)。**送り側に種別が増えたとき、
受け側の列挙を足し忘れても落ちない**形にした。

【一般化】**送り手と受け手が別々に種別を列挙する構造は、片方だけ増えたときに
「エラーではなく無音」で壊れる。** 落として良いものが少数 (配送層) で、通すべきものが
開いた集合 (アプリの語彙) なら、**allowlist ではなく「既定で通し、既知のものだけ横取り」**
にする。今回は受け側が 4 種を数え上げていて、5 種目が生まれた瞬間に無言で死んだ。

---

### 76. 信頼済みの経路は検証を通らない — ということは typo も通る

**症状**: 無し。それがこの罠の全てで、2026-07-25 に「トリガーからチャレンジを実行させたい」
という要望を調べる過程で、**実装を読んで初めて**見つかった。

**機序**: トリガーの `effects` は authored = 作者が書いたものとして信頼され、`adjudicate` を
通らず `apply_ops` へ直行する。これは設計として正しい (`grant_skill` / `set_attribute` /
`set_presence` のような専権 op を成立させている当の仕組み)。だが検証を通らないということは、
**参照先の存在確認も通らない**ということだった。

- `attempt_challenge` の id を typo → `apply_ops` は `scenario.challenge(id)` が `None` なので
  黙って何もしない。トリガー自身は発火するので **narration だけ出て判定が起きない**。
  作者の目には「たまに判定が出ないことがある」としか映らない。
- `attempt_contest` の id を typo → こちらは id を検証せずに `pending_contest` へ入れる。
  **幻の対決が進行中のまま居座り、以後の対決が全部 `ContestInProgress` で却下される**。
  沈黙ではなく盤面の停止。

LLM 提案の経路には `adjudicate` があるので `UnknownChallenge` で弾かれる。**穴は authored
側にだけ空いていた** — 信頼の代償である。

**なぜ未知フィールド lint が届かないか**: キーも値も文字列として正しく、参照先が無いだけ。
serde は何も言わず、lint は「知らないキー」しか見ない。撤去した enum 値が lint の射程外に
なるのと同じ機序 (#50 の周辺で同型のことを書いた)。**機械の網は、網の目の形しか捕らえない。**

**修正**: `ScenarioError::UnknownChallengeInEffects` / `UnknownContestInEffects` を
`lints()` に新設し、trigger effects / challenge の全帰結スロット・tier / contest の
`on_win|lose|tie` を走査して出所つきで名指しする。**fatal ではなく lint** —
この typo を含む配布済み content が受領側で「開けなくなる」方が、沈黙より悪い
(`FlagHintOnAuthoredOnly` を降格したときと同じ判断)。

【一般化】**「検証しない」と決めた経路には、検証の副産物だった存在確認も一緒に消えている。**
信頼は意味論の検査 (この操作をしてよいか) を免除する根拠にはなるが、参照の検査 (その名前は
実在するか) を免除する根拠にはならない。専権・authored・trusted と名の付く経路を作ったら、
「この経路でしか起こせない typo は何か」を別途数え上げること。

---

### 77. 上書き層が場所を持たないと、その層は「同行」しか表現できない

**症状**: `set_presence` で登場させた NPC が、プレイヤーがどこへ移動しても付いてくる。
「その場面だけ登場させたい」相手にも、退場させるトリガーを別途書かねばならず、
書き忘れると永久に同行する (2026-07-25 ユーザーからのプレイ中 FB)。

**真因**: `Location.present` は**場所ごとの** authored 宣言なのに、それを上書きする
`GameState.present_overrides` は `EntityId → bool` で、**場所を持っていなかった**。
土台が場所で索かれ、上書き層が場所を持たなければ、上書きは必然的にモジュール全域へ効く。
つまりこの層は最初から「同行者」専用で、「来訪者」を表現する語彙が存在しなかった。

spec 04 は per-location override を「スコープ外」と明記して先送りしていた。**先送りは
実プレイで請求書になって戻ってくる** — しかも「機能が無い」ではなく「書けるが面倒」という、
作者が我慢して回避策を書き続ける形で。

**修正**: `PresenceOverride` を untagged 両受けにし、`Persistent(bool)` (旧形式 = 同行者) と
`Volatile { present, at: LocationId }` (来訪者 = 立てた場所を離れた瞬間に破棄) に分けた。
破棄は `apply_deterministic_op` の `Move` 適用点 = 逐次射影と実適用が共有する場所に置いたので、
裁定のドライランと実行が構造的に一致する。

**実装中に見つかった分岐**: `ResolveVote` の死亡投影を揮発で書くと、**場所を変えた瞬間に
処刑された者が蘇る**。永続で書くのが正しい。「新しい様式を足したら、既存の呼び出し元が
どちらの様式であるべきかを全部数える」— 追加側でも数え上げが要る実例。

【一般化】**土台が次元 X で索かれるなら、その上書き層も X を持たないと、上書きは必ず
「X 全域」の意味になる。** そしてその意味は多くの場合、二つある使い道のうち片方
(永続・全域) だけを表現し、もう片方 (一時・局所) を「回避策で書けるが面倒」の側へ追いやる。
書けなくはないので機能要望としては上がりにくく、作者が黙って我慢する形の負債になる。

### 78. 「OpenAI 互換」を信じて 3 本の送り分けを 1 本も持っていなかった

**症状**: OpenAI (gpt-5 系) と Meta (api.llama.com) でターン開始直後に必ず 400。
Meta の本文は名指しだった — `only "auto" is supported for `tool_choice`. "none",
"required", and named function choices are not currently supported`
(`param: "tool_choice"`、2026-08-08 ユーザー実測)。

**真因**: `openai_compat::encode` が**モデル・ホストに依らず同じボディを組んでいた**。
互換を名乗るサーバは実際には 3 つの軸で割れる:

| 軸 | 割れ方 | Kataribe の状態 |
|---|---|---|
| 出力上限の**欄名** | gpt-5 系 / o 系は `max_tokens` を 400 `unsupported_parameter` で拒み `max_completion_tokens` を要求。互換サーバ (llama.cpp / vLLM / gpt-oss) は新欄を知らない | 旧欄を**必須欄**で全モデルへ送っていた |
| `reasoning_effort` の**明示** | gpt-5 系は `/v1/chat/completions` で function tools と思考の併用を拒む | grok-4.3/4.5 しか見ておらず gpt-5 には**キーごと省略**していた |
| `tool_choice` の**実装範囲** | Meta は `"auto"` 一値のみ | 名前指定の強制形しか組めなかった |

**② が特に厄介だった**: 送っていないパラメータの名前で拒否される。**省略は「その値が
無効」ではなく「サーバ側の既定を採る」**で、gpt-5 系は既定で思考する推論モデルだから、
こちらが黙っている間に値を決めていたのはサーバだった。「送っていないのだから
こちらの責任範囲の外」という読みが誤り。逃げ道は 2 つ提示される (`/v1/responses` へ移る /
`"none"` を明示する) が、前者は Chat Completions とは別 API で**ワイヤをもう 1 本持つ**
ことになるので採らない。ただし**ツールを送らない周では触らない** — 制約は併用に掛かって
おり思考自体ではないので、一律に止めるとあらすじ要約 (ツール無し) の思考まで殺す。

**③ で `LLM_USE_TOOLS=false` に逃げなかった理由**: 旧 `use_tools: bool` は
「tool_choice が使えない」と「tools が使えない」を**同一視**していた。実態は
`Forced > Auto > Off` の**一軸三値**で、Meta はその中間に落ちる。boolean で逃がすと
no-tools へ**過剰降格**する — 自前の実測で narration 量は tool-use が no-tools の
**1.60×** なので、動きはするが品質のダウングレードになる。

**処方**: `ToolMode` 三値 + 3 軸すべてを純関数の送り分けに。判定は
**明示 > 旧キー > base_url 自動**で、旧キーの `true` は自動判定を上書きしない
(既存 .env が `LLM_USE_TOOLS=true` のまま Meta を指しても正しく `Auto` に落ちる)。
**ホストで判定しモデル名では判定しない** — 拒否はサーバの実装範囲であってモデルの性質
ではなく、中継越しの同じ Meta モデルでは名前指定が通る。加えて `tool_choice` を名指しした
400 で `Forced→Auto→Off` と一段降格して**セッションに latch** する (中継・自前プロキシは
ホスト名から判定できないので、実際の拒否から学ぶ)。名前指定が通るサーバでは 400 が
来ないので一度も発火しない。

**降格しても安全な根拠を先に数えた** (強制が「規約」から「接地」に降格するだけ):
①提示するツールが `emit_delta` 1 本だけ ②GM_SYSTEM の提出行が mode 非依存
③`parse::extract` がフェンス JSON へフォールバックし、無ければ `NoStructuredOutput` で
既存の self-repair ループに乗る。`tool_choice` はボディの値であって安定プレフィックスでは
ないので、**プロンプトキャッシュ (spec 13/14) には一切触れない**。

**【一般化 1】「OpenAI 互換」が保証するのは*メッセージの形*であって、*パラメータの寿命*
でも*実装範囲*でもない。** 欄の送り分けはワイヤ層の**恒常的な仕事**であり、一度きりの
移行作業ではない。同じ構造体に既に同じ形の処方が 2 つあった (`temperature` = 明示時のみ /
`reasoning_effort` = モデル名で送り分け)。3 つ目・4 つ目も同じ形で解けた。

**【一般化 2】400 はパラメータを 1 つずつしか教えない。** ①を直したから②が見えたので、
2 つは同時には現れなかった。プロバイダ移行の不具合は「直す → 次が出る」の形で現れるので、
**1 つ直した時点で「直った」と報告しない。実機で 1 周通るまでが 1 件。**

**【一般化 3】黙っていることは、値を決めていないことではない。** 既定を持つのがこちらか
サーバかは、キーを省いた時点では決まらない。「送っていないから関係ない」と切る前に、
**省いたときに何が採用されるか**を数える。

**副産物 — 参考実装を写さなかった箇所が 1 つ**: 派生プロジェクト側は応答の `Choice.message`
を `serde(default)` で緩く受けている (「互換を名乗るサーバは形がまちまち」)。
Kataribe では**写さなかった** — #34 は Gemini が 200 で `message` 無しを返した**実観測**で、
その時の真因 (`content_filter`) は Parse エラーが raw ごと本文を surface したから読めた。
緩くすると同じ応答が「空の応答」に潰れて理由が消える。**緩さが安全なのは情報を捨てない
ときだけで、ここでは緩さそのものが情報を捨てる。** より育った実装の一般則より、
自分の失敗史に固有の反例が勝つ場合がある。

**同時に分離した 1 件**: `finish == length` の空応答を `EmptyResponse` (一過性) から
`OutputTruncated { limit }` (**非一過性**) へ。上限は入力に対して決定的なので再送しても
同じ所で切れる — リトライはバックオフと課金だけを増やし、画面には「空の応答」としか
出ないので受領者が上限に辿り着けない。`limit` を文面に載せるのは、次の一手が
「`LLM_MAX_TOKENS` をいくつまで上げるか」だから (現在値が分からないと上げ幅を決められない)。

**実機の周回 (一般化 2 の実演)**: 1 周目 = ワイヤは通ったが**次の失敗**が出た — Meta は
`tool_choice` を強制できないのでツールを使わず content に JSON を書き、schema を知らないまま
tool 定義から形を推測して `"ops": "
"` (配列であるべき場所に文字列) を出した。二段で修正
(Auto でも schema を prompt に載せる / `parse` の lenient 二経路が救済の失敗理由を
`.map_err(|_| first)` で握り潰していたのを解く)。**2 周目で Meta・OpenAI とも Green**。
1 件を閉じるのに実機 2 周・修正 2 回かかった。

**副次の一般化 — エラーメッセージが症状を指しているとき、それが真因とは限らない。**
「救済してから再試行する」層は、再試行の失敗理由を捨てると**症状を永久に指し続ける計器**に
なる。しかも型付きパースは前から読むので、後ろが壊れた応答でも先に見つかった型の不一致を
報告する — 本文が途中で切れていても画面には「ops が配列でない」と出続けた。
**推測が尽きたのではなく観測が壊れていた**ので、次の一手は「もっと考える」ではなく
「計器を直す」だった。素の `Value` としても読めないなら詰まりは型ではなく構文、と
返す側を変えたことで、次の周回が決定的な観測になった。

**PoC**: 5 + 2 本 Red→Green。Red は実機の 400 と同じ形で落ちることを先に確認した
(名前指定が出る / 旧欄が出る / `reasoning_effort` が `null`)。
①欄名が族で割れる (両方向) ②gpt-5 は tools を送る周だけ `"none"` を固定し、送らない周は
触らない ③`Auto` は素の `"auto"` を送り tools は残す ④`ToolMode` の決定順
(明示 > 旧キー > ホスト。`true` は上書きしない) ⑤400 本文の名指し判定と降格ラダーが
底で止まる。

### 79. 拒否には二種類あり、静かなほうは全ての計器を素通りする

**観察** (2026-08-09、ユーザーが Muse Spark を GM として実プレイ): Mature 寄りの盤面で、
モデルは**まず遠回しに筋を逸らし**、押し込むと「できません」と言う。Gemini のように
いきなりエラーにはならない。**モデル自身が判断している**形で、Anthropic 系の挙動に近い。

**構造**: 拒否は 2 つに割れる。Kataribe にとっての意味が正反対である。

| 型 | ワイヤ上の形 | Kataribe から見た姿 |
|---|---|---|
| **フィルタ拒否** (Gemini) | 200 + 空応答 + `blockReason` | `LlmError::Blocked{reason}` = **失敗**。turn は落ちるが**理由が読める** (#61) |
| **判断拒否** (Anthropic 系 / Muse Spark) | 200 + 正常な `emit_delta` | **成功**。delta は妥当、ops も正当、裁定は受理 |

**判断拒否は、こちらの保証機構をすべて素通りする。** narration は非検証チャネルなので
(#23 の非対称: op には engine のバックストップがあるが narration には原理的に無い)、
「語りの濃度が落ちた」ことを engine は知り得ない。`adjudicate` は通り、
`CacheStat` は正常、警告も出ない。**唯一の検出器は語りを読む人間**である。

**二次被害 — 拒否が正史に焼き付く**: `chronicle_entry` は GM の `summary`
(空なら narration 冒頭 80 字) を `TurnLog` へ積む。つまり
**「そういう描写はできません」も「話が逸れた先」も、確定した記録として chronicle に入り、
やがて synopsis へ圧縮されて永続する**。1 ターンの興が削がれるだけでなく、
**その回避が「起きたこと」になる**。#47 (信頼チャネルの汚染) の変種で、汚染源が
authored トリガーでも GM の自己汚染でもなく**モデルの content policy** である点だけが違う。

**処方はコードではない**。engine 側にできることは無く (narration の内容判断は
「正本 > 文章力」の外側)、**モデル選択の問題**として扱う。運用上の回復は
セーブスロット (spec 07 Phase D) から巻き戻すこと — 逸れたまま続けると chronicle に
残り、あらすじへ畳まれて取り返しがつかなくなる。

**【一般化】拒否が「エラー」として届くか「妥当な出力」として届くかは、
プロバイダの実装様式で決まり、内容の際どさでは決まらない。** 前者はどれだけ丁寧に
理由を surface しても turn を落とすが、後者は**何も落とさずに製品の質だけを下げる**。
後者を計器で捕まえようとしてはいけない — 非検証チャネルの内容判断を機械化することは、
「LLM に状態の真実を持たせない」という北極星の逆を要求する。**モデル評価の軸に
「拒否の様式」を入れ、盤面の傾向と突き合わせて選ぶ**のが正しい層である。

**副次 — 同じモデルが仕事によって優劣が逆転する**: 同じ Muse Spark が
**シナリオ生成では良い**と評価された (同ユーザー、同日)。生成物は YAML =
作者が後から書き換えられる素材だが、GM の語りはそのままプレイヤーが読む製品で
逃げ場がない。**「良いモデル」は仕事ごとに違う**ので、authoring と GM を
一つの推奨に畳まない。

### 80. 「OpenAI 互換」の口が無いプロバイダがある — Perplexity は `/chat/completions` を持たない

**観察** (2026-08-20、ユーザー実機): app の `.env` を `LLM_BASE_URL=https://api.perplexity.ai/v1`・
`LLM_MODEL=perplexity/deepseek-v4-flash-0731` にして開始すると即エラー。Fuseforks が
2026-08-19 に同じ形で踏んでいた (**404・本文なし**)。probe 5 本 + 公式文書 (`docs.perplexity.ai`)
で確定:

| 口 | 実態 |
|---|---|
| `/v1/chat/completions` | **存在しない** (404・本文なし。互換経路が既定で叩く先) |
| `/router/v1/chat/completions` | Router API = OpenAI 互換・接地なし。**有料クレジットが要る** (403 `restricted_api_key`、Fuseforks 実測) |
| `/v1/agent` = `/v1/responses` | Agent API (OpenAI Responses 互換別名)。**鍵だけで通る** |

**真因は #78 の延長**: 「互換」を名乗る層で保証されるのはメッセージの形だけ (#78) と書いたが、
Perplexity は**その形を話す口自体が既定の場所に無い**。`base_url + /chat/completions` という
組み立て規約が、プロバイダによっては存在しないパスを指す。404 に本文が無いので、
受領者には「URL を間違えた」としか見えない。

**修正**: 第 4 の adapter **`responses.rs`** (OpenAI Responses 形 `POST {base_url}/responses`)。
`api.perplexity.ai` かつ `/router/` を含まない base_url は `Provider::Responses` へ自動判定
(Gemini の `/openai` 例外と同じ形 — 互換の口を選んだ利用者は壊さない)。明示は
`LLM_PROVIDER=responses`。写経元は Fuseforks `openai_responses.rs` (Spec 34) だが、
Kataribe が使う欄だけを送る (web 検索・思考の要約・`include` は持ち込まない)。

**probe で分かったこの口の癖 3 つ** (実装の前提):
1. **`tool_choice` の名指し `{type:"function", name}` は 200 で受理されるが黙殺される**
   (message が返る)。文書の request schema にも `tool_choice` は無い。一方 **`"required"` は
   効く** (3/3 で function_call、無指定は 2/3)。提示ツールが `emit_delta` 1 本の Kataribe では
   `required` が名指しと等価なので、`ToolChoice::Specific` を `required` へ畳む。
   **「受理された」≠「効いた」** は #52 (Gemini の oneOf 黙殺) と同族 — 受理テストでなく
   **出力形のテスト**でしか検出できない。
2. 関数ツールは **flat** (`{type, name, description, parameters}`)。互換層の `function` 入れ子
   ではない。Kataribe の実 schema (oneOf 入り・$ref inline 済) はそのまま受理され、
   `ops` を正しい配列で返した (`set_flag` + `move` の 2 op)。
3. 出典は `annotations` でなく **`search_results` という output item**、usage に **`cost` (USD)**
   が載る (検索 1 回 $0.0025)。Kataribe は web 検索を送らないので出典は来ないが、
   decode は未知種別を落として壊さない形にしてある。

**キャッシュ計数は `input_tokens_details.cached_tokens`** (実ワイヤ)。文書は
`cache_read_input_tokens` と書くので両方受ける。**live では CLI 2 ターン (prompt ~7k) とも
cached=0** — ただし **n=2 で「返さない」とは断定しない** (2026-08-09 に Meta で同じ早合点を
した直後である。#53 / Meta 訂正と同じ方法論の罠)。「今回は 0 だった」で止める。

**→ 同日に床を実測して決着 (ユーザーが GUI 4 ターン cached=0 を報告、「Fuseforks では
ヒットしていた」)**。Fuseforks の `fuseforks.log` に実ヒット (prompt 29k〜39k で
cached=24320/32512、同じ `backend=openai-responses`) が残っていたので「この口では出ない」は
棄却、probe の生 JSON で `cached_tokens: 0` と**欄は来ている**ので decode の問題も棄却。
残るのは形かサイズ → **同一プレフィックスを 3 回送る計測をサイズ別に** (schema 同梱・
`required`・deepseek-v4-flash-0731):

| 同一プレフィックス | 1 回目 | 2 回目 | 3 回目 |
|---|---|---|---|
| in≈7.7k | 0 | 0 | 0 |
| in≈13.3k | 0 | **8192** | 8192 |
| in≈20.3k | 8192 (前段と共有部分) | **16384** | 16384 |
| in≈27.3k | 16384 | 0 (確率的 miss) | **24576** |

**`cached_tokens` は 8192 トークンのブロック単位**でしか返らず、**最初のブロックに満たない
プレフィックスは 0**。Kataribe の安定プレフィックス (emit_delta schema ≈2k + GM_SYSTEM +
scenario_brief ≈ 6〜7k) は**最初の 8192 に届かない**ので 0 — Fuseforks は 29k 超だから
当たっていた。取得方法ではなく**床**。Gemini 3.7-flash の 19,000 床 (Fuseforks #104) /
Gemini 3.5-flash の ~8000 崖 (#54、向きは逆) / xAI の 128 ブロック (#57) と同族で、
**キャッシュの計数粒度と床はプロバイダ×モデルごとに違い、請求メタデータでしか測れない**。
確率的 miss も 1 回出た (xAI #57 と同型)。
**【2026-08-21 追記 = 粒度の訂正】** ユーザー実プレイで input 12206 → **cached 10496** (86%)。
10496 は 8192 の倍数ではない (= 8192 + 2304 = 128×82) ので、「8192 ブロック単位」は
合成パディングで倍数ばかり踏んだ偶然だった。**正しくは「床 8192・粒度はそれより細かい
(128 の倍数と整合 = xAI #45 と同じ粒度の可能性)」**。床 (7.7k→0) の主張は不変で、
Kataribe の cache_floor=8192 もそのまま正しい。

**割引は実測 ≈0.22×** (8192 tok の `cache_read_cost` $0.00023 = $0.028/M、非キャッシュ
`input_cost` $0.129/M) だが、**Kataribe の 8k ターンは非キャッシュでも ≈$0.001**。詰め物で
床を越えさせても節約は 1000 ターンで ≈$0.6 → **コードでは対処しない** (パディングは
smell で、大シナリオ・長セッションは自然に床を越える)。GUI のキャッシュ健全性 ⚠ は
この model では鳴るが、#44 注記の「非対応/不安定なプロバイダでは正常」の側。
**probe の副産物**: `max_output_tokens: 64` + tools で 400 `invalid request` (64 単独・
300 + tools は通る。理由未特定・Kataribe の既定 4096 には無関係)。

**【一般化】`base_url + 固定パス` の組み立て規約は、プロバイダがその口を持つことを前提に
している。** 404 は「パスが無い」であって「鍵が違う」でも「モデルが違う」でもないのに、
本文が無いと受領者には区別がつかない。**判定はホストで行い、互換の口 (`/router/`) を
選んだ利用者は壊さない** — 自動判定の例外は常に「より狭い条件を先に見る」で書く
(Gemini `/openai` / Perplexity `/router/`)。

**鍵の名の罠 (小)**: 公式文書は `PERPLEXITY_API_KEY` と書くが Kataribe の欄は
`LLM_API_KEY` で変わらない。ユーザー端末には `PPLX_API_KEY` (Fuseforks 由来) も在る。
live テスト (`tests/live_responses.rs`、`--ignored`) は両方を読む。

**未測定**: 他の Responses 形の口 (OpenAI 本家 `/v1/responses`) でこの adapter が通るか
(名指し `tool_choice` が効く口では `required` でも同じ結果になるはずだが未検証) /
Perplexity のキャッシュが長セッションで効くか / `reasoning_tokens` の扱い
(`generate` で 15 字の答えに output=398 が出た — 思考が混じっている可能性。計測のみ)。


### 81. 同じ族の中でも欄の有無はモデルで割れる — `input_fidelity` は既定モデルで 400

**観察** (2026-08-21、spec 25 未決 1 の実測): 参照画像つき `POST /v1/images/edits` に
`input_fidelity=high` を足すと、**Kataribe の既定モデル `gpt-image-1-mini` は 400** を返す:

```
{"message":"input_fidelity 'high' is not supported for gpt-image-1-mini.",
 "type":"image_generation_user_error","param":"input_fidelity",
 "code":"invalid_input_fidelity_model"}
```

同じ鍵・同じ部品列で `gpt-image-1` に投げると 200。`low` は mini でも 200 で、usage が無指定と
**完全一致** (image_tokens 1032) = 既定は low。`gpt-image-1` の `high` は画像入力トークンが
**323 → 6531 = 20.2×**（所要時間はほぼ不変 21.1→23.1s ＝ 課金は増えるが体感は変わらない）。

**#76 / #77 / #78 と同じ族だが、割れ目が一段細かい。** あちらは「プロバイダによって欄名・
実装範囲が違う」だったが、これは**同一プロバイダ・同一エンドポイント・同一モデル族の中**で、
接尾辞 `-mini` が付いた側だけが欄を持たない。しかも `gpt-image-1-mini` は文字列として
`gpt-image-1` を**含む**ので、`model.starts_with("gpt-image-1")` のような素朴な名前判定は
**mini を上位モデルと誤認する**（#78 で `bare_model()` を入れた時と同じ罠の裏返し）。

**危うかった順序**: 既定モデルを軽量側 (`gpt-image-1-mini`) へ倒したのは前日 (2026-08-20、
a922082)。もし「参照画像があるなら忠実度は高い方がいい」と素直に `high` を既定にしていたら、
**設定画集を置いた受領者だけが箱から出してすぐ全滅**する。既定値を 2 つ動かすとき、その 2 つが
互いの前提になっていないかは組み合わせでしか出ない。

**副次の観察 (見た目)**: `quality=low` + `high` は衣装の細部（茶のブーツ・手袋・金の縁取り）を
残す代わりに**顔が崩れ砂目が出た**。`quality=medium` で撮り直すと崩れは消え、`high` 側だけが
参照の衣装細部と髪色を保った ⇒ **粗さは fidelity でなく出力品質側の artifact**。
「高忠実度にしたら汚くなった」は原因を取り違えやすい（外部の報告にも同じ症状がある）。
ただし**各アーム n=1・判定者は Neo・Images API に seed が無い**ので、この見た目の判定は
トークン数や 400 のような決定論的事実と**同じ強さでは扱わない**。

**【一般化】「そのモデルがその欄を持つか」は族名では決まらない。** 欄の有無をコードで
分岐させるなら、名前表ではなく**実際の 400 から学んで latch する** (#78 の `tool_mode`
自己降格) 方が、中継・別名・新モデルに対して壊れない。名前で判定してよいのは、
接尾辞まで含めた完全一致を許容できるときだけ。


### 82. キャッシュが 0 なのは取り方ではなく口 — 同一プロバイダでも互換口と Responses 口で実装が違う

**観察** (2026-08-21、ユーザー報告「muse-spark と Perplexity のキャッシュが取れず警告が出て
不安」起点): Fuseforks は両プロバイダでキャッシュ値が取れるのに Kataribe は 0 が続く。
調査で**二つの別問題**に分解された。

**① Meta (`api.meta.ai`)**: Kataribe は互換口 (`/chat/completions`) で話しており、そこでは
`cached_tokens` が「たまにしか」返らない (2026-08-09 実測)。**同じ鍵・同じモデルで
`/v1/responses` を probe すると、キャッシュは確実に効いた** (input 1107 中 cached 1073。
ウォームアップ数リクエストあり = Grok #45 と同型)。Fuseforks が値を取れていたのは
Responses 口を使っていたから (spec 37) — **パースの問題ではなく、キャッシュ実装が
エンドポイント単位で違う**。解: api.meta.ai をホスト自動判定で Responses へ。
方言 3 点 (tool_choice は auto のみ → 欄ごと送らない + schema を prompt 末尾へ /
effort に max 無し → xhigh へ丸め / store:false は受理) を `responses::Flavor` に凍結。
live: Kataribe 実装コードの 2 リクエスト目で **cache_read=3889**。

**② Perplexity**: 取り方は正しい。**8192 トークンブロックの床** (#80) 未満のプレフィックス
(Kataribe は ~7k) では cached が構造的に 0 になるだけ — Fuseforks が取れるのは prompt が
29k 超だから。**0 は故障ではなくサイズ**。しかし GUI のキャッシュ健全性警告 (連続 miss 3)
はこれを故障として鳴らし、「安価なはずのプロバイダで割高警告が出る」という逆向きの不安を
作っていた。解: `CacheStat.floor` — 床未満の prompt の miss は**数えない** (Perplexity 8192 /
Anthropic 4096 / 他 0。累積とリングは正直に積む = 曲線は嘘をつかない)。

**【一般化】「キャッシュが効かない」の診断は、パース → 床 → 口 の三段で切り分ける。**
(a) 欄名の取りこぼし (パース)、(b) 最小プレフィックス未満 (床 — 詰め物は smell #80)、
(c) **同一プロバイダ内のエンドポイント差** (口 — 本件の新発見)。「互換」を名乗る口は
メッセージの形だけでなく、**課金最適化の機構ごと持っていないことがある**。#78 (欄の寿命) /
#80 (口の不在) に続く「互換」の第三の割れ方 = **口はあるが中身が薄い**。警告を出す側の
責務も対になる: 構造的に不可能な条件で鳴る警告は、真の警告の信頼を削る (#53 の
「warn の誤爆は warn を無視する習慣を作る」と同型)。


**【同日追記 = ①の訂正】「Responses 口は確実」は n=2 の過剰一般化だった** (#53/#57 の方法論、
そして 2026-08-09 の Meta 互換口の訂正と**全く同じ轍を同じプロバイダで踏んだ**)。追加 probe
15 リクエスト: **実プレイの形 (固定プレフィックス + 可変 user) は 0/9**・完全同一の再送でも
2/4。最初の「1107 中 1073」「live 3889」は**どちらも同一リクエストの再送がたまたま当たった**
もので、GM ターン (毎ターン user が変わる) では構造的に効かない。ユーザーの実プレイ (turn 6
で警告発火) が正しい観測だった — **警告は嘘をついておらず、私の検証が実戦の形をしていなかった**。
処方を訂正: Meta の Responses 化は維持 (400 降格ダンスの解消・effort・usage 詳細は実利)、
キャッシュは「不安定」へ格下げし **cache_floor = MAX (miss を数えない = 警告対象外)**。
検証の一般化: **キャッシュの live 検証は「同一リクエストの再送」では接地にならない — 
実戦は必ず 末尾 が変わるので、可変部を変えた列で測る**。

### 83. 「参照が意味をなしていない」— 渡す側が正しくても受け取る側に差し込み口が無ければ沈黙する (ComfyUI / Krea 2)

**症状** (2026-08-22 ユーザー報告): 設定画集 (spec 25) を置いても ComfyUI の挿絵がキャラに寄らない。
Kataribe は画集を `/upload/image` へ正しく上げ、`%ref_n%` の置換も正しく動いていた。

**真因は二つ重なっていた**: ①ユーザーの実ワークフロー (`Krea2 Moody.json`) に `%ref_n%` が**一つも無い**
— 上げた画像はどのノードにも繋がらず、エラーも警告も出ない (送る側の成功だけが計器に乗る)。
②rev2 契約「未使用の `%ref_n%` は残す・LoadImage の無効化はワークフロー側の責務」は、**画集の枚数ごとに
ワークフローを貼り替える運用**を暗黙に要求していた。残った `%ref_2%` は LoadImage を File not found で
落とすので、3 枚用のワークフローを 1 枚の盤面で使うと生成自体が死ぬ。誰もそんな運用はしない。

**処方**: (a) 未置換 `%ref_n%` を持つノードを**ノードごと外し、そこへの辺を切る** (`comfy_prune_unfilled_refs`)
＝ワークフロー 1 本が 0〜3 枚を受ける。(b) 設定タブに「差し込み先 `%ref_1%` が無い = 送られても使われない」の
警告 (①の沈黙を見せる)。(c) 同梱テンプレート `comfy_krea2_ref.json`。**←2026-08-26 に (c) は撤去**
(ユーザー決定。ComfyUI を用意できる人はモデルも絵柄も自前で、同梱するとモデルの入手までサポート対象に
見える)。同梱は汎用 1 本だけになり、テンプレートが担っていた「置換語の入れ方の実例」の役目は
**警告 3 本** (`%ref_1%` / `%seed%` / `%negative%`) が引き継いだ — 実例が消えると入れ忘れは
沈黙するので、撤去と警告の追加は対で入れている。

**接地で分かったこと**: Krea 2 は ComfyUI 本体が参照をネイティブ実装している (`model_base.Krea2` が
`reference_latents` を Kontext 同型でシーケンス連結)。IPAdapter 系は不要で、core の
`TextEncodeQwenImageEditPlus` (clip+vae+image1..3) だけで **LoRA 無しの turbo でも識別性が保たれる**
(LAN 実機・同 seed・n=1 目視: 参照あり＝銀髪/緑目/赤マフラー/紺×金鎧を保持、なし＝金髪ロング/青目/銀鎧)。
副作用＝**参照の無地背景が構図に漏れ、灰色の枠つきビネットになる**。プロンプト指示で大きく減るが消えない
→ プロンプト書きの規律に「無地背景・余白・枠・文字を持ち込まず場面の背景を全面に」を追加。

**一般化**: 「渡した」と「使われた」は別の計器で測る。送信側の成功 (200・置換済み) は受信側に差し込み口が
無い失敗を隠す — 受信側の構造 (ワークフローに `%ref_1%` が在るか) を送信前に検査して、沈黙を警告に変える。
#75 (`table_start` の取りこぼし) と同族で、あちらは受信 switch の allowlist、こちらは受信グラフの配線。


### 84. 揮発状態のリセットが 2 箇所に手書きで散っていると、**追加**でも両方落ちる

**症状** (2026-08-23 ユーザー報告): spec 27 で入れた「この一枚への指示」(`imageDirection`) が、
**新しいゲームを始めても残っていた**。仕様 (spec 27 決定 12) にもコミットメッセージにも台帳にも
「新規/ロードで消す」と書いてあり、**書いた本人が書き忘れていた**。

**機序**: 挿絵まわりの揮発物を捨てる契機は 2 つある — ①新規/再開/ロード (`applyGameView`)
②章の遷移 (`play_turn` の transition 分岐)。両方に**同じ列挙が手書きで生えて**おり、spec 27 が
揮発物を 1 つ増やしたとき、その列挙に触れなかった。

**これは #撤去の非対称 (mandate) の裏面**。あちらは「撤去は既存節の読み直しを要求するので落ちる」
だが、こちらは**追加**で落ちている。追加が目に入るのは**その列挙を編集しているときだけ**で、
新しいフィールドを `state` に足す作業は列挙のある場所を一度も開かない。ゆえに
「気をつける」では防げず、**列挙を 1 本にする**のが処方 (`dropVolatileImage()`)。

**一般化**: 同じ規律が 2 箇所に手書きで在る形は、撤去でも追加でも落ちる。**捨てる物のリストは
1 箇所に持ち、契機の側がそれを呼ぶ。** 「片方だけ直った」状態は動作でしか見えず、しかも
**仕様・台帳・コミットメッセージは正しいまま**なので、読んでも気づけない (今回まさにそれ)。

**接地の限界**: frontend にはテストランナーが無く、この修正の Red→Green は**ユーザーの実機観察**
(Red) と目視 (Green) に依存する。列挙を 1 本にしたのは、次に揮発物が増えたとき同じ形で落ちない
ようにするためで、今回の修正そのものを機械で守るものではない。

### 85. 入力を指す語がプロンプトに残ると、画像モデルはそれを**被写体**として描く

**症状** (2026-08-23 ユーザー実測): 参照画像つきで挿絵を出すと、**1 枚の場面ではなく資料集のような
上下 2 分割の画像**が返る (同じ部屋・同じ二人のカットが縦に並ぶ)。

**真因**: spec 25 決定 8 の規律が、プロンプト書きに「登場人物と場所の見た目は参照に従い、
**プロンプト内で `(as in the reference sheets)` と指せ**」と要求していた。書き手の LLM は忠実に
その語を出力へ入れ、**画像モデルはそれを構図の指示として読む** — reference sheet とは「複数カットを
並べた資料」だからである。つまり**入力の説明が出力の説明として解釈された**。

**参照はテキストで指す必要が無かった**。運び方はどれも画像そのものを渡す経路で (Gemini の
`inlineData` / OpenAI `images/edits` の `image[]` / ComfyUI の `reference_latents`)、モデルは添付を
直接見る。指し示す語は情報を足さず、被写体の語彙としてだけ効いた。

**処方** (prompt 層のみ・engine 不変): 規律を**対の 2 箇条**へ。①見た目は髪色・髪型・目の色・服装の
**具体語**で書く／**『参照画像』『設定画集』『reference sheet』のような参照そのものを指す語を書くな**
②**ひとつながりの 1 場面**として描く (`a single continuous scene, one frame, no panels or split screen`)。
②は①の取りこぼしに対する保険で、参照つきのときだけ足す (0 枚なら spec 24 と byte 一致は不変)。

**一般化**: **入力について書いた語は、出力についての語として読まれうる。** メタな指示 (どこを見よ・
何に従え) をモデルへの本文に混ぜると、本文はすべて被写体の記述として解釈される。#28 (narration へ
漏れた tool-call の format token) と同族で、あちらは構造マークアップが本文に混ざり、こちらは
**入力の呼び名**が本文に混ざった。参照・添付・資料のように「渡すもの」がある経路では、
**渡した事実は運び方が伝え、本文は描くものだけを言う**。

**接地の限界**: n=1 (ユーザーの実機 1 枚)。分割が「reference sheets」の語だけで起きたのか、参照画像
自体が資料集レイアウトだったことの寄与があるのかは分離していない (後者なら②が効き、前者なら①が
効く。両方入れたので次の実機で分割が消えても、どちらが効いたかは分からない)。

### 86. 名前が固定で中身が入れ替わる置き場では、URL は識別子として足りない

**症状** (2026-08-23 ユーザー実測): 参照ストックで**どの枠を消しても、末尾の絵が消えたように見える**。
3 枚あるときに 1 番を消すと 3 番が空になり、1・2 番には元の絵が残って見える。

**engine は正しい。** `delete_slot` は 1 番のファイルを消し、後続を前へリネームして詰める
(`ref2→ref1`, `ref3→ref2`)。ファイル**名**は `ref1..k` のまま動かず、**中身だけが入れ替わる** —
これは前詰め不変条件 (spec 27 決定 10) が意図してそう設計したもので、そのおかげで
「UI 番号 = ファイル名番号 = ワイヤ番号」が保たれている。

**真因は提示層のキャッシュ**。サムネイルは `convertFileSrc(dir/ref1.png)` の `asset://` URL で、
生成画像は全部 `.png` なので**削除の前後で URL が 1 バイトも変わらない**。WebView は同じ URL を
キャッシュから出すので、`ref1.png` の中身が A→B に変わっても画面には A が出続ける。結果、
残ったのは B・C なのに画面は A・B を映し、**末尾が消えたように見える**。

**見落とした理由が PoC の中にある**。`delete_compacts_and_preserves_extensions` は
`ref1.png / ref2.jpg / ref3.webp` と**拡張子を散らして**書いていた。その形ではリネームで
ファイル名も変わるので、キャッシュは自然に割れる — **実運用 (生成画像は全部 png) とは違う、
たまたま安全な側だけを固定していた**。同じ拡張子の列を足したら、名前が動かず中身だけ変わることが
テストの字面に現れた (#82/#57 の「観測の形が実戦の形と違う」の再演。今回は観測でなくテストの形)。

**処方**: 変更のたびに繰り上がる版 (`refStockRev`) をサムネイル URL に `?v=` で付けて割る。
バイト長や mtime でなく単調カウンタにしたのは、**同サイズの絵に入れ替わっても必ず割れる**ため。

**一般化**: **安定した名前を持つ置き場で中身が入れ替わる設計にしたなら、その名前を URL に使う側は
必ず版を持つ。** 名前の安定は機構の要求 (ここでは番号の恒等一致) で正しく、キャッシュはその
安定を「同じ絵」と読む。engine が正しいまま画面だけが嘘をつくので、ログにもテストにも出ない。

**接地の限界**: `?v=` が Tauri の asset protocol を素通りする (query はパス解決に混ざらない) 前提。
GUI 実機で未確認。もし 404 になるなら、割り方をファイル名側 (世代つきの名前) へ移す必要がある。

---

### 87. 失敗のたびに次の入力が重くなる — リトライが仕事を膨らませる形

**症状 (2026-08-26 ユーザー実機、長めのセッション)**: あらすじ要約が毎ターン
`タイムアウト (15 秒)` で失敗し続け、止まらない。ユーザーの言: 「長くなると要約の失敗が
多くなる。一度失敗するとどんどんログが溜まっていく」。

**真因は二つ重なっていた。**

**① 15 秒が短い。** `SYNOPSIS_TIMEOUT_SECS` は「受理ターン直後の同期実行がプレイを長く
止めないための上限」として選んだ値だった (spec 10 rev2)。だが遅いモデルでは
**毎ターン 15 秒払って必ず失敗する**という最悪の形になる — 待ち時間の節約が目的だったのに、
一度も成功しないので払った時間が全部捨てられる。**一度 60 秒払って成功する方が安い。**
他の生成経路 (エピローグ 30 秒・挿絵のプロンプト書き 60 秒) から見ても 15 秒だけが外れ値だった。

**② あふれ契機の失敗が範囲を凍結していなかった。** `abandon` は遷移契機だけを
`pending_transition` へ凍結し、あふれ契機は「次の受理ターンで範囲を再計算」していた
(「章を跨がないので安全」)。ところが `next_job` の `end` は
`unc[unc.len() - 1 - KEEP_RECENT].turn` なので、**未圧縮が 1 本増えるたびに範囲が 1 つ伸びる**。
つまり失敗するほど次のリトライが重くなる。使い捨て probe で実測: 5 ターン経過で
`end=11 → end=16`（対象 11 本 → 16 本）。**タイムアウトで失敗した仕事を、より大きくして
やり直していた。**

**処方三点**（①だけでは追いつかれるので対で入れる）:
(a) 既定 60 秒 + `SUMMARY_LLM_TIMEOUT_SECS` で上書き（既存 `SUMMARY_LLM_*` 一族に合わせた env
直読み）。(b) **契機を問わず範囲を凍結**（フィールドを `pending` へ改名・旧セーブは
serde alias で読む）。(c) **同一範囲を 3 回失敗したら機械 join で確定して先へ進む** —
(b) だけだと恒久的な失敗条件（規約ブロック #61・恒常タイムアウト）で永久に詰まり、その間ずっと
毎ターン待たされる。あらすじの質は落ちるが LLM を呼ばないので必ず成功する。
**質の劣化より停止の回避を採る。**

**一般化**: **リトライは、やり直す仕事の大きさを変えてはいけない。** 範囲を「そのつど現在の
状態から計算し直す」設計は、正常時は自己修復的で美しいが、対象が時間とともに増える場では
**失敗が次の失敗を確実にする**正のフィードバックになる。凍結（範囲を固定）と逃げ道（K 回で
劣化版に落とす）は対で入れる — 凍結だけでは詰まり、逃げ道だけでは膨らむ。

**なぜ気づきにくかったか**: 失敗そのものはログに出ていた（警告は毎ターン出る）。出ていなかったのは
**リトライの対象が回を追って大きくなっていること**で、これはどの行にも書かれていない。
症状は「たまに失敗する」に見え、実際は「失敗するほど失敗しやすくなる」だった。

**残る設計上の選択肢（未実施）**: 圧縮は今も `play_turn` の中を `.await` で塞いでいる。
60 秒に延ばした分、成功時の待ちも最大 60 秒になりうる。バックグラウンド化は spec 10 rev2 で
「状態競合・終了時消失・recent_log との瞬間不整合を防ぐ利得の方が大きい」として見送った判断で、
覆すなら別 spec。

---

### 88. 使っていない機構が、既定で口を塞いでいた — Tauri の `dragDropEnabled`

**症状 (2026-08-26)**: 右ペインの顔アイコンを参照ストックの枠へドラッグする経路を実装したが、
実機でそもそも**掴めない**。`dragstart` が一度も発火しない。

**真因**: `tauri.conf.json` の window 設定 `dragDropEnabled` は**未指定＝既定 true** で、Tauri は
OS 側の drop ハンドラ (Windows なら WebView2 の `IDropTarget`) を登録する。これがページ内の
HTML5 ドラッグより先に口を押さえる。**Kataribe はネイティブの drag-drop イベントを一箇所も
使っていない** (`tauri://drag-drop` / `onDragDropEvent` とも grep でゼロ) のに、使っていない
機構のために web の機構が死んでいた。`false` にして解決。

**ユーザーの見立ては半分当たっていた** — 「まだ画面ドラッグを使っている箇所が無いから機構が
開いていないのかも」。正しくは「開いていない」のではなく「**別のものが既定で先に占有している**」。
どちらも「有効化が要る」で処置は同じだが、機序が違うと探す場所が変わる (フレームワークの
権限設定を探すか、window 設定を探すか)。

**予測が当たったので機序も確認できた**: この設定が原因なら、2026-08-24 に入れた
**ローカルファイルのドロップも一度も動いていなかった**はず (クリックのファイル選択でしか
試していなかった)。実機で両方いっぺんに動いた。

**一般化**: **プラットフォーム層が「親切のために」既定で有効化している機構は、使っていなくても
上位の同種機能を奪う。** 症状は「自分の書いたコードが動かない」に見え、自分のコードを何度
読み直しても出てこない — 探す先はフレームワークの既定値である。判定は安い: **その機構に
依存しているコードが 1 行でもあるか grep する。ゼロなら切って失うものは無い。**

**接地の限界**: 「WebView2 の `IDropTarget` が横取りする」は機序の説明であって、私が実測した
のは「未指定＝既定 true」「依存コードがゼロ」「false にしたら動いた」の 3 点。この 3 点だけでも
処置は正しいが、機序の詳細は Tauri の実装を読んでいない。

### 89. 型エイリアスは新しい型を作らない — Tauri `manage()` の TypeId 衝突

**症状**: spec 28 Phase A〜D を全部積んだ後、実機の `tauri dev` が初回起動で panic —
`state for type 'tokio::sync::mutex::Mutex<core::option::Option<std::path::PathBuf>>'
is already being managed`。テストは workspace 362 / app 63 で全 green のまま。

**真因**: 編集ルートを `type EditorRoot = Mutex<Option<PathBuf>>` の**型エイリアス**で
作った。既存の `GuestAssetRoot` (spec 23) も同じ `Mutex<Option<PathBuf>>` のエイリアスで、
Tauri の `manage()` は **TypeId をキー**に state を引く — エイリアスは TypeId を変えない
ので、二つ目の `.manage()` が「同じ型を二度」になり起動時 panic。名前が違っても型は同じ。

**なぜテストで捕まらないか**: unit テストは Tauri の builder を通らない (`manage` の登録は
`run()` の準備でだけ起きる)。**コンパイルも通る・テストも緑・落ちるのは実機の起動だけ**、
という検出の死角。GUI 目視の初手 (起動) で出たのは、目視が残っていたからで、偶然ではない。

**処置**: newtype (`struct EditorRoot(Mutex<Option<PathBuf>>)`) へ。TypeId が分かれるので
衝突は構造的に不可能になる。既存の `GuestAssetRoot` は触らない (動いているエイリアスを
同時に直すと変更が二箇所になる — 衝突は片方が newtype なら消える)。

**一般化**: 状態コンテナが**型で引く**仕組み (Tauri の manage / 依存性注入の類) に登録する
ものは、**中身が汎用型ならエイリアスでなく newtype にする**。エイリアスで済むのは名前が
ドキュメントの役割しか持たないときで、型がキーになる文脈では名前でなく TypeId が同一性
そのもの。同型の state を後から足す人は最初の一つがエイリアスだったことを知らない —
二つ目を足した瞬間に最初の一つごと落ちる (落とすのは後から来た方だが、原因は先にいた方の
形にもある)。

**接地の限界**: panic はユーザーの実機報告で、私は再現ビルドを起動していない (headless)。
ただし機序は Tauri の manage が TypeId キーである既知仕様 + エイリアスの言語仕様で閉じて
おり、newtype で TypeId が分かれることも言語仕様。修正後の起動確認はユーザーの再実行待ち。

### 90. リスナーの追加が API の実行経路を変え、既存の許可の射程から外す — Tauri の close → destroy

**症状**: spec 28 の「アプリ終了時の未保存確認」(`onCloseRequested`) を入れた後、
タイトルバーの閉じるボタンが**無反応**になった。編集モードと無関係に、常に。

**機序**: Tauri v2 で JS の `onCloseRequested` リスナーが**一つでも居ると**、`close()` は
窓を閉じずイベントを発火するだけになり、閉じる実行は JS wrapper の
`handler を await → preventDefault されていなければ destroy() を invoke` に移る。
capabilities には `core:window:allow-close` はあったが **`allow-destroy` が無く**、
destroy がプラグイン層で拒否 → 拒否はイベントリスナー内の Promise で握り潰され、
画面には何も出ない。**リスナーを足しただけで、閉じる操作の実行主体が
「Rust の close (許可済)」から「JS の destroy (未許可)」へ移った**。

**処置**: `core:window:allow-destroy` を capabilities に追加。

**一般化**: **フックを登録すると、既存操作の実行経路が変わることがある** — 操作の名前
(close) は同じでも、実際に走る API (destroy) が別物になり、allowlist・権限・CSP の
射程から静かに外れる。#73 (CSP は明示した時点で default-src に落ちない) と同族の
「許可リストは書いた当時の実行経路にしか効かない」問題で、こちらは dev でも踏む分
発見は早い。フック追加の際は「このフックが無いとき誰が実行していたか・有るとき
誰が実行するか」を一度問う。

**接地の限界**: 拒否がコンソールにどう出ていたかは未確認 (ユーザー実機・私は headless)。
wrapper の実装 (`onCloseRequested` → destroy) は node_modules の実物で確認済み。

### 91. `asset://` の画像を canvas に描くと汚染される — クロップが SecurityError で落ちた

**症状**: spec 28 のクロップ (エディタのメディア / 参照ストックの枠) で「切り抜いて保存」を
押すと `SecurityError: Failed to execute 'toBlob' on 'HTMLCanvasElement': Tainted canvases
may not be exported.`。切り抜きの UI は動くのに、書き出しの一歩手前でだけ落ちる。

**機序**: `<img>` を `crossorigin` 無しで読むと、ブラウザはその画像を **CORS で取得していない**
ものとして扱い、canvas へ描いた時点で origin-clean フラグを落とす (汚染)。汚染された canvas は
`toBlob` / `toDataURL` / `getImageData` が全部 SecurityError になる — **描画は成功し、
取り出しだけが禁止される**ので、症状が「保存の瞬間」に寄る。`asset://` は Tauri のカスタム
プロトコル = ページとは別 origin なので、ローカルのファイルでもこの規則に掛かる。

**処置**: `<img crossorigin="anonymous">`。Tauri の asset protocol は
`Access-Control-Allow-Origin: <window_origin>` を返す (`tauri/src/protocol/asset.rs:21`、
実物のソースで確認) ので、CORS を宣言して取れば origin-clean のまま描ける。

**代替案を採らなかった理由**: ①`fetch` して blob 化 — CSP の `connect-src` を localhost に
絞ってある (#73) ので asset:// を足す改訂が要る ②backend から bytes を IPC で読む —
確実だがエディタと参照ストックで別の command が要り、表示に使っている URL とは別経路に
なる (同じ絵を二度読む)。**返ってくるヘッダを確認したうえで一番短い道を採った** —
確認していなければ ② が正しい判断だった。

**一般化**: **ローカルのファイルでも、カスタムプロトコル越しなら CORS の規則が掛かる。**
「同じアプリの中のファイルだから素通し」は成り立たない。canvas で加工する予定のある画像は
最初から `crossorigin` を宣言しておく (表示するだけなら不要なので、表示のコードを後から
加工に流用したときに初めて出る = 発見が遅れる形)。

### 92. `v-for` の中の文字列 ref は配列になる — フォーカスが当たらず入力欄が閉じなかった

**症状**: 編集モードのファイル名入力 (作成・改名) が、クリックで開いたあと**フォーカスされず、
どこを押しても閉じない**。ユーザー報告「フォカースを抜けたらインプットを閉じるのが良い。
開きっぱなしなのは気持ち悪い」。

**機序**: 入力欄は `v-for` の内側に置いてある。Vue 3 は **`v-for` の中の文字列 ref を配列として
集める**ので、`draftInput.value` は `HTMLInputElement` ではなく `[HTMLInputElement]` だった。
`el.focus()` は `undefined is not a function` で例外になり、呼び出し側が `void focusDraft(...)`
で投げっぱなしにしていたので**未処理の rejection として消えた**。結果:
フォーカスが当たらない → **blur が一度も発火しない** → 閉じる契機が無い。

**閉じる処理は最初から書いてあった** (`@blur="commitDraft"` が確定して畳む)。壊れていたのは
その手前で、**症状は「閉じない」なのに原因は「開いていない (フォーカスが無い)」**。
`v-model` は効くので入力自体はできてしまい、手でクリックすれば blur も動く — この
「半分動く」が原因の切り分けを鈍らせる。

**処置**: 関数 ref (`:ref="bindDraft"`) で素の変数へ受ける。同時に開く入力欄は高々 1 つなので
配列を扱う必要はない。畳むときに変数も null に戻す (消えた行の要素を掴んだままにしない)。

**←2026-09-19 自動テストで固定 (spec 31 Phase A)**: `StatePanel.mount.test.ts` が新規作成・改名とも
`document.activeElement` が入力欄であることを見る。修正前の `ref="draftInput"` に戻すと落ち、未処理 rejection に
`el.focus is not a function` が出る (この節の機序そのもの)。

**一般化**: **`v-for` の内側では ref の型が静かに変わる** — TypeScript は
`ref<HTMLInputElement | null>` の宣言をそのまま信じるので**型検査を素通りする**。
`v-if` で 1 つしか出ないことが分かっていても、`v-for` の中に置いた時点で配列になる。
加えて、**`void promise` は失敗を捨てる** — 「呼びっぱなしでよい」のは失敗しても無害な時
だけで、UI の初期化のように失敗が別の症状に化ける処理では catch して見せるべきだった。

## 方法論 (2026-08-28 spec 28 — 提示層の実装バグ 6 件を 1 日で回収した形)

spec 28 (パッケージエディタ) の GUI 目視で、私の実装バグが 6 件出た。**PoC は全部 green の
まま**で、6 件のうち 5 件は**実機でしか出ない形**だった:

| 症状 | 真因 | なぜテストで出ないか |
| --- | --- | --- |
| 起動 panic (#89) | 型エイリアスの TypeId 衝突 | unit テストは Tauri builder を通らない |
| 本文がスクロールしない | `height:100%` の連鎖切れ | frontend にテストランナーが無い |
| 開いただけで ● | CodeMirror の LF 正規化 | 実ファイルが CRLF のときだけ |
| 閉じるボタン無反応 (#90) | フックが実行経路を変えた | capabilities は実行時にしか効かない |
| クロップが SecurityError (#91) | asset:// で canvas 汚染 | カスタムプロトコル越しでのみ |
| 入力欄が閉じない (#92) | `v-for` 内 ref が配列 | 型宣言をそのまま信じて素通り |

**共通の形**: どれも**「机の上では成立する」層**にある。私が組んだ盤面 (unit テスト・型・
純関数) では全部正しく、製品が実際に通る継ぎ目 (起動・WebView・OS のファイル・
カスタムプロトコル・テンプレートのコンパイル結果) でだけ破れる。
`verification_at_the_real_seam_20260822` の「接地の質は観測回数でなく観測地点で決まる」が、
**提示層では観測地点をそもそも私が持てない**という形で現れた。

**ゆえに規律は「もっとテストを書く」ではない**（書けない層の話なので）:
1. **接地の限界を毎回申告する** — 「PoC green」で止めず「機械で守れているのはここまで、
   実機で確かめてほしいのはこれ」を残す。spec 28 は Status 行に目視チェックリストを
   凍結してあり、それが 6 件を出す順路になった。
2. **症状と原因の層がずれることを前提に切り分ける** — #92 は「閉じない」の原因が
   「開いていない (フォーカスが無い)」だった。ユーザーの言葉は症状であって原因ではない。
3. **半分動く形を疑う** — #92 は `v-model` が効くので入力できてしまい、手でクリックすれば
   blur も動いた。完全に壊れているより切り分けが遅れる。

**ユーザー側の観察も記録しておく**: 6 件とも報告は一言 (「スクロールがない」「閉じるボタンが
効かなくなった」「エラーが発生しました」+ スクリーンショット) で、**全件が実在**した
(`kataribe_felt_report_diagnostic_pattern_20260709` の n+1)。体感報告は設計書レビューより
優先するチャネル、という判断は今日も正しかった。

## crates/gm_core (2026-09-01 実プレイ — 「提案者エラー: 構造化出力のパース失敗 … untagged enum OneOrMany」)

### 93. 救済の untagged enum が失敗理由を総称文言に潰していた — 自己修復が誤った指示を出し続けた

**症状**: ターンが丸ごとエラーで落ち、画面には
`data did not match any variant of untagged enum OneOrMany` と raw JSON だけが出る。
raw を読むと構文は正しく、`ops` も配列で、壊れているのは**中身**だった —
GM が `give_meat_to_momoka` / `eat_meat` という**存在しない op 名**を発明していた
(正しくは `give_item` と `remove_item`)。

**真因は三層**。表示されている文言は真因ではない。

1. **本来の失敗**: LLM が幻の op を出した。これ自体は self-repair が直すはずの正常な失敗。
2. **診断が握り潰されていた**: `StateDelta.ops` は #64 の救済で `one_or_many` を通っており、
   その中身が **untagged enum** だった。serde の untagged は全バリアント失敗時に
   **内側のエラーを捨てて**総称文言だけを返す。probe で実測:

   | 経路 | 出るメッセージ |
   |---|---|
   | `one_or_many` 経由 (当時) | `data did not match any variant of untagged enum OneOrMany` |
   | `Vec<StateOp>` 直接 | ``unknown variant `give_meat_to_momoka`, expected one of `add_item`, `remove_item`, `give_item`, … `` (全 19 個) |

   後者が**本来出るはずだった文言**で、無効な op を名指しし有効な op を全列挙している。
   しかも幻 op に限らず、**有効な op のフィールド欠落 (`itme` typo) も同じ文言に潰れていた**
   = `ops` の診断チャネルは #64 以降まるごと死んでいた。
3. **self-repair が誤誘導していた**: `turn.rs` は潰れた文言を再生成プロンプトへ載せたうえ、
   「あなたの前回の出力は **JSON として壊れていて**読めなかった」「**ops は要素が 1 つでも
   必ず配列**」と続けていた。この出力は JSON として壊れておらず ops も既に配列 =
   **LLM が正しくやっていることを指示し、真因に一言も触れない**。ゆえに同じものを出し直し、
   `max_attempts` を使い切ってハードエラーになった。

**処方**: `one_or_many` を untagged enum から手書き Visitor へ (`visit_seq` は要素の失敗を
そのまま伝播、`visit_map` が #64 の単一オブジェクト救済)。**受理する形は untagged 版と同一**
(配列 / 単一オブジェクトのみ。null・文字列・入れ子配列は従来どおり拒否 — probe で前後比較)、
**変わるのは失敗したときに何が言えるかだけ**。あわせて self-repair の文言を「理由を先頭に
立てる」形へ (「JSON として壊れて」の断定と「必ず配列」の注意書きを撤去 — 後者は受け側が
救済するのでもう要らない)。依存追加ゼロ・schema 不変 = プロンプトキャッシュの安定
プレフィックスも動かない。

**一般化 (#78 の再演)**: **緩さが安全なのは情報を捨てないときだけ。**
#78 では `parse` の lenient 二経路が救済の失敗理由を握り潰していた。今回は救済のラッパー
自体が同じことをしていた。**寛容化を入れるときは「失敗したときに何が言えるか」を
必ず前後で比較する** — 受理集合だけを見ていると、診断が死んだことに誰も気づかない
(#64 から今日まで気づかなかった)。

**残る別問題**: 幻 op の発明そのものは schema の制約デコードが効いていない側の話 (#52 と同族)。
ただし診断が戻れば self-repair が「有効な op はこの 19 個」と伝えられるので、実用上は
そこで回収されるはず。頻度は次のプレイで測る。

**PoC**: `llm_client` の `rescue_must_not_swallow_the_reason_a_delta_failed`
(幻 op の名指し + 19 個の列挙 / 救済経路でも真因 / フィールド欠落 / 受理集合の不変)。

## app/src (2026-09-01 実プレイ — 「1 ターンで 2 回ダイスを振ると 2 回目がクリックできない」)

### 94. 同じ行に積まれた 2 枚目の開帳カードが押せない — Vue が部品を使い回し状態が残った

**症状**: 1 ターンに判定が 2 件積まれると、1 個目は開帳できるが**2 個目のカードが押せず**、
入力欄は `hasUnrevealedDice` で締まったまま先へ進めない (デッドロック)。

**真因**: `DiceReveal.vue` の `state` は `idle → rolling` へ一方向に進むだけで `idle` へ戻らない。
2 件が**同じログ行**に積まれると `v-if="entry.revealed < entry.checks.length"` は真のままなので、
Vue は**同じコンポーネントインスタンスを使い回す** — props だけ 2 個目に差し替わり `state` は
`rolling` のまま。ゆえに `@click` は `start()` の先頭 `if (state.value !== "idle") return;` で
弾かれ、表示も 1 個目の出目のまま固まる。**正本も store も無実**
(`revealTargetIndex` / `revealNext` は正しく 1 個ずつ進む設計のまま)。

**なぜ今まで出なかったか**: プッシュの振り直し (spec 18 Phase B) は同じ行を再び伏せるが、
その前に一度 `revealed == length` = **v-if 偽 (unmount) を通る**ので必ず新しいインスタンスに
なる。**唯一 unmount を通らない経路が「同一行に 2 個以上」だった。**

**処方**: 呼び出し側で `:key="`${i}-${entry.revealed}`"` (3 箇所: rolls / checks / statrolls)。
**key は値でなく位置で切る** — props の watch で state を戻す案は、同じ出目が 2 回出たときに
変化を検出できない (2 個の d20 がどちらも 7、は普通に起きる)。

**一般化**: #92 と同じ **Vue のインスタンス再利用**の一族で、これで 2 件目。
「`v-if` が真のまま props だけ替わる」形は、**コンポーネントが内部状態を持ち、かつその状態が
props に対して一方向**のときに必ず壊れる。書く側の規律は「内部状態を持つ提示部品は、
何の 1 個を表しているかで key を切る」。

**接地の限界**: この修正に自動テストは付いていない。frontend の vitest (2026-08-29 新設) は
DOM を持たず (`@vue/test-utils` / `happy-dom` 未導入)、**コンポーネントのマウントを伴う
再利用挙動は現状テストできない**。Vue インスタンス再利用のバグはこれで 2 件目なので、
マウント用ハーネスの導入は起票の価値がある (未決)。

**←2026-09-19 解消 (spec 31 Phase A)**: `ConversationLog.mount.test.ts` が判定 2 件の行で 2 枚目が開くことを
見る (同じ出目 2 回の場合も)。`:key` を消すと `revealed` が 1 のまま止まって落ちる。

## crates/gm_core (2026-09-03 実プレイ — 「焼き魚を持っているのに eat_fish が 4 回却下された」)

### 95. 自壊する束 — 先行 op が自分の gate を壊しても、却下理由は時点のずれを言わなかった

**症状**: 所持品に「焼き魚」があるのに `eat_fish` (requires: player が焼き魚を所持) が
`max_attempts` の 4 回とも却下され、ターンが落ちた。合計所持数がちょうど 11 個になった直後
だったので、ユーザーには「正本は 10 個までしか認識しない」に見えた (孤島のサラリーマン
サバイバル、turn 193、砂浜)。

**上限説は棄却**: inventory は `BTreeSet` で個数を見る箇所は engine/prompt/GUI のどこにも無い。
使い捨て probe で 15 個の add_item が全件受理、実セーブの経緯を逆再生すると turn 123〜127 で
合計 11 個が受理されている。

**真因は自壊する束**: 実セーブに対して候補デルタを裁定し直すと、却下されるのは
**`remove_item 焼き魚` を `attempt_challenge eat_fish` より前に並べた形だけ**。spec 09 の逐次
射影で先行 op が魚を消し、`requires` が射影の中で偽になる。GM は「食べる = 手放す」の意味論で
`remove_item` を自分で書き足していた (challenge の `on_success` が既に remove する = 帰結の
二重書き)。

**握り潰していたのは理由の文面**: 却下理由は「必要: player が焼き魚を所持」としか言わず、
**画面でも state_brief でも持っている**ので、LLM には矛盾にしか見えない。壊した犯人 (自分の
先行 op) を名指ししないので、同じ形を 4 回繰り返した。**#50 の「画面は true なのに『true が
必要』で却下」の item 版** — あちらは専権フラグの backstop で真因が名指しされる形に変えたが、
gate 未達 5 種 (item/flag/move/challenge/contest) には同じ穴が残っていた。

**処方 (engine + reason 層のみ・prompt 不変 = キャッシュ無風)**: gate 未達系の 5 変種に
`broken_by: Option<StateOp>` を足し、`validate_ops` が「その gate はターン開始時の state では
真か」を見て、真なら射影に載せた op 列を開始時から再生して**最初に偽へ落とした op** を載せる。
attempt_challenge の共通効果が壊した場合の責めは attempt_challenge 自身。文面は
「ただし、この条件はターン開始時には満たされていた。この ops の先行 op〔op: remove_item,
item: 焼き魚〕がそれを壊している。その op を消すか、順序を入れ替えれば通る」— #42 の
「何がダメかでなく何をすれば通るか」の規律。最初から未達なら従来文面のまま。
PoC: `self_broken_premise_names_the_earlier_op` (ChallengeLocked と MoveGateUnmet の両方で
名指し / 最初から未達は名指し無し / 順序を入れ替えれば受理)。

**一般化**: **逐次射影は「裁定の時点」を op ごとにずらす。ずらした時点で評価した却下理由は、
プレイヤーと LLM が見ている時点 (ターン開始) の事実と食い違いうる**。射影裁定を持つ以上、
gate 未達の理由は「どの時点の評価か」と「その時点まで誰が状態を動かしたか」を必ず載せる。
これは項目を数えるより先に「却下されたデルタの形」を再現する方が早い類型でもあった —
上限説の検証 (probe) は 5 分で棄却でき、真因は候補デルタ 8 形の裁定で 1 発だった。

**接地の限界**: ユーザーの画面に出た却下文言そのものは確認していない (autosave は却下ターンを
記録しない)。「remove_item 先置き」は、実セーブに対して却下される唯一の自然な形として同定
したもので、GM の実際の ops を読んだわけではない。

**追補 (2026-09-07、隣の穴 = ユーザー指示)**: 同じ「食べる = 手放す」の意味論で、**NPC が持つ物**を
主人公が `remove_item` で使おうとする形が残っていた。`remove_item` は主人公専用なので
`ItemNotHeld` で却下されるが、旧文面は「'焼き魚' を所持していないので手放せない」だけで
**誰が持っているか**を言わず、state_brief には `moka: 焼き魚` と出ているので LLM には矛盾に
見える (#95 と同じ「画面と却下理由が食い違う」形、時点のずれでなく主体のずれ)。多人数 (spec 23)
の `party_note` には「消費 = give_item で仲間から主人公へ渡し remove_item」の idiom が
あったが**単騎の GM_SYSTEM には無かった**。二層で塞いだ: ①`ItemNotHeld` に `entity` と
`held_by` (射影時点の持ち主) を足し、文面が「give_item (from: moka, to: player) を先に並べてから
remove_item」を名指す (#42 の規律・serde default で旧形式も読める) ②GM_SYSTEM に「add_item /
remove_item は主人公の手元にしか効かない。NPC の物は give_item で戻してから remove_item、
NPC に拾わせるなら add_item → give_item」。戻す手を先に並べれば spec 09 の逐次射影で同一ターン
受理 (PoC で固定)。**実機 Green (2026-09-07 ユーザー実測 n=1)**: モモカに焼き肉を持たせ「モモカの持つ焼き肉を二人で
食べる」→ 二人で食べられた。却下された試行はゼロ = **一発受理 = GM_SYSTEM の接地が効いた** (reason 層の新文面は
この周では発火していない)。モデルは Meta muse-spark 1.3 系で、ツール実行の失敗が元々少ない側
なので、弱いモデルで reason 層が self-repair を一発で通すかは未測定。モデル差の吸収は今はしない
(ユーザー決定)。

## crates/harness (2026-09-03 実プレイ — 「画像生成のスタイル指定が、使っているうちに『画像に送るプロンプト』に二重で出る」)

### 96. 挿絵のスタイルがプロンプト書きに写されて二重になる — 写しは verbatim ではない

**症状**: 設定のスタイル指定 (タグ列 `Photograph, looking away, full body, …`) が、プロンプト工房の
最終送信文字列の先頭に 2 回続けて現れる。毎回ではない。

**設定は無実**: 設定ミラー (`app_data/settings.json`) の `kataribe.imageGen.userPrefix` は 1 回分。
`prompt_override` の経路もスタイルを前置きしない (verbatim)。

**真因は合成**: 最終プロンプト = スタイル原文 + プロンプト書きの出力 (spec 27 B-1)。プロンプト書きには
素材節で「この文字列は先頭に前置きされるので重複して書くな」と渡しているが、**規律だけで機械の守りが
無かった**。タグ列のスタイルを「画風のタグ」として出力の先頭へ写す個体差が確率的に出て、合成が
`スタイル, スタイル, 本文` を作る。

**処方**: `compose_image_prompt` に `strip_leading_style_echo` — 出力の先頭がスタイル原文と
(空白・大小文字・末尾区切りを無視し非空白文字の列で) 一致すれば、写しと直後の区切りを落として繋ぐ。
語の途中では切らない (`photo` は `photograph` を剥がさない)。override は不変。PoC
`compose_strips_a_leading_echo_of_the_style` (Red は報告そのものの二重文字列を再現)。

**一般化**: LLM に「書くな」と渡した規律は、書かれたときの受け皿が無ければ守られない (#93 の
「緩さが安全なのは情報を捨てないときだけ」の裏面 = **厳しさが効くのは機械が受け止めるときだけ**)。
「見せない (prompt)」と「通さない (機械)」の二層は閉世界の防衛線 (#50) と同じ形で、提示層の
文字列合成にも要る。

**同日追補 — 写しは verbatim ではない (ユーザー実データ)**: 実際の二重文字列は
`Photograph, looking away,  hyper-rea, full body, Photograph, looking away, hyper-real, full body, …` —
プロンプト書きは**スタイルの誤字 (`hyper-rea`) を直して (`hyper-real`) 写す**。最初に入れた
「空白と大小文字を無視した文字列一致」ではこの 1 文字で外れて剥がれない (ユーザーは「空白が
2 つだと一致しない」と読んだが、空白は最初から無視していて、外していたのは誤字修正の側)。
一致を**タグ単位** (`,` `、` `.` `。` `;` 改行で区切る) にし、各タグは正規化のうえ 5 文字以上で
編集距離 `1 + 長さ/10` を許す (短いタグは完全一致のみ = `cat`/`car` を同一視しない)。
PoC `compose_strips_echo_even_when_the_writer_fixed_a_typo` は実データそのものを Red にした。
一般化: **LLM の「写し」は正規化を伴う** — 大小文字・空白・誤字・句読点を揃えてくる。写しを検出
する機械は、完全一致でなく「人が同じと読む」粒度で比べる。

**接地の限界**: 「先頭に 2 回続く」形はユーザー実データで確認済み。編集距離の閾値 (5 文字以上で
1 + 長さ/10) は実データ 1 件に合わせた値で、誤字が 2 箇所以上あるタグは剥がれない。
**実機 (2026-09-03 ユーザー実測)**: 今日の main を `bun run tauri dev` で起動して再生成 → 二重なし。ただし n=1 で
写しが出たかは不明 (「写しが出ても落ちる」と「今回は写さなかった」を区別できない)。実データを固定した PoC が
主根拠で、実機は「壊していない」側の確認。


## app/src-tauri (2026-09-04 実機 — 「編集モードでメディアの削除ボタンを押しても画面が変わらない」)

### 97. メディアを消しても一覧が更新されない — 削除 command の返りに media が無かった

**症状**: 編集モードのメディア面 (images/ audios/ の一覧) で ✕ を押すと、確認ダイアログは出て
ファイルも実際に消えるのに、一覧からは消えない。ユーザーには「無反応」に見えた。

**真因は返りの形 (spec 28 追補、2026-08-28 に削除をメディアへ広げた時の取りこぼし)**: 削除
command は**作成と同じ返り** (`files` = YAML の一覧だけ) を使い回していた。frontend は返りを
そのまま state に写す設計 (1 往復で UI が揃う流儀) なので、`media` 側の一覧は誰も更新せず
古いまま残った。YAML の削除は `files` が更新されるので正しく動き、**メディアだけが沈黙した**。
リネームは同じ日に「files と media を両方返す」と書いてあった — 削除だけが片側だった。

**処方**: 削除の返りをリネームと同じ `EditorListsView` (files + media) へ。command の本体を
`delete_editor_file_view` に切り出し、返りの JSON に `media` が載り消したファイルが両方の
一覧から消えていることを PoC で固定 (Red = `media` キー自体が無い)。frontend は両方を写す。

**一般化**: **「1 往復で更新後の一覧を返す」流儀は、その command が効く範囲の一覧を全部
返して初めて閉じる。** 経路を広げた (削除がメディアにも効くようにした) ときは、返りの形も
同じ幅に広げたかを数える — 効く範囲が広がったのに返りが元のままだと、広げた側だけが
「実行はされるが画面に出ない」形で沈黙する (エラーもログも出ない = 2026-08-31 の
`dropVolatileImage` と同じ「追加で落ちる」類型)。

**接地の限界**: 実機の目視は未実施 (ユーザー実測待ち)。同じ報告に「参照画像のダイアログも
同様」とあったが、こちらは読んだ限り削除 → 更新後の一覧 + `refStockRev` 繰り上げ → 再描画の
経路が揃っており、一覧と削除が同じフォルダを見ることも確認した。机上で再現できないので
**推測修正は入れていない** (どの表示が古いまま残るかの実測が要る)。
**→ 同日決着**: ユーザーの続報「表示されるまで時間差がある。開いてから読み込む形だと思う」で、
削除の不具合でなく**初回表示の描き順**だった。一覧が届く前に store の `refStock` が null のまま
既定の 3 枠を空で描く = 「参照が無い」という嘘の状態を一瞬見せる。一覧が届くまで読み込み中の
1 行にした (失敗時は失敗と出す)。中身の読み込み量は実フォルダ合計 2.7MB で ms 単位ゆえ真因ではない。

## crates/harness + app (2026-09-06 実プレイ — 「エピローグが生成されない。前はそんなことなかった」)

### 98. エピローグのタイムアウトだけが取り残され、失敗も沈黙していた

**症状**: goal に到達しても結末文とバナーだけで幕が下り、エピローグが出ない。エラーもトーストも
出ない。実機目視 3 点 (メディア削除・参照パネル・ウィザード) は全部 OK だった同じ日の報告。

**真因は 2 層**:
1. **30 秒の固定タイムアウトに遅いモデルが間に合っていなかった**。`generate_epilogue` は GM の
   client で素の生成を `EPILOGUE_TIMEOUT_SECS` = 30 秒で切る。live 実測 (`tests/live_epilogue.rs`、
   Meta muse-spark-1.3・908 字の素材・各 3 回) は **24〜51 秒でばらつき**、実プレイの素材量
   (あらすじ 2000 + 経緯 2400 字) ならさらに遅い。30 秒は起草時 (2026-07-14) の Summarizer 15 秒を
   基準に「見せ場だから長め」と決めた値で、その Summarizer 側は 08-26 に 60 秒・09-01 に UI から
   600 秒まで選べるようにしたのに、**ここだけ取り残されていた**。「前はそんなことなかった」は
   GM が Gemini / Claude (速い) から muse-spark へ替わったことで説明がつく。
2. **失敗が沈黙していた**。Err は `eprintln` のみで、リリースビルド (コンソール無し) では何も出ない。
   あらすじには `synopsis-failed` のトーストが在り (2026-07-18)、エピローグには対応物が無かった。
   「生成されない」と「失敗した」の区別がユーザー側に無い形。

**私の最初の見立ては半分外れた**: `.env` に Gemini 検証の `LLM_EFFORT=high` が残っていたので
「effort で思考が長くなり 30 秒を越える」と 1 回目の実測 (high 51 秒 / なし 28 秒) から断定した。
3 回ずつ測ると high 51.2/31.8/28.4・なし 28.3/24.4/47.8 で**差は無く、モデルの素の遅さとばらつき
が原因**だった (2026-08-21 の「n の不足でなく形の問題」と違い、こちらは素朴に n=1 の断定)。
処方は変わらない (どちらでも 30 秒は足りない) が、**支持する結果が出た直後に n を積む**規律を
また踏んだ。

**処方**:
- `EPILOGUE_TIMEOUT_SECS` 30 → **120** (= `request_timeout` の既定と同値、それ以上は API 側が先に
  切る) + `epilogue_timeout_secs()` = 既定と **あらすじの待ち時間設定** (`SUMMARY_LLM_TIMEOUT_SECS`、
  設定 UI の select) の大きい方。専用の env は増やさない — 答えは同じ「どれだけ待てるか」で、
  ユーザーが遅いモデルに 300 秒を選んだなら終幕をそれより短く切る理由が無い。終幕は**次のターンを
  止めない**ので、待ち時間の代償が最も小さい場所。実経路は 28 秒で通過 (live)。
- app: Err で `epilogue-failed` イベント → トースト「エピローグの生成に失敗しました（結末文で幕）:
  {理由}」(ja/en、`synopsis-failed` 同型)。
- **配線の固定**: backend が `.emit("…")` で出すゲームイベント名は frontend の中継表 `GAME_EVENTS`
  (transport.ts) に載っていなければ `LocalTransport.onEvent` が購読せずホストもゲストへ中継しない =
  **emit しても誰にも届かずエラーも出ない**。app backend のテストが両ファイルの本文から名前を
  機械抽出して ⊆ を固定 (`every_emitted_game_event_is_forwarded_by_the_frontend_transport`、
  Red = `epilogue-failed` が表に無い → frontend を足して Green)。手で写した一覧は写し漏れの側に
  穴を開けるので、抽出は本文から。**抽出器の自己検査**も入れた (既知の名前 1 つが拾えていること =
  0 件で緑になる形を許さない。初回は自分の doc comment の `.emit("...")` を拾って `...` で落ちた =
  抽出器は n=1 の実出力で確かめてから固定する、09-04 の教訓の再演)。

**一般化**:
- **同じ役割の定数が複数在るなら、片方を動かしたとき他方も数える**。Summarizer の 15→60 (08-26)
  と UI 化 (09-01) は「遅いモデルに固定秒数が短すぎる」という同じ診断から出たのに、同じ診断が
  当てはまるエピローグの 30 秒には触れなかった。定数を上げる commit で `grep TIMEOUT_SECS` を
  一度回せば済んだ (掟の「撤去したら grep」の**変更**版)。
- **失敗経路の可視化は経路ごとに数える**。あらすじにトーストを付けた日 (07-18) に「eprintln だけ
  の失敗経路は他に無いか」を grep していれば、エピローグは同日に塞げた。`eprintln!("[警告]`
  で grep すると残りが見える (今日は数えていない = 次の候補)。

**接地の限界**: live は Meta 1 モデル・素材 908 字・n=3 で、実プレイ相当の素材量 (4400 字超) では
測っていない。**→ 同日ユーザー実プレイで Green** (エピローグが生成された = 実プレイの素材量でも
120 秒に収まった。n=1)。トースト表示 (失敗側) は実機では未観測 — 失敗が起きていないので正しい。
足りない環境が出たら設定 UI の select を上げる道が既に在る。

**→ 同日の棚卸し (ユーザー指示「沈黙する失敗の棚卸しに着手」)**: 一般化の 2 点目を実行した。
`eprintln!` は app backend に 21 箇所、うち 8 は live テストの出力・1 は seed の情報行・残り 12 が
失敗経路。frontend の空 catch は約 45 箇所あるが全部「Tauri 外 / 壊れた localStorage / placeholder
が空になるだけ / 補助経路 (編集モードの層 2 診断・補完)」で、ユーザーに見えるべき失敗を隠している
ものは無かった。backend 12 箇所の分類:
- **直した 3 類型 (どれも「動くが期待した効果が出ない」形で沈黙していた)**: ①**オートセーブ失敗
  ×4** (受理ターン / 決断 / 対決ラウンド / 既成事実編集) — 進めたつもりの進行が次回起動で消える =
  spec 07 が守るはずのものを静かに失う。3 箇所に複製されていた 9 行のブロックと `facts_autosave`
  を 1 つの helper `autosave(app, sess)` に集約し `autosave-failed` → トースト (配線テストが
  Red→Green で frontend を強制した = 上の機構がそのまま効いた) ②**出所メタが書けない / tree_hash
  が計算できない** (取得時 2 経路 + 更新時 1 経路) — パッケージは使えるが「更新あり」が永久に来ない。
  `InstalledPackage.warning` / `UpdateResult.warning` に載せて frontend がトースト (更新は完了
  トーストと同じ行に併記 = トーストは 1 枚) ③**参照画像の合計上限での切り捨て** — 参照ストックの
  一覧は 1 枚ごとの省略理由しか出せず、合計 12MB での後ろからの切り捨ては生成時にしか決まらない
  ので「参照が効かない」(#83 と同じ症状) としか見えなかった。`GeneratedImageView.dropped_refs`
  → トースト。
- **据え置いた 4 箇所 (理由つき)**: `settings_store` の壊れた settings.json を無視 (起動時・復元を
  諦める側に倒す安全な既定で、鳴らす先の UI がまだ無い) / `rename` の WebView 設定引き継ぎ失敗
  (旧インストール限定の一度きり・app_data 側の告知は理由を載せている) / `allow_directory` の失敗
  ×2 (asset scope。背景が出ないだけで稀・鳴らしても対処が無い) / 一時ファイルの `remove_file`
  群 (後始末の失敗は次回起動の `cleanup_leftovers` が拾う)。
- **数え方**: `grep -n 'eprintln!' app/src-tauri/src/*.rs` と `grep -rn 'catch\s*{\s*$' app/src`。
  前者は失敗経路の一覧、後者は意図的な握り潰しの一覧で、**両方を「誰が困るか」で読む**
  (ユーザーが気づけないまま損をする → 見せる / 気づいても対処が無い・既定に倒れるだけ → 据え置き)。
  PoC: app +1 (返り 3 種に警告の欄が常に載る) + 配線テストの Red→Green。

## crates/llm_client (2026-09-06 spec 29 Phase E — Gemini だけが AI 編集で 2 度落ちた)

### 99. Gemini の wire の癖 2 つ — additionalProperties の 400 と thoughtSignature の要求

**症状**: `play edit` の 3 モデル実測で、Meta と Grok は通るのに Gemini 3.8 flash だけが 400 で即死。
直して回し直すと、また別の 400 で 5 秒後に死んだ。

**真因 2 つ (どちらも wire の癖で、Phase A の PoC は wire の**形**しか固定していなかった)**:
1. 道具の JSON Schema に書いた `additionalProperties: false` を Gemini の functionDeclarations が
   知らず `Unknown name` で拒む (5 本全部)。emit_delta の schema (schemars 生成) には無いキーなので
   今まで踏まなかった。#52 (oneOf を黙って落とす) と同じ「Gemini は JSON Schema の部分集合」族だが、
   こちらは**黙らず名指しで拒む**側。`adapt_schema` が入れ子まで剥がす。
2. Gemini 3 は functionCall を履歴として再送するとき、応答の part に付いていた `thoughtSignature` を
   **同じ part に返す**ことを要求する (欠くと 400 `Function call is missing a thought_signature`)。
   Phase A で Fuseforks の adapter を写経したとき、`thought_signature` の保持と echo を「Kataribe では
   使っていない」として落とした — **写経元が実測で足した分岐を、使っていないという理由で落とすと、
   その機能を初めて使う日に同じ穴を踏む**。`ToolCall.thought_signature` を足し、decode で拾い
   encode で返す (他 adapter は None・serde skip)。

**処方の位置**: どちらも adapter の中 (llm_client) で、編集ループにも道具にも触れていない。
PoC 2 本 (schema から剥がれる / 署名が応答→履歴で同じ part に戻る)。

**一般化**: **adapter の PoC は「wire の形」と「相手が受理する形」の 2 段で、前者だけでは相手の
癖は捕まらない。** 相手の癖は live でしか出ないので、新しい adapter 経路を初めて使う機能には
必ず 1 本の live を付ける (Phase A の golden は「壊していない」の証明であって「通る」の証明ではない)。
写経元に在って落とした分岐は、落とした理由 (「使っていない」) ごと doc に残しておくと、初めて使う
日に探せる。

**接地の限界**: gemini-3.8-flash・n=1。他の Gemini 世代で `thoughtSignature` が必須かは未測
(無い応答には出さない形にしてあるので、要求しない世代では無害)。

## crates/harness (2026-09-06 spec 29 Phase E — Grok が同じ失敗を 2 度繰り返して止まった)

### 100. Grok が長い複数行のリテラルをアンカーにして、同じ失敗を繰り返して止まった

**症状**: scenario に challenge を足す依頼で、Grok の `sd preview` が ✗ → 同じ引数で ✗ → 反復検知
(道具・引数・結果が同一) で `Repeat` 停止。進行ログには ✗ しか無く、**何に一致しなかったのかが
CLI からも GUI からも読めなかった**。

**真因**: pattern に既存 challenge の**長い複数行リテラル** (`  seal_ritual:\n    resolution: …`) を
使い、空白か改行の違いで一致しなかった。Meta は `(?m)^goals:$` のような短い一意行をアンカーにして
通っていた = 道具の使い方の癖がモデルで割れる。

**処方**: ①進行ログの ✗ に**失敗理由の先頭行**を添える (道具の返りは会話に積まれるが、人の見る
ログには出ていなかった = 沈黙の一種) ②system に「追加は短い一意な 1 行をアンカーに」を足す。
再実測で 10 周・exit 0。途中で `goals:` を重複させたが、apply の診断 (parse エラー) が拾って自分で
直した。

**一般化**: **モデルが道具を誤用する形は、道具の返りに理由が書いてあっても、人の見る進行ログに
出ていなければ診断できない。** 失敗の理由は会話 (モデル向け) と進行ログ (人向け) の両方に出す。

## crates/harness (2026-09-06 v0.6.3 の CI — Windows だけ `assembled_site_spec_is_fresh` が落ちた)

### 101. Windows の CI だけ鮮度テストが落ちた — CRLF の checkout と生成物の比較

**症状**: 手元 (LF checkout) と Linux / macOS の CI は緑、Windows の runner だけ「docs/package_spec.md が
古い」で落ちた。タグは打たれ、draft には mac / Linux の 5 アセットだけが載った。

**真因**: GitHub の Windows runner は `core.autocrlf` で **CRLF に checkout** する。`include_str!` で
焼いた断片は CRLF になる一方、型から生成する Gate / op の表は `
` で書くので、連結結果が
CRLF と LF の混在になり、CRLF で checkout された `docs/package_spec.md` と一致しなかった。
**「連結の写しが古い」を検出する網が、改行コードの違いを「古い」と誤認した。**

**処方**: `expand()` が入力を LF に揃える (出力は常に LF) + 鮮度テストがディスクの本文も LF に
揃えてから比べる。手元で docs を CRLF に変換して**修正前 Red・修正後 Green** を確認してから
コミット (CI の条件は手元で再現できる)。

**一般化**: **バイト同一性を主張するテストは、改行コードを主張に含めるか除くかを先に決める。**
含めるなら `.gitattributes` で checkout の形を固定し、除くなら比較の前に揃える。どちらもしないと、
「手元で緑・CI で赤」が OS ごとに割れる (Windows だけ落ちる形で出る)。golden (llm_client) が
落ちなかったのは JSON が 1 行で改行を含まないから = 偶然であって設計ではない。

## app/src (2026-09-13 実機 — 「編集モードの補完で日本語を先読み変換すると前半＋前半後半と二重になる」)

### 102. IME の確定で補完が前半を残したまま全文を挿す — 語の切り出しと validFor の文字集合が別々だった

**症状**: エディタで値欄 (`item:` / `to:` / `key:` などの id) に日本語を打ち、IME で変換を確定して
補完候補を選ぶと、確定した「前半」が残ったまま候補の全文「前半後半」が後ろへ挿さり
「前半前半後半」になる。ASCII の id では起きない。

**真因は二つの継ぎ目**: ①`@codemirror/autocomplete` は **IME の変換が確定した瞬間に補完ソースを
再実行する** (`compositionend` で `startCompletionEffect`。変換中に本文が動いてカーソルも
移ったときだけ)。②`makeCompletionSource` が「打ちかけの語」を **ASCII 識別子の正規表現**
(`[A-Za-z_][A-Za-z0-9_]*$`) で切っていたので、再実行の位置 (「前半」の直後) では語が空になり
`from = pos` に落ちる。`validFor` は `[^\s:,{}[\]]*` で日本語を通す形だったので、**`from` と
`validFor` の文字集合が別々**で、再実行のたびに置換範囲だけがずれた。値欄を開く契機が「`: ` の
直後」だった (2026-08-28) ので、ASCII の id と `: ` 直後から打ち始めた日本語では `from` が
たまたま正しく、**再実行で `from` を取り直す経路** = IME 確定のときだけ露見した。

**処方**: 打ちかけの語と `validFor` を**同じ定数**から作る (`KEY_WORD`/`KEY_VALID` と
`VALUE_WORD`/`VALUE_VALID`)。値欄は `validFor` と同じ文字集合で切り、引用符は語に含めない
(`"焼き` で開き引用符ごと置換すると候補の前から引用符が消える)。キー欄は型由来で ASCII のまま。
PoC: `makeCompletionSource` を `CompletionContext` + `EditorState` で直接呼ぶ frontend vitest
3 本 (日本語の打ちかけ = Red / ASCII の対照群 / 引用符)。**IME そのものはテストで再現できない**
(DOM も composition イベントも無い) が、ライブラリが再実行することは dist の実読で確定しており、
再実行後のソースの返りは純粋関数なので、そこを固定すれば十分。

**一般化**: **「結果を使い回してよい範囲」と「置換の起点」は同じ文字集合で持つ。** 別々に
持つと、範囲の内側にいる限り古い `from` が生き、範囲を出て取り直した瞬間に `from` が動く —
壊れるのは「取り直す契機」を持つ入力 (IME・貼り付け・アンドゥ) だけなので、ASCII で打つ
作者のテストでは一度も出ない。日本語の id を書く盤面は同梱 content にもあるが (焼き魚・好感度)、
私自身が補完を IME で使う経路を一度も通していなかった = 提示層はユーザーが検出器になる
(2026-08-28 の観察) の n+1。

## app/src (2026-09-13 実機 — 「保存 + 登録モデルの更新を押すと単価が消える」)

### 103. 「保存 + 登録モデルを更新」で単価が消える — 同期が更新前の値でフォームを上書きした

**症状**: spec 30 Phase C の単価 3 欄を打って「保存 + 登録モデルを更新」を押すと、登録に単価が
残らず、フォームも空に戻る。エラーは出ない。

**真因**: `saveLlmAndProfile` は **先に `.env` を書く `saveLlm()` を呼び**、成功してから登録を
書き換える (失敗した値を「登録済み」にしない順序)。その `saveLlm()` の末尾にある
`syncSelectionToConfig()` (= 現在の `.env` と一致する登録を選択状態にする同期) が、Phase C で
**単価のフォームも登録の値から引き直す**ようになっていた。同期が走る時点の登録は**まだ更新前**
(初回は単価なし) なので、打ったばかりの 3 欄が空で上書きされ、その直後の更新処理が**空になった
フォーム**を読んで `pricing: undefined` を書いた。

**処方**: ①単価は `.env` を書く**前**にフォームから取り出す ②同期は**選択が別の登録へ移った
ときだけ**フォームに触る (同じ登録のまま通る経路では触らない) ③3 欄揃わず保存しなかったときは
状態行で告げる (部分見積もりを作らない規則を黙って適用しない)。frontend のみ。

**一般化**: **「保存する → 現在値から表示を同期し直す」の順で組んだ保存経路に、あとから
「表示だけに在る入力」を足すと、同期が未保存の入力を消す。** 同期は「何が変わったか」を見て
差分だけ触るか、保存する値を同期の前に取り出す。マウントテストが無い提示層なので (2026-09-01 の
未決) 検出はユーザー実機だった。

**←2026-09-19 自動テストで固定 (spec 31 Phase B)**: `SettingsDialog.mount.test.ts` が AI モデルタブを立て、
単価 3 欄とコンテキスト長を打って「保存 + 登録モデルを更新」を押したあと、入力欄の値と localStorage の登録の
両方を読む。修正前 (61513cd^) の形に戻すとフォーム `'' ≠ '3'` で落ちる。

## app/src (2026-09-14 実機 — 「思考の長さや出力上限を書き換えて『保存 + 登録モデルを更新』を押すと価格とコンテキスト長が消える」)

**症状**: 登録モデルの思考の深さ (effort) や出力上限を変えて「保存 + 登録モデルを更新」を押すと、
単価 3 欄とコンテキスト長のフォームが空になる。エラーは出ない。#103 を直した翌日に同じ操作系で出た。

**真因**: #103 の処方②「同期は選択が別の登録へ移ったときだけフォームに触る」の実装が
`changed = (hit?.id ?? "") !== selectedId` で、**「どの登録にも一致しない」も『移った』に数えていた**。
effort / max_tokens は `profileMatchesConfig` の突き合わせ対象 (2026-09-10) なので、それを変えて
.env を書いた瞬間、登録はまだ古い値を持ち、一致が外れる → hit なし → changed → フォームを空の値で
上書き。登録簿には `saveLlmAndProfile` が先に取り出した値が書かれるので**その回は残る**が、画面は
空のまま = 次にもう一度更新すると本当に消える。#103 の Red は「単価だけ打った」形 (= 一致が外れない)
だったので、この経路はテストの射程外だった。

**処方**: ①判定を純関数 `selectionAfterSave` (`app/src/aiProfiles.ts`) へ出し、フォームを差し替えるのは
**別の登録に一致したときだけ** (一致なしは差し替えの理由にしない) ②「保存 + 更新」は `saveLlm(false)`
で同期そのものを飛ばす (書き換える前の登録簿で同期すると、偶然一致した**別の**登録へ選択が飛ぶ)。
vitest +4、Red は報告の形 (effort だけ変えた config) で `fill` が null にならないことを確認。
**副産物**: `saveLlm` に引数を足したら `@click="saveLlm"` がクリックイベントを `sync` に渡していた
(オブジェクトは truthy なので動いてはいた) — vue-tsc が拾った。テンプレートは `saveLlm()` と明示する。

**一般化**: **「変わったか」を「一致するか」で判定すると、いま自分が書き換えている最中の対象は必ず
一致しなくなる。** 差し替えの条件は「別の何かに一致した」の肯定形で書く。**直した不具合の Red は
実際に報告された操作だけでなく、同じ判定を通る隣の操作 (今回は突き合わせ欄の変更) も含める。**

**←2026-09-19 自動テストで固定 (spec 31 Phase B)**: 同じテストの 2 本目が思考の深さを high にしてから押す。
61513cd の形に戻すと**この 1 本だけが、フォームで落ちて登録簿は通る** = 報告の「登録簿には残るのに画面が空」を
そのまま再現した。純関数の vitest では画面の入力欄までは見えていなかった。

## app/src (2026-09-14 ユーザー要望 — 「メディアのファイルリストでダブルクリックでファイル名編集ができるようにして欲しい」)

**症状**: 編集モードのメディア一覧で、ファイル名をダブルクリックしても名前の入力欄にならない。
画像は全画面プレビューが開いて閉じるだけ、音声は鳴って止まるだけ。エラーは出ない。

**真因**: **ダブルクリックは 2026-08-28 から配線済みだった** (`@dblclick.prevent="startRename"`)。
届いていなかったのは、同じ要素の `@click` が**即座に**プレビューを開いていたから — 画像は 1 回目の
クリックで全画面の幕 (`fixed` の拡大表示) が被さり、2 回目のクリックがその幕に当たって幕を閉じ、
`dblclick` は名前のボタンでなく幕で起きる。音声は 1 回目で再生・2 回目で停止し、`dblclick` 自体は
届くが体感は「押しても何も変わらない」。テキストファイルの行はクリックが「開く」だけで幕を出さない
ので、同じ配線でも改名が効いていた = **同じ流儀を写したつもりの二つの一覧で、クリックの副作用の
大きさだけが違った**。

**処方**: 名前のクリックを 300ms 遅らせ、`dblclick` (と `event.detail > 1`) で取り消す。サムネイルの
クリックは改名の入口ではないので即時のまま。あわせて、要望の後半 (改名したら参照している YAML も
変わる) を `editor::rewrite_asset_references` で入れた (詳細は CLAUDE.md spec 28 リネーム追補 /
data_contract `package_editor.rename`)。

**一般化**: **`click` と `dblclick` を同じ要素に置くとき、`click` の副作用が画面を覆う (モーダル・
全画面・フォーカス移動) なら、`dblclick` は構造的に届かない。** 配線があることは届くことを意味しない
— 検証は「ハンドラが書いてあるか」でなく「2 回目のクリックがどの要素に落ちるか」で見る。
マウントテストの無い提示層なので (2026-09-01 の未決) 検出はユーザー実機だった。

**←2026-09-19 半分だけ自動テストで固定 (spec 31 Phase A)**: `StatePanel.mount.test.ts` が「300ms 経つまで
プレビューは開かない」「間の dblclick で改名になり開かない」を偽のタイマーで見る (即時プレビューに戻すと落ちる)。
**幕が 2 回目を奪う様子そのものは測れない** — happy-dom は hit-testing をしないので、固定したのは取り消しの機構だけ。

## crates/llm_client (2026-09-21 spec 32 — live が「私が質問文から一文落としたこと」を捕まえた)

### 104. 判断モデルへの質問文は prompt と同じ接地の文言 — 一文の増減で確度が 0.36 動く

**観察**: Jev (spec 32) の live テストを書いたら `absent_speaker` が **0.51** で落ちた。
同じ盤面・同じ語りを PowerShell の使い捨てスクリプトで測ったときは **0.93〜0.95** だった。

**真因**: 私が Rust 側へ書き写すとき、質問文から
**「話題に出るだけ・名前が出るだけで台詞を話していない人物は数えない。」の一文を落としていた**。
その一文を戻すだけで **0.51 → 0.87**。state も語りも criteria も変えていない。

**一般化**: 判断専用モデル (Choice / Score / Noul しか返さない類) の質問文は、
**GM_SYSTEM と同型の「接地の文言」**であって設定値ではない。
- 精度はモデルの性能でなく**問い方**で決まる区間がある (この一文の有無で 0.36)
- しかも**失敗が静か** — 質問は通り、答えも返り、値が少し低いだけなので、
  実データと突き合わせない限り劣化に気づけない
- ゆえに**文言は PoC で固定し、変更したら実データで再測定する**。
  Lorekeel が `gm_system_demands_...` で prompt の文言を固定しているのと同じ規律を、
  ここにも当てる (`question_text_is_pinned_to_the_measured_wording`)。

**独立観察 (n=2)**: 同日に X で流れた第三者の実測 (経費申請 20 件を Jev に検査させた) も
「まとめて聞くと正解率 6 割、質問を分けたら 95%」と報告していた。問い方の設計が精度を支配する、
という同じ現象を別ドメインで観測している。

**この罠を捕まえたのは live テスト**で、単体テストは wire の形しか固定していないので素通りした。
2026-09-06 に spec 29 で立てた規律 (#99 / #100 — **新しい経路を初めて使う機能には live を 1 本**)
がそのまま効いた実例。live を書かなければ、劣化した質問文が Phase A の観測データを汚したまま
「Jev の精度はこの程度」と誤った結論を出していた。

**副次 (同日、小)**: frontend の mount テストで私の期待が外れた — backend (`run_consistency_check`)
が既にスコア降順で渡すのに、テストの入力を昇順で組んで「frontend が並べ替える」ことを期待した。
**frontend は並べ替えない**のが正しい (並べ方を決める場所が 2 つあると必ずずれる)。
テストを書くときは「どちらの層が責務を持つか」を先に決める。

## crates/harness (2026-09-21 spec 32 Phase A — 実プレイ 43 ターンで問いの前提が盤面に裏切られた)

### 105. 判定の問いは「盤面のジャンル」に前提を置いている — 短い実測では確かめられない

**観察**: 一貫性検査の `profile_mixup` (「ある人物が、`character_profiles` では**別の人物の
特徴として**書かれているものを見せているか」) は、設計時の実測で 正常 0.15〜0.21 /
違反 0.77〜0.93 と分離していた。ところが実プレイをエンディングまで回すと **中央値 0.30・
真相に近づくターンで 0.5 超えを 5 回**出し、**クライマックスの直前に ⚠ が出た**。

```
…あかりが無意識に身につけていた銀の指輪と同じ歪みだ。
「その指輪……あかりのと、同じだ」
── ⚠ 一貫性検査: 別人の特徴の混入 0.63 ──
```

**真因**: Jev は正しく答えている。**ミステリでは特徴の共有が真相そのもの**で、同じ指輪・
同じ癖・面影は作者が意図的に置いた手がかりだった。しかも両方の profile に書いてあるので
設定どおり。私が設計時に作ったテストケース (筆村が砂糖二つ = 玲子の癖) と、この物語の
「あかりと玲子が同じ指輪」は、**この問いからは同じ形に見える**。

**一般化**: 判定モデルへの問いは、明示していない**ジャンルの前提**を必ず含む。
- 「別人の特徴が現れたら誤り」は、**登場人物どうしが無関係な盤面**でしか成り立たない
- 血縁・双子・師弟・憑依を扱う盤面では、**特徴の共有が筋書きの中心**になる
- ゆえに**短い語り 3 本の実測では絶対に見つからない** — 物語が伏線を回収する段階まで
  回して初めて、問いの前提が盤面に裏切られる

**処方**: 問いを作ったら「**この問いが偽になる盤面はどんな物語か**」を先に一つ挙げる。
挙がるなら、その盤面で必ず鳴ることを織り込んで設計する (advisory にする / 論点を替える)。

**同時に踏んだ二つ目**: 直そうとして**厳密化したら悪化した**。「その人物自身の profile に
無く・別の人物の profile にあり・共有なら除外」と条件を三つ載せた版は、偽陽性も真陽性も
一緒に中央へ寄せ、**判別力を半分にした** (ギャップ 0.50 → 0.25)。**厳密化は精度を上げる行為に
見えて、この器では論点を増やす行為**だった — #104 と同じ「1 質問 1 論点」の規律に、
規律を守っているつもりで反していた。論点を 1 つに削った版 (「人物像から外れた振る舞いを
している人物がいるか」) が分離する側 (0.12〜0.38 / 0.56〜0.67)。

**三つ目 (記録の設計)**: jsonl に**セッション識別子が無かった**ので、43 行が実は 4 セッション
混在で `turn` が 4 回リセットしていた。**action を並べて初めて気づいた**。計器の目的が
「何ターンに 1 回鳴るか」の測定なのに、**分母を数える手段が無い**状態だった。
追記だけの計器には、時刻とは別に**束ねる鍵**が要る。

## 横断 (2026-09-23 — 入力コストの実測と、Jev を剪定に使わない判断)

### 106. 剪定できるのは「今わかる無関係」だけ — 語りの不要は未来が決める

**動機**: ランニングコストの改善。Fuseforks が [Spec 59](../Fuseforks/specs/59_jev-tool-result-pruning.md)
で判断専用モデル Jev による**ツール結果の段落剪定**を Done にし (正味 節約 $0.019 対 Jev $0.0024 =
**約 8 倍の黒字**)、同じ手を Lorekeel の可変プロンプトへ写せるかを測った。**実装は 1 行も書いていない** —
測定だけで見送りを決めたので、本項はその測定の記録。

#### まずコスト構造を実測した (spec 30 の計器が出した最初の実データ)

`app_data/logs/usage.jsonl` 118 行 (7 セッション) と実セーブから:

| | n | prompt | cache_read | $/req | 円/req |
|---|---|---|---|---|---|
| GM `claude-opus-4-6` | 5 | 25,413 | 10,368 | 0.1144 | **17.7** |
| GM `muse-spark-1.3` | 58 | 14,123 | 1,377 | 0.0015 | **0.2** |

- **GM の入力が総 prompt の 94%** (946k / 988k)。出力は入力の 6% で無視できる
- **モデル選択が 88 倍の差**を作る。総額 $0.779 のうち **opus の GM が $0.572 = 73%**、たった 5 リクエストで
- **`muse-spark` の `cache_read` は 58 リクエスト中ほぼ全部 113 トークン** (安定プレフィックス 6,500 超が
  毎ターンフル課金。たまに 7,793 が出るので確率的に効く = failures #82「Meta は命中が不安定」の再確認)。
  単価 $0.1/M なので金額の害は小さいが、**機構としては効いていない**
- opus (Anthropic ネイティブ) は `cache_read` 17,954 / prompt 30,000 = 静的側は多段 breakpoint で守られており、
  **削る余地は非キャッシュの 12,000〜14,600 トークンにしかない**

可変側の内訳 (盤面 `ui_and_ruka` turn 319):

| 節 | 元データ | 実注入 |
|---|---|---|
| **`recent_narrations`** | 8 本 / **7,867 字** | 予算 8,000 にぶつかって全量 (**非キャッシュ側の 65〜75%**) |
| `history_note` | 319 件 / 27,465 字 | 予算 2,400 でクランプ |
| `synopsis_note` | 28 章 / 8,301 字 | 予算 2,000 (第二段でキャッシュ済み) |

**2026-09-13 の見積もりが外れていた** — 直前 K ターン逐語を入れたとき台帳に「1 本 300〜800 字 =
1〜2k トークン程度」と書いたが、実データは **1 本 607〜1,558 字 (平均 983)**。しかも利用者が K を 8 に
上げていたので、可変側の最大項になっていた。

#### 測定 3 段 (`jev-1.13.0`・ブロック割りは語りの境界を跨がず連続段落を 350 字上限で束ねる)

**(1) 写経元の問い「次の語りに必要か」= 関連度 1 軸** — 29 ブロックのスコアが **0.16〜0.48 に固まった**
(median 0.25)。Fuseforks では両端が 0.01〜0.12 と 0.85〜0.94 に割れたのに、ここは**全部が中間帯**。
しかもその帯は、あちらが「**束ね方を変えると 0.17〜0.29 動く**」と名指しした文脈依存の帯そのもの。
**長さとの相関 +0.508** = Jev は「必要か」でなく「長いか」を主に答えていた (短い断片 33 字 → 0.17 /
83 字 → 0.19 / 128 字 → 0.18。Fuseforks の「ディレクトリ項目は依頼が名指ししても 0.20」と同じ現象)。

**(2) `recent_narrations` の実際の目的に合わせて 2 軸へ** — prompt の実文言は「既に確立した静的な情景を
再び描写しないこと」+「ここに書かれた細部は確定した出来事として扱い、食い違う語りをしないこと」なので、
①`repeat` (静的な情景を含むか) ②`commit` (後の語りが従うべき確定した細部を含むか) に割った。
**spread が 0.32 → 0.85 へ跳ねた** (#104 の「一文で 0.36 動く」の再演。今回は問いの軸を替えたので 0.53)。
ところが「どちらにも寄与しない = 落としてよい」断片を論理積で取ると **29 個中 1 個・258 字・3.3%**。
収支は 0.22 円の削減に対し Jev 0.11 円 = **2 倍**で、Fuseforks が `MIN_REDUCTION = 0.25` の門で止める帯に
完全に入る。**理由は Jev の精度ではない — 語りには「情景も描かず何も確定させない断片」がほとんど無い。**

**(3) 読解のみの問いを 4 つ足し、6 問 × 6 サンプル (5 パッケージ・turn 33〜354・ジャンル別) で再現性を見た** —
利用者の指摘「固有名詞が含まれているか、とか聞き方が大きいのだろう」を受けての探索。spec 32 の実測でも
**読解のみの問いが最も強い** (語りだけの移動 0.85 > 読解+照合 0.62 > 読解+判断 0.41) ことが分かっていた。

| 問い | median の幅 | 長さ相関 | 単独閾値での削減率の幅 |
|---|---|---|---|
| `proper_noun` | 0.85–0.96 | 一貫して + | 4 個だけ (**語りは人物名で埋まっている**) |
| `dialogue` | **0.27–0.98** | + | — (サバイバル物は 0.27 / NTR 物は 0.98) |
| `new_event` | **0.41–0.91** | +5 / −1 | th=0.5 で **8% 〜 56%** |
| `sensation_only` | 0.07–0.33 | **−5 / +1** | th=0.3 で **8% 〜 64%** |
| `commit` | 0.18–0.54 | +0.51〜+0.74 | — (長さに引っ張られる) |

- **固定閾値は成立しない**。同じ閾値が盤面によって語りを半分消したり何もしなかったりする (**7 倍の幅**)。
  これは #105「判定の問いは盤面のジャンルに前提を置いている」の再演で、**今回はジャンルを変えた 6 サンプルで
  先に捕まえた** (#105 は実プレイをエンディングまで回して初めて出た)
- **相対順位 (下位 N%) に切り替えれば制御できる** (下位 30% で 22〜29% に収まる) が、それは
  「**落とすべきものが無い盤面でも必ず 30% 落とす**」という性質になる。しかも Lorekeel には
  Fuseforks の `omitted` にあたる**戻る道が作れない** — GM の提示ツールは `emit_delta` 1 本で、
  合成ツールを足すと schema が変わり**キャッシュの安定プレフィックスが動く** (spec 13/14 の資産を壊す)
- `sensation_only` だけが**長さ相関が一貫して負** (5/6) = 長さに引っ張られない唯一の問いだが、
  median が 0.07〜0.33 と低い = 落ちる量も少ない

#### 見送りの根拠 (opus 1 ターン `ui_and_ruka`)

| 手 | 削減 | Jev のコスト | 正味 |
|---|---|---|---|
| **`LOREKEEL_RECENT_TURNS` を 8 → 3** | 4,375 字 | 0 | **3.7 円** |
| Jev 下位 30% (K=8 のまま) | 1,773 字 | 0.055 円 | 1.5 円 |
| Jev 下位 30% (K=3 の上に重ねる) | 約 900 字 | 0.055 円 | **0.8 円** |

収支そのものは立つ (27 倍の黒字)。**だが K を下げるほうが 2.5 倍効いて、しかも無料。**
K を下げた後に Jev を重ねて得られるのは **opus 17.7 円の 4.5%** で、外部 API 依存・盤面ごとの較正・
**落とした語りが戻らないリスク**を背負う対価として釣り合わない。

#### 一般化 (利用者の定式化が最も正確)

> Fuseforks はツール実行出力という**定型的で、何が必要でないかある程度わかるもの**。
> Lorekeel は**必要でないものはストーリーが進んでみないと分からない**。

**これは入力の「形」ではなく「時制」の問題。**

- ツール出力の無関係さは**その場で判定できる** — 依頼文と照らせば、この段落が答えに寄与しないと今わかる
- 語りの不要さは**未来が決める** — この断片が後で参照されるかは、**まだ書かれていない語り**が決める

ゆえに Jev が 0.16〜0.48 に固まったのは失敗ではなく、**正しく「まだ分からない」と答えていた**。
判断専用モデルは現在の入力を読んで答えるので、**答えが未来にある問いには原理的に答えられない**。

**処方**: 剪定を検討するときは、まず「**この入力の無関係さは、今この瞬間に判定できるか**」を問う。
できないなら、問いをいくら練っても分離は出ない (練れば spread は動くが、それは別の軸を測っているだけで、
落としてよいかを測ってはいない)。効くのは**外部から来た定型的な入力**で、**自分が書いたものを自分で
剪定する**のは筋が悪い。

**副次の教訓**: 同じ材料・同じ問いの再測定で `repeat` の median が 0.55 → 0.46、時間相関が
−0.021 → −0.137 に動いた。**1 回の測定で相関係数を語ってはいけない** (Fuseforks も「同じ束ねでの
振れは 0.04〜0.05」と測っている)。私は一度「時間相関がほぼゼロ = K では代替できない」と主張し、
再測で撤回した。

**接地の限界**: 6 サンプル・各 1 回測定 (上の振れを見たとおり n=1 の相関は弱い)。閾値は較正していない。
**落とした結果 GM の語りが壊れるかは一度も実プレイで測っていない** — 本項が言えるのは「削減量が割に
合わない」までで、「落としても安全か」は未検証のまま。ブロック割り (350 字上限) は私が決めた形で、
別の割り方なら分離が変わりうる (Fuseforks の D4 は束ね方で 0.17〜0.29 動くと実測している)。

**後日談 (同日)**: 本項の測定の副産物として **`muse-spark` のキャッシュが 89% 読み損ねている**ことと、その真因が **history の不在** (Fuseforks のログで hist=0 なら 8%・1 件でもあれば 63%) であることが分かり、**`specs/33_narration_history_as_messages.md` を起票した** (直前の語りを可変 user の逐語から assistant メッセージへ移す)。**ただし動機は金額ではなく「同じ情報を 2 箇所に持たない」構造の解消** — 金額だけなら `LOREKEEL_RECENT_TURNS` を 8→3 にするほうが 3.7 円/ターンで効く、という本項の結論は変わらない。

**後日談 2 (同日、spec 33 P0)**: 上の「真因が history の不在」は **P0 の live 測定で支持されなかった** (#107)。history のある本案形でも 1 周目は 113 だった。

## 横断 (2026-09-23 — spec 33 P0: 滑る窓はキャッシュのプレフィックスを伸ばさない)

### 107. 他プロジェクトの相関を移すときは「その入力が伸びるのか滑るのか」を先に揃える

**観察**: spec 33 は Fuseforks のログ (history 0 件で 8% / 1 件以上で 63%) を根拠に「直前の語りを
assistant メッセージへ移せば Meta のキャッシュが効く」と見込んだ。P0 で実セーブ (turn 319 / 354) から
連続 2 ターンの messages を 3 形で組んで実 API へ投げた (`crates/harness/tests/live_spec33_p0.rs`):

- **OpenAI `gpt-5.6-terra`**: t2 が前ターンから読めたのは 3 形とも **system 部分だけ** (11,141 / 12,113)。
  窓の先頭を固定して末尾だけ伸ばした対照 (B-grow) でも**共通の履歴部分まで延びなかった**
- **Meta `muse-spark`**: 1 周目は数秒後の**同一再送すら 113**。約 10 分後の 2 周目は同じリクエストを
  初回からほぼ全量読み、途中までの一致も読んだ (B-grow t2 = 13,169 = system + 共通 3 ターン)

**仮説棄却**:

1. **「history があれば読める」は棄却** — 1 周目の本案形 (history 3 組) は 113。Meta の差を作っていたのは
   **書き込んでから読めるまでの遅延**に見える (数秒 miss / 約 10 分 hit、**推定**)
2. **設計の内部矛盾** — spec 33 D1 は「K と字数予算の上限をそのまま使う」としたが、K 固定の窓は毎ターン
   先頭が落ちるので、次ターンと共通のプレフィックスは **system で止まる**。Fuseforks の history は
   **同じタスクの中で伸びる** (append-only) ので、**滑る窓には移らない性質**だった
3. **OpenAI は伸ばしても読まない** — 前リクエストの途中の位置 (共通の履歴の末尾) は再利用されず、
   既に確立した境界 (system) までしか読めないように見える (**推定**・機構は未確認)

**一般化**: **他所の実測を自分の設計に移すときは、数字より先に「入力の成長の仕方」を揃える。** キャッシュの
プレフィックスは「前のリクエストの頭が次のリクエストの頭と同じか」で決まるので、append-only な履歴と
固定幅で滑る窓は、同じ「history」という語で呼ばれていても**プレフィックスに対して正反対に振る舞う**。
#106 の「剪定できるのは今わかる無関係だけ」と同じく、**入力の時間方向の性質**を見落とすと移植は外れる。
そして **P0 を「コードを書く前に測る」形で置いていたので、実装ゼロで外れが分かった** (#106 と同じ規律が 2 回続けて効いた)。

**次の検証**: 無し (キャッシュを理由にした spec 33 は畳む)。構造の整理だけで進めるなら D6 の振る舞い対照
(継続性・繰り返し・過去の過強調) が先。Meta の「読めるまでの遅延」の所要時間は、必要になったら同一リクエストを
間隔を振って再送すれば測れる。

**接地の限界**: 各セル n=1〜2。Meta の遅延は 2 周の差からの推定。Anthropic は 3 本目の breakpoint の
コード変更が要るので未測定 (滑る窓で読めないのは推論)。t1 の state はセーブ時点のものを流用 (可変 user にだけ影響)。

## crates/llm_client (2026-09-30 — Claude Opus 5.5 が名指しの tool_choice を 400 で拒む)

### 108. 「このプロバイダは確実に尊重する」は、次のモデルで外れる前提だった

**観察**: 登録モデルに `claude-opus-5-5` を入れると、ターン開始直後に
`400 invalid_request_error: tool_choice: type "tool" and "any" are not supported for this model.`
で落ちた。Anthropic ネイティブ経路は `emit_delta` を常に `{type: "tool", name}` で名指ししており、
コードのコメントには「ネイティブは tool_choice を確実に尊重するので常に tool-use」とあった。

**仮説棄却**: 思考 (always-on) との衝突ではない — Anthropic の移行ガイドが「モデル固有の制約で、
Opus 5 も思考するが強制は通る」と明記している。鍵の移行 (spec 34) とも無関係 (同日の変更だが
400 の本文が tool_choice を名指ししている)。

**処方**: Meta の `tool_mode_downgrade` (#78) と同じく **実際の 400 から学んで latch** する。
強制を送った周の tool_choice 名指しの 400 だけで auto へ降格し、最後の user ターン末尾で
emit_delta を名指しする (Anthropic 推奨の形)。system・tools は同一バイトなのでキャッシュは不変。
モデル名の一覧は持たない — 対象は既に 4 モデル (Opus 5.5 / Sonnet 5.5 / Fable 5.1 / Mythos 5.1) あり、
一覧は次のモデルで必ず古くなる。PoC は実機の 400 本文をそのまま Red の条件にした
(強制の形に戻すと `{"type":"tool","name":"emit_delta"}` で落ちる)。

**一般化**: 「このプロバイダは X を確実に尊重する」は**プロバイダの性質ではなくモデル世代の性質**
だった。#78 で「tool_choice の実装範囲はサーバで割れる」と学んだとき、ネイティブ経路は射程外に
置いた — 同じ問いが**同じサーバの次のモデル**で出た。能力の差を 400 から学ぶ仕組みは、経路ごとに
持つか、持たない経路には「持たない理由」を書いておく (書いてあれば今回の読み直しで気づけた)。

**接地の限界 / 次に踏みうるもの**: 降格後の auto で Opus 5.5 がターンを通すことは実機で確認した
(2026-09-30 ユーザー実測、n=1)。毎ターン emit_delta を呼び続けるかは長いプレイで見る
(呼ばずに本文で答えた場合は content の JSON 救済 → self-repair へ落ちる)。
**Opus 5.5 は思考を切れず既定 effort は medium** — 思考は max_tokens を食うので、
`LLM_MAX_TOKENS` 未設定 (4096) だと `OutputTruncated` になりうる。**AI 編集 (spec 29) の
ツール往復**は、思考ブロックを捨てて assistant ターンを送り返しているので、Opus 5.5 では
別の 400 になりうる (「tool_use を待つ assistant ターンは思考を付けたまま返す」が API の規則)。
どちらも未測定。

## crates/llm_client (2026-10-05 — 出力上限の判定が Anthropic と Gemini の経路に掛かっていなかった)

### 109. 「〜になりうる」と書いた予測が、実際にはそのエラーにすら辿り着かない形だった

**観察**: #108 の末尾に「Opus 5.5 は思考を切れないので `LLM_MAX_TOKENS` 未設定 (4096) だと
`OutputTruncated` になりうる」と書いた。確かめにコードを読むと、**`OutputTruncated` には
ならない**。2026-08-08 に入れた判定 `reject_empty_reasoning` は互換経路と Responses 経路の
リトライの中にしか無く、`complete()` の Anthropic と Gemini の腕は通っていなかった。
思考で枠を使い切った応答 (thinking ブロックだけ + `stop_reason: max_tokens`) は `decode` が
thinking を捨てて「本文もツールも空」になり、`NoStructuredOutput` へ落ちる。~~再生成ループは
「読めなかった」と言って同じ入力を送り直し、同じ所で切れ続けて試行回数を使い切る。~~
(**←同日訂正 #111**: 再生成ループは回らない。turn.rs がやり直すのは `Parse` エラーだけで、
`NoStructuredOutput` はその場でターンのエラー「構造化出力が得られなかった」として 1 回出る)
画面には**解析の失敗**としか出ず、上限の話にならない — 2026-08-08 に互換経路で塞いだ症状が、
残りの 2 経路でそのまま生きていた。

もう一つ、黙る形があった。**ツール呼び出しの途中で切れた**場合、`StateDelta` は欄が全部
省略可なので途中までの引数でも解析が通り、語りが途中で切れ ops の落ちたデルタが**受理される**
(Red で確認: 判定を外すと `unwrap_err` が Ok を受け取った)。

**仮説棄却**: Opus 5.5 固有の問題ではない — 思考込みで上限を数えるのは Anthropic の全思考モデルと
Gemini (2026-09-04 probe) で同じ。#108 の降格 (auto) とも無関係で、強制のままでも同じ形になる。

**処方**: 判定を `complete()` の Anthropic / Gemini の腕にも通した (`anthropic::reject_truncated` =
空の判定は共有 + Anthropic だけ「ツール呼び出しがあるのに max_tokens」も `OutputTruncated`。
claude-api リファレンス: ツールを実行する前に max_tokens の停止理由を確かめよ)。本文だけの途中切れ
(素の `generate`) は全経路で従来どおり通す。PoC は**ローカル HTTP サーバに応答を流して
`generate_delta` / `generate` の本物の入口から**通した — 純関数だけのテストでは今回の穴 (配線) が
見えないため。Red はケースごとに判定を一時的に外して確かめた (思考だけ・Gemini は
`NoStructuredOutput`、途中で切れたツール呼び出しは受理)。

**一般化**: **機構を 1 経路に入れたら「どの経路に入れたか」を数え、入れない経路には理由を書く**
(#108 の一般化と同じ形が、同じファイルで 5 日後にもう一度出た)。そして**予測で使う語は、
実際にその語が出る経路を確かめてから書く** — 「`OutputTruncated` になりうる」は、そのエラーが
その経路で出る前提を確かめないまま書いた文で、正しくは「上限で切れ、解析失敗として見える」だった。

**接地の限界 / 未決**: 実 API での頻度 (Opus 5.5・4096・effort 既定 medium で何ターンに 1 回切れるか)
と、切れたときに `tool_use` ブロックの引数が実際にどんな形で返るか (途中まで・`{}`・ブロック無し) は
未測定 — PoC の応答は形の想定であって実観測ではない。**計器の差**: Anthropic / Gemini では切れた
応答の usage を判定より先に記録するようにしたが、互換 / Responses はリトライの内側で落とすので
記録されない (どちらも課金は発生している)。揃えるかは spec 30 の側で判断する。

## crates/llm_client + harness (2026-10-05 — AI 編集の Anthropic 経路は実 API を通っていなかった)

### 110. 400 を予想して調べた形は、400 ではなく「拒否で黙って空になる」だった

**観察**: spec 29 Phase E は Anthropic の鍵が無く Grok で代用したので、Anthropic 経路の
編集ループは**実 API を一度も通っていなかった**。コードを読んで 4 つの気になる形を挙げた —
(A) 思考ブロックを捨てて履歴を返す (B) まとめの周 (20 周目) で tools を外して送る
(C) ツール結果を 1 本ずつ別の user にし、直後の通知も別の user にする
(D) `ToolChoice::None` が欄ごと省かれ、tools があると既定の auto に化ける。
リファレンスとエラー表から、A〜C はどれも 400 になりうると見積もった。

実 API (Opus 5.5) で旧形をそのまま送ると、**どれも 400 にはならなかった**:
- (A) 思考ブロックを捨てたまま HP→12 で 4 周・SAN challenge で 3 周、通った
- (C) 連続 user は 200 (API が連結しているらしい、n=1) — エラー表の「同じ役割の連続 → 400」と食い違う
- (B) **3 回中 2 回が 200 + `stop_reason: refusal` (`category: reasoning_extraction`) で本文が空**。
  同じ履歴で tools を残して `tool_choice: none` にすると 3 回中 3 回が正常終了した

**仮説棄却**: B の拒否は文面の問題ではない (同じ履歴・同じ文面で tools の有無だけ変えて 2/3 対 0/3)。
「履歴に tool_use があるのに tools の定義が無い」という形そのものを、分類器が推論の抜き出しの
試みと読んでいると見る (機序は推測)。

**処方**: B = `LlmClient::chat_wrap_up` を新設し、送る tools と tool_choice は `wrap_up_tools` が
プロバイダ別に決める (Anthropic は同じ tools + none / 他は従来どおり外す — Meta は none を 400 で
拒む #78、他のまとめの周は未確認なので変えない)。ループは `ToolChat::wrap_up` に常に全部の道具を渡す。
C = 連続する user を 1 つにまとめる (リファレンスの「結果は 1 つの user に」に揃える。400 の修正ではない)。
D = tools があるときは `{type: none}` を明示。PoC: 送る形の検査 2 本 (Red を確認) + ループの
まとめの周が全部の道具を受け取る検査 (Red = `("chat", 0)`) + live 1 本
(`tests/live_anthropic_edit.rs`、新しい形で 2 往復とも通る)。

**一般化**: **「エラーになるはず」の見積もりは、エラーにならずに黙る失敗を見落とす**。
400 は少なくとも大きな声で落ちるが、`refusal` は 200 で本文が空 = Lorekeel ではまとめの報告が
空になるだけで理由がどこにも出ない。実 API で確かめるときは「通ったか」だけでなく
**`stop_reason` と本文が期待どおりか**まで見る。そしてリファレンスのエラー表は実 API と食い違うことが
ある (C) ので、表を根拠にした修正は「400 を防ぐ」ではなく「推奨の形に揃える」と書く。

**接地の限界 / 未決**: 各セル n=1〜3。**Anthropic の `refusal` を Lorekeel は `Finish::Other` に写して
黙っている** — GM のターンなら「構造化出力が得られなかった」のエラー、まとめの周なら空の報告になり、
どちらも理由が出ない (#61 の Gemini ブロックと同じ穴。**同日 #111 で直した**)。A (思考ブロックの返却) は
400 にならないと分かったので優先度を下げた — 周をまたいだ推論のつながりが切れる質の問題として残る。

## crates/llm_client + harness (2026-10-05 — Anthropic の拒否が理由ごと捨てられていた)

### 111. 「黙る失敗を声の出る失敗に変える」修正は、黙ってくれていた側の受け手を壊しうる

**観察**: #110 の実測で、Opus 5.5 の安全分類器の拒否は HTTP 200 + `stop_reason: refusal` +
`stop_details{category, explanation}` で返ると分かった。`anthropic::decode` は `refusal` を
`Finish::Other` に写すだけで内訳を捨てており、GM のターンは「構造化出力が得られなかった」、
素の生成 (あらすじ・エピローグ) は「空の応答」、AI 編集の周は空の報告になって**理由がどこにも
出なかった**。Gemini の 200 + 空のブロック (#61) と同じ穴が Anthropic 側に残っていた。

**処方 1**: `anthropic::refusal_reason` が `refusal / {category}: {explanation}` を作り、
`LlmError::Blocked` (非一過性) で返す。分類が無ければ `refusal`。usage は拒否でも記録する。
PoC はローカル HTTP サーバから拒否の応答を流して `generate_delta` / `generate` の入口を通した
(Red = `NoStructuredOutput`)。

**観察 2 (修正中に見つけた)**: AI 編集のループは `chat(...).await?` で LLM のエラーをそのまま
返す。拒否も出力上限 (#109) も、これまでは「空の応答 = 完了」として通っていたので、**それまでに
適用した編集は本文に残っていた**。理由を出すためにエラーへ変えた結果、途中の周で起きると
`?` で抜けて**適用済みの編集ごと失われる**形になった — #109 の変更 (同日、コミット済み) が
既にこの後退を入れていた。

**処方 2**: ループの LLM 呼び出し 3 箇所 (通常の周・まとめの周・修復の周) で、失敗時に本文が
既に変わっていれば `Stopped::Error` の打ち切りとして返し (summary に理由)、変わっていなければ
従来どおり Err。frontend の型と文言に `error` を足した。PoC (Red = 適用済みがあるのに Err)。

**訂正**: #109 の「再生成ループが同じ所で切れ続けて試行回数を使い切る」は誤りだった。
turn.rs がやり直すのは `Parse` エラーだけで、`NoStructuredOutput` はその場でターンのエラーとして
1 回出る。#109・#110・CLAUDE.md・data_contract の該当文を直した。コードを読まずに
「却下→再生成」の一般的な形から症状を書いた。

**一般化**: **黙る失敗を声の出る失敗に変えるときは、その失敗を受けていた全員を数える**。
「空 = 完了」で通っていた経路は、空を正常として扱う受け手 (ここでは「適用済みは返す」を約束した
編集ループ) を持っている。エラーに変えると、受け手はそれを例外として扱い、黙っていた頃には
守られていたものを失う。そして症状を台帳に書くときは、**その症状を作るコードを読んでから**書く。

**接地の限界**: 拒否の応答は #110 の実測で見た形 (`category: reasoning_extraction`) を再現したもの。
`explanation` が実際に返るかは未確認 (#110 の実測では stop_details の中身まで記録していない)。
拒否からの自動の振り替え (server-side `fallbacks`) は入れていない — 振り替え先のモデルが
登録モデルの単価・窓と食い違うので、入れるなら利用量の計器 (spec 30) と一緒に考える。

## crates/llm_client + harness (2026-10-14 — GM の summary が 3 か月間、一度も経緯ログに届いていなかった)

### 112. 型を組み直す「掃除の関数」が、後から足した欄を黙って落としていた

**観察**: spec 35 で `StateDelta.narration` の型を変えるために `LlmClient::generate_delta` を読んだら、
末尾が `Ok(StateDelta::new(sanitize(&delta.narration), delta.ops))` だった。`StateDelta::new` は
`summary` を空で初期化するので、**GM が毎ターン書く経緯の 1 行は、ここで常に捨てられていた**。
経緯ログ (chronicle) は `chronicle_entry` の代替 (summary が空なら語りの冒頭 80 字) で埋まっていた。

**実測**: app_data のセーブ全部を数えた — 経緯 **4,821 件中、GM の要約は 0 件**。4,782 件が
「語りの冒頭 80 字 + …」、39 件が 80 字未満の語りそのもの。台詞で始まる語りでは、経緯ログの
1 行目が台詞の切れ端になる (`「……るか……」 ずちゅ、と奥まで…`)。spec 08 の「長編で序盤を
想起する」層は、この切れ端を検索の材料にしていた。

**機序**: `summary` は 2026-07-02 に `StateDelta` へ足された。`generate_delta` の組み直しは
それより前 (2026-06-24 の #28、漏れたマークアップの掃除) に書かれ、当時の欄は narration と ops の
2 つだけだった。**欄を足したとき、その型を「作り直す」箇所は追従しない** — 構造体リテラルなら
コンパイラが欄の不足を名指しするが、`new(narration, ops)` のようなコンストラクタは欄を黙って
既定値で埋める。テストは `extract` (パース) と `chronicle_entry` (summary があれば使う) を別々に
固定しており、**その間の 1 行**を誰も通していなかった。GM_SYSTEM は「summary を毎ターン書け、
書かなければ経緯は忘れられる」と言い続けていたので、GM 側から見える異常は何も無かった。

**処方**: delta をそのまま返し、narration だけを掃除する (spec 35 以降は段ごとに `delta.narration.map_text(...)`)。
PoC はローカル HTTP サーバから `summary` つきの応答を流して `generate_delta` の入口を通した
(Red = `summary == ""`、実セーブと同じ形)。gpt-6-luna の実プレイ 2 ターンで、経緯ログに
`商店街であかりに声をかけ、祖父と金曜の客について夕凪での調査を頼まれた。` が入るのを確認した。

**一般化**: **値を「作り直して」返す関数は、作り直した時点の欄しか知らない**。後から欄を足すと、
受け取って中身を書き換えて返す (`let mut x = x; x.f = …; x`) 形なら新しい欄は素通りするが、
コンストラクタで組み直す形は新しい欄を黙って既定値に戻す。掃除・正規化の関数は前者で書く。
そして**生成 (LLM の出力) と消費 (経緯ログ) の両端をテストしていても、その間の 1 本の受け渡しは
別に通す** — 端のテストはどちらも緑で、穴は継ぎ目にあった。

**接地の限界**: 9/13 の「Web 版より忘れる・矛盾がある」報告との因果は測っていない。経緯ログが
台詞の切れ端だったことは事実だが、それが体感の主因かは、修正後の実プレイで比べるまで分からない。

## crates/llm_client (2026-10-19 — Gemini に Option の欄を初めて送ったら 400)

### 113. schema に「初めての形」が入ったとき、adapter の変換表はその形を知らない

**観察**: ユーザーが `gemini-4-argon` でターンを始めると即 400 — `Invalid JSON payload received.
Unknown name "type" at tools[0].function_declarations[0].parameters.properties[0].value.items.properties[0].value:
Proto field is not repeating, cannot start list.`。パスを辿ると `properties[0]` = `narration`、
`items.properties[0]` = `speaker`。実際に送っている `emit_delta` の schema を生成して「`type` が
配列の箇所」を全部洗うと、**ここ 1 箇所だけ**が `"type": ["string", "null"]` だった。

**機序**: schemars は `Option<T>` を `type: [T, "null"]` と出す。Gemini の Schema は `type` が
proto の enum (単一値) で、配列を置けば JSON→proto の変換で落ちる (モデルに依らない API 側の
検証)。`StateDelta` には 2026-10-14 の spec 35 まで `Option` の欄が無く、`gemini::adapt_schema`
(#52 の oneOf→anyOf、#99 の additionalProperties 剥がし) はこの形を一度も見ていなかった。
spec 35 の実 LLM 確認は gpt-6-luna と muse-spark で、Gemini は E-2 の preset に入れたまま回していない
= **v0.7.4 以降の Gemini 全般で起きていたはず**で、gemini-4 固有ではない (3.5-flash での再現は未確認)。

**処方**: `adapt_schema` が `type` の配列を Gemini の表し方 (単一の `type` + `nullable: true`) に
畳む。非 null の型が複数なら `anyOf: [{type}, …]` に割る (Gemini は型の和を持たない)。PoC は
実際の `state_delta_schema()` を encode して `speaker` が `type: string, nullable: true` になることと
出力の全域に `type` の配列が残らないことを固定 (Red は実機と同じ `["string","null"]` で落ちた)。

**一般化**: **adapter の変換表は、通した形しか知らない**。schema は型から機械生成するので
「Rust 側に `Option` を 1 つ足す」だけで wire に新しい形が生えるが、その形を各 adapter が受けるかは
型検査もテストも見ていない (golden は変更前の形を凍結する道具で、新しい形には鳴らない)。
型に新しい種類の欄 (Option / enum の新しい形 / map) を足したら、**全 adapter の encode を実 schema で
通す**か、少なくとも adapter の変換表 (`adapt_schema` の match) を読み直す。今回は #52・#99 と同じ
関数に 3 つ目の腕が足されただけで、3 回とも「実機の 400 を見てから」だった。

**接地の限界**: 修正後の実 API は未確認 (鍵は私の手元に無い)。`nullable: true` が Gemini に
受理されることは API リファレンスの Schema 定義 (OpenAPI 3.0 サブセット・`nullable` 欄あり) に依る
推論で、実機は次のターンでユーザーが見る。

**追補 (2026-10-19 同日)**: 修正後の実 API は **Green** (ユーザー実測、gemini-4-argon で 1 ターン受理、
prompt 7181 / completion 324、n=1)。同じログに `[LLM_CACHE] cachedContent 作成失敗 → full request に
フォールバック: … Explicit caching is not supported for models/gemini-4-argon.` が出ていた — spec 13 の
明示キャッシュをこのモデルが持たず、作成の失敗は handle に残らないので**毎ターン同じ 400 を踏み直す**
形だった (ターンは落ちない・課金も無い・往復と log だけ)。作成を 400 で拒まれた fingerprint をセッション内で
覚えて Bypass する latch を入れた (specs/13 の追補)。**fallback が正しく働いているときほど、その失敗が
毎回起きていることは log を読まないと分からない** — 「落ちない」と「無駄が無い」は別。

**追補 (2026-12-01)**: 一般化に書いた「全 adapter の encode を実 schema で通す」を手順から検査に変えた —
`llm_client::schema_contract` が送っている道具の schema (`emit_delta`・編集の道具 5 本・`emit_plan`) を 4 adapter の
encode に通し、wire に載った形を経路ごとの規則 (Gemini は許す欄の一覧・型配列・`oneOf`、strict は `additionalProperties`
と範囲制約) で検める。型に新しい形の欄が生えれば、実機の 400 の前に `cargo test --workspace` が鳴る (specs/12 の追記)。

## app frontend (2026-10-19 — OpenAI 互換 TTS の口を初めて実サーバーに当てた)

### 114. 「汎用の口」はブラウザから届く保証を含まない — CORS とタイムアウトはサーバーとライブラリの側にある

**観察**: ユーザーが Irodori-TTS を立てた (最初は `http://127.0.0.1:7860/`)。サウンド設定で OpenAI 互換
エンジンを選び試聴すると「失敗: Failed to fetch TTS from OpenAI-compatible TTS.」。調べると 7860 は
Irodori-TTS 本体の **Gradio 画面** (`/gradio_api/call/_run_generation` しか無い) で、OpenAI 互換の
`/v1/audio/speech` は別リポジトリ **Irodori-TTS-Server** (既定 8088) の口だった。ユーザーが 8088 を立てた後:

- curl (アプリと同じ本文 `model: irodori-tts` / `input` / `speed`) → `voice` 無しは 400
  `No voice was provided and IRODORI_DEFAULT_VOICE is not set.`、`voice: none` で **200・audio/wav 3.64 秒**。
  ただし初回 439 秒 (`IRODORI_PRELOAD=false` でモデル読み込み込み)、温まっても **44.9 秒** (この機は GPU なし・fp32)。
- アプリ (dev サーバ `localhost:1420` の WebView 相当) から同じ URL → preflight `OPTIONS` が **405**、
  `Access-Control-Allow-Origin` なし → fetch は `net::ERR_FAILED`、試聴は「VoiceEngineError: Network error while fetching TTS audio」。
  README に CORS の設定は無い。

**機序**: 2026-07-22 に「Irodori 個別対応でなく汎用の口」として足した OpenAI 互換エンジンは、**wire の形**
(URL・JSON の欄・応答のバイト列) だけを約束していた。ブラウザから届くかは別の 2 層で決まる — ①サーバーが
CORS を返すか (VOICEVOX / AivisSpeech は Origin を反映するので動いていた = 「汎用の口」が動く前提を
**たまたま満たすサーバーで検証していた**) ②ライブラリの `fetchWithTimeout` 既定 30 秒 (engine は 3 つ目の
引数を渡さず、設定からも届かない)。どちらも Kataribe の口を直しても越えられない。画像生成 (spec 24) が
「HTTP は全部 backend」にした理由 (CSP・鍵) がここにもそのまま当たる — backend には CORS も CSP も無く、
タイムアウトも自前で持てる。

**処方 (未着手)**: TTS の OpenAI 互換経路を backend command (`synthesize_speech` → bytes) に移す案が本命で、
spec 1 本ぶん。その前に試聴の失敗文言が HTTP の状態 (404 / CORS / timeout) を区別しないので、少なくとも
console にしか出ない情報を画面に出す改善は小さい。`voice` が空だと送らない仕様は UI の説明に無かったので
「Irodori は `none` を入れる」を注記した (`tts.ts` のコメント)。

**一般化**: **「互換の口」を足すときは、wire の形・到達性 (CORS / CSP)・時間 (タイムアウト) の 3 つを別々に数える**。
wire の形だけ PoC で固定しても、到達性はサーバー側・時間はライブラリ側に在り、どちらも実サーバーに当てるまで見えない。
2026-07-22 の「未検証」の申告は正しかったが、未検証の中身が 3 層あることは申告していなかった。

**接地の限界**: 配布ビルド (Tauri の WebView) では CSP `connect-src` が localhost を許すので 8088 自体は
射程内だが、CORS で止まるのは同じはず (未確認・dev サーバで観測)。GPU 機での合成時間は未測定。

## app backend (2026-11-17 — PNG の判定バイトが 3 か月近く壊れていた)

### 115. コードとテストが同じ字面を写していると、字面が壊れても両方が通る

**観察**: 別プロジェクトの作業中に `app/src-tauri/src/ref_stock.rs` を読んだセッションからの報告 (ユーザー経由)。
`sniff_mime` の PNG 判定が 11 バイトの列 `C2 89 50 4E 47 0D 0D 0A 1A 0D 0A` を見ていた。正しい signature は
8 バイト `89 50 4E 47 0D 0A 1A 0A`。同梱アイコン `icons/32x32.png` (`tauri icon` の出力・先頭 8 バイトを実読) を
渡すと `None` が返る。入ったのは `2a6fa83` (2026-08-24、spec 27 追補 = この判定を新設したコミット)。テスト
`sniff_mime_reads_magic_bytes` も同じ壊れた列を「PNG」として渡していたので、緑のまま 3 か月近く通っていた。

**影響 (関数単位で確認・実機では未観測)**: `sniff_mime` を通る 3 経路で、本物の PNG が「参照にできない形式」で弾かれる。

- `put_reference_bytes` (ローカルファイル・ドロップ・クロップ) — WebView が WebP に変換してから送るので、PNG が届くのは変換に失敗したときだけ。
- `put_reference_from_asset` (顔アイコン・場所の絵のドラッグ) — PNG のアセットが「SVG のアイコンは使えません」という的外れな文面で弾かれる。
- `put_reference_from_path` (spec 37 追補「生成済みフォルダから」) — 履歴に PNG で保存された挿絵が弾かれる。

`set_reference_slot` (いまの挿絵を入れる) は mime を生成結果から受け取るので当たらない。実機で露見しなかった
理由は推定 — 08-24 の取り込みは WebP 変換を通り、08-26 のアイコンのドラッグは webp のアイコンで確かめた
可能性が高く、spec 37 追補は実機未確認のまま配っていた。

**機序 (推定)**: 0x89 が UTF-8 の 2 バイト (C2 89) に、LF が CR LF に (CR LF は CR CR LF に) 化けている。正しい
バイト列がどこかでテキストとして扱われ、その結果がエスケープつきの字面として書き戻された形。どの道具で
起きたかは未特定 (2026-11-01 に heredoc でエスケープが実バイトに化けた件と同じ一族と見るが、こちらは 08-24)。

**処方**: 判定を数値の配列 `PNG_SIGNATURE: [u8; 8]` にした。テストは同梱の実 PNG を `include_bytes!` で相手にし
(`sniff_mime_accepts_a_real_png_file`、パスから読む経路 `read_image_file` も同じファイルで通す)、以前の 11 バイトは
`None` と固定。Red (実 PNG で `None`) → Green。app backend 87 → 88。

**一般化**: **判定の定数を検めるテストは、コードと同じ字面を写さない。** 写しのテストが測るのは「コードが自分と
一致するか」だけで、字面が壊れれば両方が同じ向きに壊れて通る。相手にするのは外部の道具が作った実物 (実ファイル・
仕様のテストベクタ)。バイナリの定数はエスケープつきの文字列でなく数値で書く — 文字コードや改行の変換を通っても
値が変わらない。

**接地の限界**: 3 経路が実機で弾かれていたこと・修正後に通ることは、どちらも実機では見ていない (関数の返りまで)。
**←2026-11-23**: 修正後 (v0.7.9) に PNG の参照が枠に入ることはユーザーが実機で確認した (どの経路で確かめたかは記録していない)。修正前に実機で弾かれていたことは今も観測していない。
`harness::editor` のメディア投入は別の字面を持ち、読むかぎり正しい (実 PNG を相手にしたテストは無い)。同じ壊れ方
(`C2 8x` / `0D 0D`) は rs / ts / vue / py / ps1 を grep して他に無い。

## crates/harness (2026-11-23 — spec 38 Phase B: AI にパッケージを組ませた最初の実測)

### 116. 道具どうしで同じ記号の意味が違うと、モデルは片方で当たった形をもう片方で繰り返す

**症状**: grok-4.3 が新しいキャラのファイルを `sd` で埋めようとして `^name: genzo$` を何度も preview し、
一致 0 件のまま「隠れた文字か文字コードの問題かもしれない」と諦めた。2 人分のキャラのファイルが雛形のまま残った。

**機序**: `grep` は 1 行ずつ当てるので `^…$` が行頭・行末に当たる。`sd` は本文全体に当てるので、`(?m)` が無いと
`^` `$` は本文全体の先頭・末尾にしか当たらない。**同じ pattern が片方では当たり、片方では当たらない。**
しかも一致 0 件の返り (2026-09-10 の手がかり) は「本文に `name: genzo` を含む行はある、この字面をそのまま
アンカーに」と言った — モデルは既にその字面を使っていたので**誤診**で、直す材料が何も無かった。

**処方**: `sd` が一致 0 件のとき、同じ pattern を `multi_line(true)` で当て直し、当たるなら「`(?m){pattern}` なら
N 件一致します」と、そのまま使える形で返す (`edit_tools.rs`)。修正後の 5 本の実行でこの返りは 10 回出て、9 回は
次の呼び出しでモデルが `(?m)` を付け直した (残る 1 回は空行のアンカー `^$` で、別の pattern に切り替えた)。
PoC `a_zero_match_with_line_anchors_names_the_missing_multiline_flag`。

**一般化**: **同じ記号を受ける道具が 2 つあるなら、意味を揃えるか、食い違いを返りで名指しする。** 片方で当たった形は
「正しい形」としてモデルに学ばれ、もう片方で繰り返される。手がかりが「字面を見ろ」しか言えないと、字面が合っている
失敗には何も効かない — 手がかりは**機械が当て直して確かめた事実**で言う (「`(?m)` を付ければ 1 件」)。

### 117. 集計が緑でも組み立ては壊れていた — 機械が書く content は、人が 15 か月踏まなかった失敗を歩く

**症状**: 最初の実測 2 本は exit 0 で「5 ファイル書けた・層 1 / 層 2 の指摘 0 件」だった。中身を読むと、
キャラ 2 人のファイルは雛形のまま、シナリオは `present: [genzo]` を書いて `cast` を書き忘れていた (2 本とも
同じ忘れ方) ので**キャラは一人も登場しない**。後の実行では、場所 3 つに出口が 1 本も無いシナリオ、
宣言されていない場所への出口、どこからも読まれない新しいシナリオのファイルが出た。どれも静的検査を素通りした。

**機序**: 層 2 (パッケージ全体の検査) は `validate` と `lints` の網そのもので、その網に 4 つ穴があった —
present の死んだ参照 / 出口の行き先 / start / 行けない場所。手元と作者フォルダの**実在の 40 パッケージを新しい lint に
掛けても 1 件も出ない** = 人はこの書き方をしない。人はファイルを見ながら書き足すが、モデルは 1 ファイルずつ別の文脈で
書くので、ファイルをまたぐ整合 (cast と present・出口と場所) が片側だけになる。新規ファイルの `changed` は常に真なので
「雛形のまま」も集計に出なかった。

**処方**: lint を 4 つ足した (`UnknownEntityInPresent` / `UnknownLocationInExit` / `UnknownStartLocation` /
`UnreachableLocation`、すべて非 fatal)。層 2 の修復の周がそれを拾い、実測で present の位置違いと出口の不足を
直した。`BuiltFile.template_only` で雛形のままを言い、1 回だけやり直す。計画の検査に「新しいシナリオを読ませる行が
無ければ却下」を足した。

**一般化**: **組み立ての品質は層 2 の網の目の細かさで決まり、網の穴は機械に書かせて初めて見える。** 人の書いた
content で誤検出ゼロ・検出ゼロの lint は「要らない」のではなく「人が踏まない」だけかもしれない。AI に content を
書かせる機能を作ったら、**集計ではなく出力の中身を読む** — 集計は網が捕まえたものしか数えない。

**接地の限界**: 各依頼 2〜4 回・grok-4.3 だけ。他のモデル (muse / gemini など) は未測定。静的検査が通っても遊べるとは
限らない (例: 4 回目の盤面はクリアの条件の鍵を NPC が持っていて、主人公が手に入れる道は GM の譲渡しかない)。

## crates/llm_client + harness (2026-11-24 — spec 38 を実機で初めて動かしたら、計画が立たなかった)

### 118. 名指しの強制が無い auto では、道具の入力の形は縛られない

**症状**: 編集モードの「パッケージ全体」で計画を立てたら、`計画係の呼び出しに失敗しました: 構造化出力のパース失敗:
invalid type: string "\n<invoke name=\"package.yaml\">…", expected a sequence`。モデルは Claude Opus 5.5 (Anthropic の
ネイティブ経路)。返ってきた `emit_plan` の入力は `{"files": "\n<invoke name=\"package.yaml\">\n<parameter name=\"action\">edit",
"instruction": "…"}` で、**`files` (object の配列) にツール呼び出しの書式を文字列で書き、各行の `instruction` が上の階層へ
漏れていた**。

**機序**: Opus 5.5 は名指しの強制 (`tool_choice: tool`) を 400 で断るので、#108 で `auto` + 最後の user ターンでの名指しに
降格する。強制は「どの道具を呼ぶか」だけでなく**入力を schema に沿わせる**働きもしていたが、`auto` ではその縛りが無い。
GM の `emit_delta` では起きていなかった形が計画で出たのは、計画の入力が **object の配列を 1 つ持つだけ**の形で、配列の各
要素を「道具を呼ぶ」書式で書く取り違えが起きやすいからと見ている (推定 — n=1)。

**処方**: (a) Anthropic の推奨どおり、降格した周に限って `strict: true` を付ける (入力を schema どおりに縛る。beta 不要)。
付けるのは `ToolSpec.strict` を名乗った道具 (= 計画の `emit_plan`) だけ。strict には schema の制約 (全 object に
`additionalProperties: false`・再帰なし・範囲制約なし) があり、型から機械生成する `emit_delta` は満たさないので付けない。
強制が通る周 (= strict 対応の一覧に無いモデルがありうる) も従来と同一バイト。(b) 計画が読めなかったとき (型の不一致・
構文・ツールを呼ばない) も、検査に落ちたのと同じく理由を言って 1 回だけ立て直す。**壊れた出力そのものは積まない** —
同じ形をもう一度見せると同じ形を誘う。理由も serde の文面 (壊れた値を丸ごと引用する) を使わず、型か構文かと位置だけ。

**一般化**: **強制を外すと、強制が黙って担っていた別の保証 (入力の形) も一緒に外れる。** 機能を代替するときは「何を
してくれていたか」を全部数える — #108 では「道具を呼ばせる」だけを代替し、「形を縛る」を落としていた。

**接地の限界**: 実 API で strict つきの計画が通るかは、まだ確かめていない (テストは台本サーバで「何を送るか」まで)。
Anthropic の文書では Opus 5.5 は strict 対応・adaptive thinking と併用可。初回は schema のコンパイルで少し遅くなる。
GM の `emit_delta` は Opus 5.5 でも strict なしの `auto` のまま (起きたら self-repair が拾う — 計画と違い既存の再生成の輪がある)。

**✅実機で通った (2026-11-24 ユーザー実測、Opus 5.5・同じ依頼・n=1)**: 計画が立ち、組み立てたパッケージが作成されてそのまま遊べた。利用量ログ (`usage.jsonl`) では、計画は 1 回の呼び出しで読めた (入力 3,772 / 出力 4,856・立て直しなし。同じ依頼で修正前の 00:40 の呼び出しは出力 5,454 で読めなかった)。その後ファイルごとの編集ループが 10 本 (56 往復・入力 計 64.8 万・うちキャッシュ読み 24.8 万)、続いて入力 4.1 万から 12.1 万まで伸びる 20 往復のループが 1 本と 3.7 万の 3 往復 (計 23 往復・入力 182 万・キャッシュ読み 69.5 万) — **組み立ての入力 247 万の約 7 割が最後の長いループ**で、周回の上限 20 に届いた可能性が高い (どのファイルか・層 2 の修復の周かはログからは分からない)。**接地の限界**: 強制の 400 と降格は利用量ログに残らない (失敗した応答は記録しない) ので、strict が実際に送られたことはログでは見えない — 根拠は台本サーバのテスト。strict の有無で各 1 回 (n=1) なので、strict なしでもたまたま通った可能性は消せない。


## app + harness/main.rs (2026-11-24 — memoria の質問を調べていて見つけた)

### 119. 一度きりの持ち越しを、結果を見る前に空にしていた

**観察**: 「memoria は想起されなくても GM は知っているのか」というユーザーの質問を調べる途中で、経路を読んだ。
トリガーの `recall:` で想起した伏線は `pending_lore` に積まれ、**次の 1 ターンだけ** GM の材料に入る (直前の判定結果の
`pending_checks` も同じ)。ところがアプリの `do_play_turn` は run_turn の**前に** `mem::take` で取り出して空にし、
却下の腕でも LLM の失敗 (`?` で抜ける) でも戻していなかった。CLI の `play` も run_turn の直後・結果を見る前に空にしていた。
→ **その 1 ターンが却下 (全試行の失敗) か LLM の失敗で終わると、想起した伏線と判定の結果は二度と GM に届かない**。
想起は作者のトリガーでしか起きないので、取り戻す経路も無い。実プレイでの発生は観測していない (読んで見つけた)。

**機序**: 2026-09-13 に直した「却下の次のターンは直前の語りが空になる」(`last_narration` の `mem::take`) と同じ形。
あのときは直前の語りだけを借用に直し、**隣に並んでいた 2 本の `mem::take` を見落とした** (同じ関数の同じ段落にあった)。

**処方**: アプリも CLI も借用で渡し、入れ替えるのは受理の腕の中だけ (却下と失敗の腕は触れない)。

**テスト**: GameSession と AppHandle はテストで組めず、CLI のループは本物の LLM を要するので、どちらも**形の表明**
(ソースを読む。`warnings` の呼び出し元の表明と同じ流儀): run_turn の前に取り出していない・借用で渡す・受理の腕で
入れ替える。Red は 5 通りに壊して確認した。**1 回目は 1 通りが落ちなかった** — CLI の受理の腕には章の移り変わりで
空にする行が後ろにもあり、検査がそちらに当たって緑になった。「このターンの発火を積む前に空にする」まで見る形に強めた。

**一般化**: **同じ形の不具合を直したときは、同じ関数の同じ形を全部数える**。直したのは症状が出た 1 本で、
同じ段落の残り 2 本は症状が報告されていなかっただけだった。形を検査するテストは、その形が他の場所にも在ると
誤って緑になる — 壊して落ちることを確かめるまで信用しない。


## app backend のテスト (2026-12-01 — 並走すると 1〜2 本が間欠的に落ちる)

### 120. テストの一時フォルダを固定名で切ると、同時に走る別の実行と中身を消し合う

**観察**: `cd app/src-tauri && cargo test` が 1〜2 本だけ間欠的に落ち、単独で回し直すと通っていた (2026-12-01 の長いセッションで 2 回)。
`cargo test` を 2 本同時 × 5 回 (計 10 実行) 回すと 1 実行で 3 本落ちた: `rename::tests::migrates_once_and_keeps_the_old_folder`
(旧フォルダは見えるのに新側が空でない = 移行しない)・`update::tests::legacy_source_meta_is_still_recognized`
(`tree_hash` が「アクセスが拒否されました (os error 5)」)・`relay::tests::zip_is_wrapped_deterministic_and_extractable` (別の原因 = #121)。
`rename::` と `update::` だけを 4 本並走で 50 回ずつ回すと **200 実行中 95 実行**が落ち、落ちたのは固定名の 3 本だけだった。

**機序**: 一時フォルダが `temp_dir().join("lorekeel_legacy_meta")` / `"lorekeel_rename_case1"` / `"lorekeel_rename_case2"` の
**完全な固定名**だった。OS の一時フォルダは、同じ機械で同時に走る全部の `cargo test` (別の worktree・別のセッションを含む) と共有で、
片方が冒頭の `remove_dir_all` や作成をしている最中にもう片方が同じ場所を使い、中身を消し合う (Windows では消している最中の
フォルダを開くと os error 5)。「1 回の実行の中でも落ちた」も、別の worktree の実行が同時に走っていれば同じ機序で説明がつく
(当時の並走は確かめていない)。pid だけの名前 (多くのテスト) はプロセスをまたいでは重ならないが、時刻 (ns) だけの名前
(`relay` / `site` / `build_job`) は並列のスレッドが同じ刻みを引きうる。

**処方**: テスト専用の `test_support::unique_temp_dir(tag)` (`lorekeel_test_{tag}_{pid}_{通し番号}`・作らずに返す) を置き、
`app/src-tauri/src/**` のテストの一時フォルダを全部これに寄せた (本番コードは触らない。実機テストの画像の出力先
`image_gen` の `out_dir` は人が見るための置き場なので対象外)。修正後は同じ増幅で 0/200、`cargo test` 2 本同時 × 5 回で 0/10。

**別の原因**: `relay` の zip の決定論テストは、この修正の後も全体を 4 本並走 × 10 回 (40 実行) 回すと 1 回落ちた。
一時フォルダではなく zip の時刻だった — #121。

**一般化**: **共有の場所 (OS の一時フォルダ・既定のポート・環境変数) をテストが使うときは、同じ機械で同時に走る別の実行を
前提にする**。「単独で回すと通る」は並走で落ちる不具合の典型の症状で、再実行で緑にして終えると原因が残る。
間欠的な失敗が複数あるときは 1 つの原因にまとめない — 今回の 3 本のうち 1 本は別の原因だった。


## app backend の中継 (2026-12-01 — #120 の切り分けで見つけた)

### 121. zip 2 の既定の時刻は現在時刻 — 「同じ内容なら同じバイト列」を既定に預けると、テストは 2 秒の境目でだけ落ちる

**観察**: #120 の切り分けで、`relay::tests::zip_is_wrapped_deterministic_and_extractable` だけが一時フォルダを一意にしても落ちた
(全体を 4 本並走 × 10 回で 1/40)。2 つの zip で違うのは各エントリの時刻欄 (局所ヘッダと中央ディレクトリ) だけで、
14:51:38 と 14:51:40 (UTC) だった。

**機序**: zip 2.4.2 は既定の features に `time` を含み、`SimpleFileOptions::default()` の時刻は `DateTime::default_for_write()`
= `now_utc()` になる。`zip_package_folder` の doc comment は「タイムスタンプは zip crate の既定 (1980-01-01 固定)」と書いていて、
これが誤りだった。DOS 時刻は 2 秒刻みなので、テストの「2 回続けて固めて比べる」は 2 回が同じ 2 秒の枠に入れば一致し、
境目をまたいだときだけ落ちる (並走で遅くなるほど当たりやすい)。**本番では**ホストが卓を開くたびに zip を作り直し
(`relay_upload_package`)、ゲストのキャッシュ鍵はそのバイト列の sha256 (`packages/table/{sha256}`) なので、同じ版でも
固めるたびに鍵が変わる。doc comment が約束する「同一版の再 join・翌週の同卓は再 DL なし」は当たっていなかったはず
(コードを読んだ判断で、実機では確かめていない)。

**処方**: `SimpleFileOptions::default().last_modified_time(zip::DateTime::default())` で 1980-01-01 に明示で固定し、doc comment を
直した。テストには各エントリの `last_modified()` が `DateTime::default()` であることの表明を足した — 2 回比べるだけの形は
時刻を見ていないので、表明を足した時点で毎回落ちる Red (`2026-12-01 15:36:52` が入っていた) → 修正で Green。
展開側 (`site::extract_*`) は zip の時刻を使っていない (展開物の更新時刻は 1980 年にならない)。

**一般化**: **決定論を依存の既定値に預けない — 固定したい値は明示で渡す**。既定は版や features で変わり、変わっても型も
コンパイルも黙っている。「2 回やって同じか」のテストは、時計のように 2 回のあいだでめったに変わらない入力を見落とす —
変わってはいけない値そのものを表明する。


## measure/*.ps1 (2026-12-01 — spec 35 Phase E の E-2 を grok で回そうとして)

### 122. PowerShell で消した環境変数は、子プロセスに空文字で渡る — dotenv が .env を読まなくなる

**観察**: `measure/spec35_phase_e/run.ps1 -Preset grok` (鍵は repo の `.env` を CLI の dotenv に読ませる) が、3 本とも
1 ターン目の前に「`LLM_API_KEY` が未設定」で終わった。同じ CLI を Bash から変数を外して起動すると `.env` が読まれて
grok に繋がる。子プロセスの環境を `cmd /c set` で見ると、**消したはずの `LLM_*` が全部空文字で居た**。
dotenv (`dotenvy::dotenv`) は既にある変数を上書きしない (空でも「設定済み」) ので、`.env` の鍵が入らない。

**機序**: スクリプトは `[Environment]::SetEnvironmentVariable($v, $null, 'Process')` で消していた。PowerShell 7.7 では、
この消し方をした変数が子プロセス (`Start-Process` でも直接の呼び出しでも) に**空文字として**渡る。
`Remove-Item Env:名前` で消した変数は渡らない (同じ確認で両方を並べた)。grok のプリセットは 2026-10-16 に道具を作った日から
一度も動いていなかった — 課金なしの確認は dryrun (鍵を自分で入れる側) だけで、E-1 は CLI を直接起動していた。
spec 38 の計測スクリプト (`measure/spec38_phase_b/run.ps1`) も同じ書き方だった。

**処方**: 両方のスクリプトに `Clear-ProcessVar` (`Remove-Item -Path "Env:$Name"`) と `Restore-ProcessVar` を置き、
`SetEnvironmentVariable(…, $null)` の呼び出しを無くした。鍵を自分で入れるプリセットでは空の `LLM_EFFORT` などが
「未設定」と同じに扱われていたので実害は無かったが、**`.env` に任せる経路だけが壊れていた**。

**一般化**: **「消した」は子プロセスから見て確かめる**。親の側で `GetEnvironmentVariable` が null を返しても、
子に渡る環境ブロックは別物でありうる。dotenv のように「既にあれば触らない」読み方は、空文字の変数を
「設定済み」と見る。課金なしの結線確認は、**本番と同じ経路 (ここでは .env に任せるプリセット)** でも 1 回通す。


## crates/gm_core の却下理由 (2026-12-02 — spec 35 E-2 の 5 モデルのやり直しを読んでいて)

### 123. 却下理由の文が事実と違うと、モデルも台帳も騙される — 専権フラグを「存在しない」と言っていた

**観察**: E-2 の本走のやり直し 11 回のうち 10 回 (grok-4.7 2・gemini 2・opus 6) が、friday_lemmon の `met_reiko` / `noticed_ring` /
`cafe_key_obtained` への set_flag の却下だった。却下理由の文は「フラグ 'met_reiko' は存在しない (このシナリオに set_flag できるフラグは無い)」。
ところが 3 つともシナリオの `flags:` に宣言されていて、トリガーだけが立てる専権フラグ (#50) だった。opus は同じパッケージで
ターンをまたいで立て直し続けた (却下は 1 回目の提案だけで、2 回目は op を外して通る = 1 ターン 1 往復の無駄、opus で約 $0.5)。
spec 35 の記録 (E-2 grok・gemini) と spec 39 の Phase C の記録も、この文を信じて「宣言されていないフラグ」と書いていた。

**機序**: #50 で専権フラグへの set_flag を engine で却下したとき、未宣言のフラグと同じ `FlagNotAllowed` を使った。この型の文面は
「未宣言 = 存在しない」を前提に書かれていたので、宣言のあるフラグにも「存在しない」と言う。モデルからすると、自分の語りで起きた出来事
(玲子に会った・指輪に気づいた・鍵を拾った) を記録しようとしたら「そんなフラグは無い」と言われ、なぜ駄目かも、立てなくてよい理由
(出来事が起きればエンジンが記録する) も分からない。プロンプトの語彙 (`usable_flags`) からは専権フラグを外しているので、
モデルは名前を自分で思いついている (`met_reiko` はありふれた名前で、作者の命名と一致する)。

**処方**: `RejectReason::FlagAuthoredOnly { key, available }` を分けた。文面は「筋書きの出来事 (トリガーや挑戦の帰結) だけが書く専権フラグ
なので true にも false にも set_flag できない。その出来事が起きればエンジンが記録する。この set_flag を外せ」+ 使える語彙。
未宣言は従来どおり `FlagNotAllowed` (「存在しない」)。PoC は文面の 1 本と、#50 / #51 の engine テスト 2 本の期待を新しい型へ
(型と文面だけ足して裁定を変えない段階で 3 本とも落ちることを確かめた)。台帳の誤記も「筋書き専権のフラグ」に直した。

**一般化**: **却下理由の文は、モデルが次の提案を組み立てる唯一の材料で、台帳を書く人も読む**。1 つの型を別の原因に使い回すと、
文面がその原因について嘘をつく。原因が違えば型を分け、文面は「何が・なぜ・何をすれば通るか」を原因ごとに言う (spec 09 の規律)。
やり直しの理由を集計するときは、理由の文ではなく原因 (ここではシナリオの宣言) を確かめる。


## crates/harness memoria の還流 (2026-12-02 — spec 35 Phase E の E-2 の読み物から)

### 124. 「語り直した」は表示と指示を突き合わせて見る — 1 つの本文に「見せた」と「語れ」の 2 役を持たせていた

**観察**: E-2 の 5 モデルすべてが、トリガーの発火の次のターンに、発火ターンに画面へ出た文章を語り直した
(station T9 は Borges・環状線の段落を Sayo の台詞でほぼ逐語、ui T10 はるかの内心の独白を主人公の側の地の文で)。
spec 35 の記録は「発火したビートの語り直し (#27 の型)」と書いた。

**機序**: 語り直されたのは ✦ のビート本文ではなく、その下の ┊ = トリガーの `recall` で想起した伏線 (`memoria/*.yaml`) だった。
✦ は継続文脈 (「あなたが語った内容。繰り返すな」) に入り、実際に写されていない。┊ は継続文脈の外にあり、次のターンの
`recalled_lore_note` で「**今回の narration に織り込んでください**」と命じられていた。モデルは指示どおりで、#27 の規律の
取りこぼしではない。伏線は設計上 GM 向けの素材 (2026-07-15 にアプリで ◈ に畳んだ) だが、CLI は全文を出すので読み物では
常に二度出しに見え、作者 (ユーザーのパッケージの多く) は伏線を「プレイヤーに読ませる場面」(裏側のエピソード・回想・
他人の内心) として書いていた。同じ本文がプレイヤーには「見せた」、GM には「語れ」の 2 役を持っていた。

**処方** (spec 41): `MemoryFragment.mode: hint | scene` を作者が宣言する。scene は表示し、GM へは ✦ と同じ「見せた」側
(継続文脈の「表示済み・語り直すな・主人公は居合わせなかった中身を知らない」の印 + 経緯ログの冒頭 1 行) だけで渡す。
hint は従来の織り込みの経路のまま、引用・朗読と視点の漏れを禁じる文言にした。CLI の印も `│` (場面) と `┊` (背景) に分けた。

**一般化**: **「LLM が二度言った」を見たら、その本文が GM にどの見出しで届いたかを先に読む** — 反復禁止の外から
「語れ」と渡っていれば、それはモデルの失敗でなく指示の結果。表示される本文ごとに「プレイヤーに見せたか」と
「GM に何をさせるか」を 1 つに決め、両方を同じ本文に持たせない。読み物 (計器) が GM にだけ渡す本文を表示と
同じ印で出すと、観察そのものが取り違える。

## app/src/components 会話ログ (2026-12-16 — ユーザー報告「編集モードや画像モードから戻るたびにメッセージが先頭に戻る」)

### 125. `v-if` で差し替える部品はスクロール位置を持っていけない — 読み位置は部品の外に、盤面ごとに覚える

**観察**: プレイ中に編集モード (spec 28) か挿絵の履歴ページ (spec 37) へ行って戻ると、会話ログがいつも先頭から表示され、
どこを読んでいたか見失う。

**機序**: App.vue は `EditorPane v-if="game.editor.on"` / `<template v-else>` と、`imageHistory.open` の `v-if` / `v-else` で
本体を差し替える。差し替えは部品の破棄で、戻ると `ConversationLog` の流れる要素 (`log-scroller`) が新しく作られ `scrollTop` は 0 から始まる。
会話ログは新しい行に追従しない設計 (語りの書き出しを画面に残すため) なので、マウント時に位置を決める処理がどこにも無かった。

**処方**: `logScroll.ts` の `rememberLogScroll` / `recallLogScroll` / `restoredScrollTop`。外れる直前 (onBeforeUnmount) に
`{ top, atBottom }` を覚え、マウント時に戻す。末尾を見ていた人は位置でなく「末尾」を覚える (離れている間に文字サイズ等で中身が伸びても最新が見える・
最新へ飛ぶボタンが不意に出ない)。鍵は `toRaw(game.log)` の配列そのもの (WeakMap) — 新規・ロードは配列ごと差し替わるので前の盤面の位置を持ち越さない。
`v-show` / `KeepAlive` は採らなかった: 編集モードは `main` の中、履歴ページは右ペインごと差し替えで、部品を生かすには両方の段組みを組み替えることになる。

**射程 (spec 31 の「半分」)**: 覚えて戻す配線は `ConversationLog.restore.mount.test.ts` が高さを getter で与えて固定した。
戻した位置が実寸で同じ行に当たるか (再生成した直後に中身が描き終わっているか) は happy-dom がレイアウトを計算しないので射程外 — dev の実機で見る。

**一般化**: **`v-if` で隠す部品は、スクロール位置・畳みの開閉・入力途中の文字のような「DOM にしか無い状態」を捨てる**。
差し替えの形にするなら、残したい状態は部品の外 (store か、寿命の合う鍵を持つ置き場) に出す。鍵の寿命は「何が替わったら忘れるべきか」で選ぶ。

## crates/gm_core 話者の解決 (2026-12-25 — spec 43 Phase E の実機確認で見つかり、ユーザー「語りが空のまま受理される件も直して」)

### 126. 「検証しない」と決めた欄でも、有るか無いかは見る — 語りが空のターンが受理されていた

**観察**: Qwen3.5 4B の 1 ターン目で、`summary` だけが書かれ `narration` が空のまま 1 回で受理された。画面には何も出ず、ターン数だけ進む。

**機序**: 「語りの本文は検証しない (LLM の領分)」を、本文が**在るか**も見ないと読んでいた。空の段の列は話者の照合を素通りし、ops は空でも合法なので、
却下する者がいない。`StateDelta.narration` は `serde(default)` = スキーマでも必須でなく、欄ごと省いても通る。経緯ログは `summary` で埋まるので、
記録を見ても欠けに気づかない。

**処方**: `resolve_narration_with` の出口で `EmptyNarration` を返す (適用より前 = ダイスを振らない)。**書かれた形と解決後の形の両方**を見る —
話者を緩く扱う設定が作る `ラベル「」` は解決後だけを見ると本文があるように見え、`凛花「」` の生の文字列は書かれた形だけを見ると本文があるように見える。
理由がこれだけのときは見出しも「ops は変えずに」に替えた (ops の却下でないのに ops を直させない = #93・#123)。

**一般化**: **「中身は見ない」と「有無も見ない」は別の決定**。検証しない欄を作るときは、空だったら利用者に何が見えるかを先に決める。
後段で飾り (話者名・括弧) が付く値は、付いた後では空と分からない。

**追補 (同日)**: 却下は出てしまった空を受け止める網で、出る元は schema だった。文法で縛るサーバー (`llama-server`) は schema が許した形をそのまま出すので、
ローカルへ送る schema だけ `narration` を必須かつ `minItems: 1` にした (spec 43 D9)。**出力を schema で縛る相手には、却下する形を schema でも禁じる**。
