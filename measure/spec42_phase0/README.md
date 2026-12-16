# spec 42 Phase 0 — 即興の設定の台帳の測定

GM が語りで決めた設定を、別の呼び出しで抽出して台帳に積み、鍵（subject, predicate, qualifier）が同じで値が違う組を数える。
**エンジン・harness・app は触らない。** 判断基準と撤退条件は [specs/42_improvised_claims_ledger.md](../../specs/42_improvised_claims_ledger.md) が正。

## 中身

| ファイル | 役割 |
|---|---|
| `ledger.py` | 決定論の部品: 述語の語彙・入口（受理 / 隔離 / 拒否）・遷移・等級の逆転・保持率・撤退条件の表・分類の集計 |
| `corpus.py` | 材料の読み込み: セーブ（プレイごとに最長の 1 本）・`recent_narrations` と summary の対・会話ログ・パッケージの語彙 |
| `extract.py` | 抽出器: 指示文・応答の読み取り・OpenAI 互換の chat/completions・キャッシュ |
| `run.py` | 実行の入口（`summary` / `pairs` / `log` / `authored`） |
| `report.py` | 人手で分類した表を数えて、撤退条件の表で判定する |
| `run.ps1` | 鍵を伏せ字で入れて、このプロセスの環境変数にだけ渡して `run.py` を呼ぶ |
| `test_*.py` | テスト（LLM を呼ばない）。`python -I -m unittest discover -s measure/spec42_phase0 -p "test_*.py"` |
| `out/` | 出力（語りの本文を含むので **git には入れない**。repo の `.gitignore` の `/measure/**/out/`） |

## 回し方

PowerShell で repo の直下から。鍵は実行のたびに伏せ字で入力し、ファイルには書かない。

```powershell
./measure/spec42_phase0/run.ps1 -BaseUrl <接続先> -Model <モデル> summary --dry-run   # 課金なしで結線と出力の形を確かめる
./measure/spec42_phase0/run.ps1 -BaseUrl <接続先> -Model <モデル> summary             # chronicle の summary (下限)。既定 = 150 ターン以上の長い順に 2 プレイ
./measure/spec42_phase0/run.ps1 -BaseUrl <接続先> -Model <モデル> pairs               # summary の保持率 r
./measure/spec42_phase0/run.ps1 -BaseUrl <接続先> -Model <モデル> authored --package <パッケージのフォルダ>
./measure/spec42_phase0/run.ps1 -BaseUrl <接続先> -Model <モデル> log --log <会話ログ.txt> --package <パッケージのフォルダ>
```

- **接続先は OpenAI 互換の chat/completions だけ**話す。Lorekeel の要約に登録している Meta（`api.meta.ai`）は responses 形式なので、この道具では使えない。
  安い候補は Gemini の flash（OpenAI 互換の口）か grok。どちらもこの道具ではまだ繋いでいない（最初の 1 回は `summary --max-turns 5` で形を確かめる）
- `response_format: json_object` を受け付けない接続先は `--no-json-mode` を付ける
- 同じ入力の応答は `out/cache/` に残るので、測り直しで課金は重ならない（モデルか指示文が変われば取り直す）
- `--max-turns N` で各プレイの先頭 N ターンだけを試せる。`--workers` は並列数（既定 4）
- 2026-12-15 の手元の材料: 別々のプレイとして長いのは 316 ターン（無人島）と 189・186・164 ターン（ui_and_ruka の別プレイ）。
  272 / 304 ターンのセーブは 316 と同じプレイ（最初のターンが一致）で、プレイごとに最長の 1 本だけを使う

### 全文の材料（会話ログ）

アプリの「会話ログの保存」は**最後にロードしたところから**しか残らない。全文で測るときは、**途中でロードせずに長くプレイ**して、
終わったら保存する（目安 2 プレイ × 100 ターン以上、盤面は別々に）。手元の会話ログ 8 本はどれもロード直後の保存で、プレイヤーの行を含まない。

## 分類のしかた

出力の `out/<日時>-<mode>/` に表ができる。Excel で開いて `label` 列に書く。

| 表 | 1 行 | label に書く値 |
|---|---|---|
| `<play>.transitions.csv` | 同じ鍵で値が変わった箇所（前後のターンの文つき） | `矛盾` / `変化`（語りの中で起きた正当な変化）/ `抽出誤り` / `表記揺れ` |
| `<play>.inversions.csv` | 即興の値が作者の `attributes` と違う箇所 | 同上 |
| `<play>.leak_sample.csv` | 抜き取った 20 ターン（文と抽出された設定） | `missed` 列に、人が読んで拾った設定のうち抽出に無い数 |
| `authored.csv` | 作者の profile から抽出した行 | `正しい` / `誤り` |

ほかに `*.quarantine.jsonl`（隔離。理由つき）・`*.rejected.jsonl`（形の壊れた行）・`*.failed.jsonl`（応答を読めなかったターン）・
`jev_flagged.csv`（Jev が flag したターンのうち、行動文とターン番号でこのプレイに突き合ったもの）。

分類を終えたら:

```powershell
python -I measure/spec42_phase0/report.py (Get-ChildItem measure/spec42_phase0/out -Directory -Exclude cache).FullName
```

判定は spec 42 の撤退条件の表どおり: **summary の矛盾は「進む」の根拠にだけ使い、「やめる」は会話ログの全文でだけ決める。**

## 接地の限界（道具の側）

- 会話ログは空行で区切られたまとまりの単位で読む。✦ ビート・│ 場面・┊ 伏線・却下の行・判定のまとまり（帰結文ごと）・結末の行の直前の作者の結末文・エピローグは除き、プレイヤーの 2 行目以降の入力は入力に数える。通らなかったターン（`── ⚠ このターンは通りませんでした: … ──`、2026-12-16 以降のアプリ）は捨てて数えない。memoria の場面と伏線は 1 行目にしか印が無いので、`--package` の memoria の本文に含まれるまとまりを外す（12 字以上）。それより前のログでは失敗した入力も 1 ターンに数えるので、ターン番号がエンジンより進む（語りが空なので抽出はしない）。
  結末文の無い結末で、そのターンの語りが 2 まとまり以上あると、最後のまとまりを結末文と取り違える
- 述語の語彙は Phase 0 の v1。spec 42 Q2 の語彙に 性別・誕生日・関係・外見 を足し、呼称を 本名 と 呼び方 に分けた。過去の出来事と約束は自由文なので「記録だけ」（一致で比べない）
- パッケージの読み込みは道具の側の最小限の読み（`package.yaml` の player・`characters/*.yaml`・`scenarios/**/*.yaml` の locations と characters）で、harness の読み込みとは別物
